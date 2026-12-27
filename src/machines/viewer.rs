//! The helper owns the offer. Only an opaque, per-observation snapshot goes
//! to AppKit; the owner checks it again before writing to the command pipe.
use std::fmt;
use std::io;
use std::num::NonZeroU64;
use std::sync::Arc;

use serde::{Deserialize, Deserializer};

use super::{Boot, Entry, Provider, Request, Row, State};
use crate::config_file::invalid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ViewerPhase {
    Waiting,
    Offered,
    Accepted,
    Draining,
    Released,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ViewerAction {
    Accept,
    Skip,
    Rearm,
}

pub(super) fn check_boot(entry: &Entry) -> io::Result<()> {
    if entry.spec.provider != Provider::Linux || entry.spec.arch != "arm64" {
        return Err(invalid(
            "Window reception requires an arm64 Linux disk boot.",
        ));
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Snapshot {
    phase: ViewerPhase,
    round: u64,
}

impl Snapshot {
    fn allows(&self, action: ViewerAction) -> bool {
        match action {
            ViewerAction::Accept | ViewerAction::Skip => self.phase == ViewerPhase::Offered,
            ViewerAction::Rearm => self.phase == ViewerPhase::Released && self.round < u64::MAX,
        }
    }
}

impl Row {
    fn current_viewer(&self) -> Option<&Arc<Snapshot>> {
        if !self.active() || self.state != State::Running || self.shutdown_requested {
            return None;
        }
        self.viewer.as_ref()
    }

    pub(crate) fn viewer_phase(&self) -> Option<ViewerPhase> {
        Some(self.current_viewer()?.phase)
    }

    pub(crate) fn viewer_request(&self, action: ViewerAction) -> Option<Request> {
        let current = self.current_viewer()?;
        let generation = self.generation?;
        current
            .allows(action)
            .then(|| Request::Viewer(self.entry.spec.id, generation, current.clone(), action))
    }
}

#[derive(Deserialize)]
struct Wire {
    viewer_phase: Option<String>,
    viewer_round: Option<NonZeroU64>,
    // Missing is allowed; an explicit null never is.
    #[serde(default, deserialize_with = "present")]
    viewer_offer: Option<String>,
    #[serde(default, deserialize_with = "present")]
    viewer_retry_round: Option<NonZeroU64>,
    #[serde(default)]
    viewer_notice: bool,
}

fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(de: D) -> Result<Option<T>, D::Error> {
    T::deserialize(de).map(Some)
}

// Deserialize diagnostics independently of the approval protocol. Malformed
// counters cannot revoke or refresh an action token, nor leak arbitrary JSON.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(super) struct Counters {
    viewer_counters: [u64; 15],
}

impl Counters {
    pub(super) fn summary(self, phase: ViewerPhase) -> Option<serde_json::Value> {
        use serde_json::json;
        let [
            1,
            done,
            updates,
            held,
            uploads,
            staged,
            meta,
            pixels,
            sent,
            accepted,
            rejected,
            n,
            median,
            p95,
            p99,
        ] = self.viewer_counters
        else {
            return None;
        };
        if !matches!(
            (done, phase),
            (0, ViewerPhase::Accepted) | (1, ViewerPhase::Released)
        ) || held.checked_add(uploads)? > updates
            || (uploads == 0 && staged != 0)
            || accepted.checked_add(rejected)? > sent
            || n > accepted.min(256)
            || (n == 0 && p99 != 0)
            || median > p95
            || p95 > p99
        {
            return None;
        }
        Some(json!({
            "final": done == 1,
            "surface_updates": updates,
            "retained_updates": held,
            "metal_uploads": uploads,
            "metal_staging_bytes": staged,
            "surface_rx_bytes": meta,
            "graphics_rx_bytes": pixels,
            "input_lane": { "sent": sent, "accepted": accepted, "rejected": rejected },
            "seat_ack_rtt_us": (n != 0).then(|| json!({
                "samples": n, "p50": median, "p95": p95, "p99": p99
            })),
        }))
    }
}

#[derive(PartialEq, Eq)]
pub(super) struct Report {
    snapshot: Arc<Snapshot>,
    counters: Option<Counters>,
    offer: Option<String>,
    retry: bool,
}

impl fmt::Debug for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.snapshot.phase.fmt(f)
    }
}

impl Report {
    pub(super) fn released(&self) -> bool {
        self.snapshot.phase == ViewerPhase::Released
    }

