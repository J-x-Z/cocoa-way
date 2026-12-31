//! The helper owns the offer. Only an opaque, per-observation snapshot goes
//! to AppKit; the owner checks it again before writing to the command pipe.
use std::fmt;
use std::io;
use std::num::NonZeroU64;
use std::sync::Arc;

use serde::{Deserialize, Deserializer};

use super::{Boot, Entry, Provider, Request, Row, State};
use crate::config_file::invalid;

pub(super) const NO_CLIPBOARD: &str = "This VM helper does not support manual clipboard.";
pub(super) const NO_PLAYBACK: &str =
    "This VM helper does not support audio output for app windows.";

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
    Pick(u8),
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

#[derive(PartialEq, Eq)]
pub(crate) struct Snapshot {
    phase: ViewerPhase,
    round: u64,
    choices: Option<Vec<String>>,
}

// Rows and requests derive Debug. Guest labels belong only in the local picker.
impl fmt::Debug for Snapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.phase.fmt(f)
    }
}

impl Snapshot {
    fn allows(&self, action: ViewerAction) -> bool {
        match action {
            ViewerAction::Accept => self.phase == ViewerPhase::Offered && self.choices.is_none(),
            ViewerAction::Pick(index) => {
                self.phase == ViewerPhase::Offered
                    && self
                        .choices
                        .as_ref()
                        .is_some_and(|names| usize::from(index) < names.len())
            }
            ViewerAction::Skip => self.phase == ViewerPhase::Offered,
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

    // Host opt-in for this boot only, not a guest acknowledgement or transfer.
    pub(crate) fn viewer_clipboard(&self) -> bool {
        self.active() && self.viewer_clipboard
    }

    // Playback is a VM-wide device; it outlives individual application windows.
    pub(crate) fn viewer_playback(&self) -> bool {
        self.active() && self.viewer_playback
    }

    pub(crate) fn viewer_choices(&self) -> Option<&[String]> {
        self.current_viewer()?.choices.as_deref()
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
    viewer_choices: Option<Vec<String>>,
    #[serde(default, deserialize_with = "present")]
    viewer_retry_round: Option<NonZeroU64>,
    #[serde(default)]
    viewer_notice: bool,
}

fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(de: D) -> Result<Option<T>, D::Error> {
    T::deserialize(de).map(Some)
}

fn valid_choices(names: &[String]) -> bool {
    (1..=8).contains(&names.len())
        && names.iter().enumerate().all(|(i, name)| {
            let bytes = name.as_bytes();
            (1..=48).contains(&bytes.len())
                && bytes[0].is_ascii_alphanumeric()
                && bytes[1..]
                    .iter()
                    .all(|&c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'+' | b'-'))
                && !names[..i]
                    .iter()
                    .any(|other| name.eq_ignore_ascii_case(other))
        })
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
        if let Some(names) = &wire.viewer_choices
            && (phase != ViewerPhase::Offered || !valid_choices(names))
        {
            return None;
        }
        Some(Self {
            snapshot: Arc::new(Snapshot {
                phase,
                round: round.get(),
                choices: wire.viewer_choices,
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
    pub(super) clipboard: bool,
    pub(super) playback: bool,
    choices_at_boot: bool,
    choices_enabled: bool,
    // Retain the binding, not permission to click, across pause and command rejection.
    offered: Option<(String, Arc<Snapshot>)>,
    pending: Option<ViewerAction>,
    current: Option<Report>,
}

impl Viewer {
    pub(super) fn initial(boot: Boot, choices_enabled: bool) -> Option<Self> {
        if (boot.clipboard() || boot.playback()) && !choices_enabled {
            return None;
        }
        boot.is_viewer().then_some(Self {
            round: 0,
            floor: ViewerPhase::Waiting,
            clipboard: boot.clipboard(),
            playback: boot.playback(),
            choices_at_boot: choices_enabled,
            choices_enabled,
            offered: None,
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

    // Re-probing can revoke a picker, never upgrade a running legacy helper.
    // Return true only when this session needs a fresh status report.
    pub(super) fn refresh_choices(&mut self, supported: bool) -> bool {
        let enabled = self.choices_at_boot && supported;
        if self.choices_enabled == enabled {
            return false;
        }
        self.choices_enabled = enabled;
        if !enabled
            && self
                .current
                .as_ref()
                .is_some_and(|r| r.snapshot.choices.is_some())
        {
            self.current = None;
        }
        enabled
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
                    || self.offered.as_ref().map(|(ticket, _)| ticket) != report.offer.as_ref()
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
            if let Some(ticket) = &report.offer {
                // The same ticket cannot change order or switch to/from legacy start.
                if (snapshot.choices.is_some() && !self.choices_enabled)
                    || self
                        .offered
                        .as_ref()
                        .is_some_and(|(old, bound)| old == ticket && bound != snapshot)
                {
                    self.current = None;
                    return;
                }
                if self.offered.as_ref().is_none_or(|(old, _)| old != ticket) {
                    self.offered = Some((ticket.clone(), snapshot.clone()));
                }
            } else {
                self.offered = None;
            }
            self.pending = None;
            self.round = snapshot.round;
            self.floor = snapshot.phase;
        }
        // The phase, round, ticket and ordered choices determine identity, not metrics.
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
            (ViewerAction::Pick(index), Some(ticket)) => (
                format!("viewer-pick {ticket} {index}"),
                ViewerPhase::Accepted,
            ),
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

// FVPROV1 14157 W3siYm9keSI6eyJhY3Rvcl9rZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwiYWxnb3JpdGhtIjoiRWQyNTUxOSIsImF1dGhvciI6IkoteC1aL0NvY29hLVdheSIsImNvbnRlbnRfc2hhMjU2IjoiYTc5M2IxNTNjNjM2NDJjNmE5NzM4ODhmZWJhODA0ZjhhMTU2MGI2Njg0MDA1NzM3MDY5MDc1OTlhYjdlZjdiMSIsImNvcHlfaWQiOiJ2My4wLjAtcHJldmlldy4xIiwiY3JlYXRlZF9hdCI6IjIwMjYtMTItMzEiLCJlZGl0aW9uIjoicHJldmlldyIsImlzc3Vlcl9wb2xpY3kiOm51bGwsImtpbmQiOiJjcmVhdGUiLCJtb2RlIjoic2VsZl9zaWduIiwicGFyZW50X3ZlcnNpb24iOm51bGwsInByZXZpb3VzX3JlY29yZF9zaGEyNTYiOm51bGwsInNjaGVtYSI6ImZpbGV2ZWlsLnByb3ZlbmFuY2Uuc2lnbmF0dXJlLnYyIiwic2VxdWVuY2UiOjAsInRyYW5zZmVyX3RvX2tleV9pZCI6bnVsbCwidmVyc2lvbiI6InYzLjAuMC1wcmV2aWV3LjEiLCJ3b3JrX2lkIjoiaHR0cHM6Ly9naXRodWIuY29tL0oteC1aL2NvY29hLXdheS9zb3VyY2Uvc3JjL21hY2hpbmVzL3ZpZXdlci5ycyJ9LCJzaWduYXR1cmVzIjpbeyJrZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwicHVibGljX2tleV9oZXgiOiJhZGIzZTE3Y2QxMmY5NTZkMDA3MGUxNjYzZjUzMTUzN2ZjZWRmNzMwOGQwMTY1OGZlYTQ1NmZlZWE4ZjdmYmM1Iiwic2lnbmF0dXJlX2hleCI6IjBkZDJhYWViZWEzMmNlYzQ2ZjA5NGE3NThhZGZhNTcxNDAxNzNiODlmOTMxOTM2ZjA3MjhhMDI2YWNhYjhmM2NiMDA5NGNlZTVkM2EyZDg0M2JjZTk4OGViMTMwMDA0NzBlZjZlOTQ2MTk4YWI2OTAxMTBhNDkyMWQzNGRhMTA5In1dfV0= FVPROV1-END