    pub(super) fn decode(line: &[u8], message: &mut Option<String>) -> Option<Self> {
        let wire: Wire = serde_json::from_slice(line).ok()?;
        if wire.viewer_notice && wire.viewer_retry_round.is_none() {
            *message = None;
        }
        let round = wire.viewer_round?;
        let phase = match wire.viewer_phase.as_deref()? {
            "waiting" => ViewerPhase::Waiting,
            "offered" => ViewerPhase::Offered,
            "accepted" => ViewerPhase::Accepted,
            "draining" => ViewerPhase::Draining,
            "released" => ViewerPhase::Released,
            _ => return None,
        };
        if wire.viewer_retry_round.is_some_and(|failed| {
            failed != round || !matches!(phase, ViewerPhase::Offered | ViewerPhase::Released)
        }) {
            return None;
        }
        match (phase, wire.viewer_offer.as_deref()) {
            (ViewerPhase::Offered, Some(ticket))
                if ticket.len() == 16
                    && ticket
                        .bytes()
                        .all(|b| matches!(b, b'0'..=b'9' | b'A'..=b'F')) => {}
            (ViewerPhase::Offered, _) | (_, Some(_)) => return None,
            _ => {}
        }
        Some(Self {
            snapshot: Arc::new(Snapshot {
                phase,
                round: round.get(),
            }),
            counters: match phase {
                ViewerPhase::Accepted | ViewerPhase::Released => serde_json::from_slice(line).ok(),
                _ => None,
            },
            offer: wire.viewer_offer,
            retry: wire.viewer_retry_round.is_some(),
        })
    }
}

pub(super) struct Viewer {
    round: u64,
    floor: ViewerPhase,
    pending: Option<ViewerAction>,
    current: Option<Report>,
}

impl Viewer {
    pub(super) fn initial(boot: Boot) -> Option<Self> {
        (boot == Boot::Viewer).then_some(Self {
            round: 0,
            floor: ViewerPhase::Waiting,
            pending: None,
            current: None,
        })
    }

    pub(super) fn snapshot(&self) -> Option<Arc<Snapshot>> {
        Some(self.current.as_ref()?.snapshot.clone())
    }

    pub(super) fn counters(&self) -> Option<Counters> {
        self.current.as_ref()?.counters
    }

    pub(super) fn update(&mut self, mut next: Option<Report>) {
        // Missing/invalid fields or a pause revoke the snapshot, not the
        // progress watermark. A late offer cannot undo a successful send.
        if let Some(report) = &mut next {
            let snapshot = &report.snapshot;
            if report.retry {
                // Only a matching, explicit rejection can reopen this round.
                // Consume the marker so the following status keeps the new token.
                if snapshot.round != self.round
                    || !self.pending.is_some_and(|action| snapshot.allows(action))
                {
                    return;
                }
                report.retry = false;
            } else if self.pending == Some(ViewerAction::Rearm) {
                if self.round.checked_add(1) != Some(snapshot.round) {
                    return;
                }
            } else if (self.round != 0 && self.round != snapshot.round)
                || snapshot.phase < self.floor
            {
                return;
            }
            self.pending = None;
            self.round = snapshot.round;
            self.floor = snapshot.phase;
        }
        // The phase, round and ticket determine token identity, not metrics.
        if let (Some(old), Some(new)) = (&mut self.current, &next) {
            old.counters = new.counters;
        }
        if self.current != next {
            self.current = next;
        }
    }

    pub(super) fn send(
        &mut self,
        snapshot: &Arc<Snapshot>,
        action: ViewerAction,
        write: impl FnOnce(&str) -> io::Result<()>,
    ) -> io::Result<()> {
        // Repeated identical reports keep their identity. Replacing a ticket
        // or revoking the snapshot invalidates queued clicks even in one round.
        let current = self
            .current
            .as_ref()
            .filter(|r| Arc::ptr_eq(&r.snapshot, snapshot) && snapshot.allows(action))
            .ok_or_else(|| invalid("The window offer changed. Reload and try again."))?;
        let (command, floor) = match (action, &current.offer) {
            (ViewerAction::Accept, Some(ticket)) => {
                (format!("viewer-start {ticket}"), ViewerPhase::Accepted)
            }
            (ViewerAction::Skip, Some(ticket)) => {
                (format!("viewer-skip {ticket}"), ViewerPhase::Draining)
            }
            (ViewerAction::Rearm, None) => (
                format!("viewer-rearm {}", snapshot.round),
                ViewerPhase::Released,
            ),
            _ => return Err(invalid("Invalid window action.")),
        };
        write(&command)?;
        self.current = None;
        self.floor = floor;
        self.pending = Some(action);
        Ok(())
    }
}
