//! Virtual machines are independent of Apple Container and Wayland.
//! AppKit only ever reads snapshots. One background owner serializes catalog
//! transactions, child lifecycle and replies; no disk or helper polling at idle.
mod guest_catalog;
mod library;
#[cfg(test)]
mod tests;
mod viewer;
mod worker;

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::config_file::invalid;
use crate::container_sessions::ProfileId;
use crate::event_loop_signal::Sender;
use crate::messages::CompositorMessage;
pub(crate) use guest_catalog::GuestCatalog;
use library::Library;
pub(crate) use library::architecture;
pub(crate) use library::{Draft, Entry, Provider, Translation};
pub(crate) use viewer::{ViewerAction, ViewerPhase};
pub(crate) use worker::Limits;
use worker::{Helper, Process};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum State {
    Starting,
    Installing,
    Running,
    Pausing,
    Paused,
    Resuming,
    Stopping,
    Stopped,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Boot {
    Disk,
    Installer,
    GuestTools,
    Viewer,
}

#[derive(Debug, Clone)]
pub(crate) struct Row {
    pub entry: Entry,
    pub state: State,
    pub issue: Option<String>,
    pub busy: bool,
    pub owned: bool,
    pub allocated: Option<u64>,
    pub can_install: bool,
    pub installer: bool,
    pub install_percent: Option<u8>,
    pub console: bool,
    pub shutdown_requested: bool,
    pub guest_catalog: Option<Arc<GuestCatalog>>,
    viewer: Option<Arc<viewer::Snapshot>>,
    viewer_counters: Option<viewer::Counters>,
    generation: Option<u64>,
}

impl Row {
    fn attention_required(&self) -> bool {
        self.issue.is_some() || self.shutdown_requested
    }

    pub fn active(&self) -> bool {
        self.generation.is_some()
    }
    pub fn catalog_source(&self) -> Option<(ProfileId, u64)> {
        self.guest_catalog.as_ref()?;
        Some((self.entry.spec.id, self.generation?))
    }
    pub fn command(&self, op: Op) -> Request {
        Request::Control(self.entry.spec.id, self.generation.unwrap_or(0), op)
    }
    pub fn shortcut(&self, supported: bool) -> Option<Request> {
        if self.active() {
            return (!self.entry.spec.provider.windows()
                && matches!(self.state, State::Running | State::Paused))
            .then(|| self.command(Op::Show));
        }
        (supported && !self.busy && self.allocated.is_some())
            .then(|| Request::Start(self.entry.clone(), Boot::Disk))
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct View {
    pub rows: Vec<Row>,
    pub folder: Option<PathBuf>,
    pub limits: Option<Limits>,
    pub error: Option<String>,
    pub working: bool,
}

impl View {
    pub(crate) fn viewer_available(&self) -> bool {
        self.limits
            .as_ref()
            .is_some_and(|limits| limits.surface_viewer && limits.arch == "arm64")
    }

    pub fn guest_catalog(&self, source: (ProfileId, u64)) -> Option<&GuestCatalog> {
        self.rows
            .iter()
            .find(|row| row.catalog_source() == Some(source))?
            .guest_catalog
            .as_deref()
    }

    pub fn supports(&self, entry: &Entry) -> bool {
        self.limits.as_ref().is_some_and(|limits| {
            limits.supports(entry.spec.provider, entry.spec.translation)
                && (entry.spec.provider == Provider::WindowsTcg || entry.spec.arch == limits.arch)
        })
    }

    // Never serialize Entry, paths, guest identity data or untrusted helper
    // messages into diagnostics shared with an MCP client.
    pub(crate) fn summary(&self, inventory: bool) -> serde_json::Value {
        use serde_json::json;
        let mut summary = json!({
            "cached": true,
            "working": self.working,
            "registered": self.rows.len(),
            "active_here": self.rows.iter().filter(|r|r.active()).count(),
            "host_arch": architecture(),
            "limits": self.limits,
            "attention_required": self.error.is_some() || self.rows.iter().any(Row::attention_required),
        });
        if inventory {
            summary["machines"] = self
                .rows
                .iter()
                .map(|r| {
                    let spec = &r.entry.spec;
                    let state = if r.busy {
                        json!("in_use_elsewhere")
                    } else if r.allocated.is_none() && !r.active() {
                        json!("unavailable")
                    } else {
                        json!(r.state)
                    };
                    let mut machine = json!({"name":spec.name,"state":state,"arch":spec.arch,"cpus":spec.cpus,
                    "provider":spec.provider, "translation":spec.translation,
                    "provider_available":self.limits.as_ref().map(|_| self.supports(&r.entry)),
                    "memory_mib":spec.memory_mib,"disk_gib":spec.disk_gib,
                    "allocated_bytes":r.allocated,"installer_attached":r.installer,
                    "install_percent":r.install_percent,
                    "console_visible":r.console,"shutdown_requested":r.shutdown_requested,
                    "attention_required":r.attention_required()});
                    if let Some(catalog) = &r.guest_catalog {
                        machine["guest_catalog"] = catalog.summary();
                    }
                    if let Some(phase) = r.viewer_phase() {
                        machine["viewer_phase"] = json!(phase);
                        if let Some(stats) = r.viewer_counters.and_then(|c| c.summary(phase)) {
                            machine["viewer_metrics"] = stats;
                        }
                    }
                    machine
                })
                .collect();
        }
        summary
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    Show,
    Pause,
    Resume,
    Shutdown,
    CancelInstall,
    Force,
    #[cfg(test)]
    Hide,
}
impl Op {
    fn wire(self, state: State) -> io::Result<&'static str> {
        use State::*;
        Ok(match (self, state) {
            (Self::Show, Running | Paused) => "show",
            #[cfg(test)]
            (Self::Hide, Running | Paused) => "hide",
            (Self::Pause, Running) => "pause",
            (Self::Resume, Paused) => "resume",
            (Self::Shutdown, Running) => "shutdown",
            (Self::CancelInstall, Installing) => "cancel-install",
            (Self::Force, Starting | Running | Paused | Pausing | Resuming | Stopping) => "force",
            _ => return Err(invalid("The machine state changed. Reload and try again.")),
        })
    }
}

#[derive(Debug, Clone)]
pub(crate) enum Request {
    Inspect,
    Refresh,
    Create(Draft),
    Register(PathBuf, Option<Entry>),
    Forget(Entry),
    Trash(Entry),
    Start(Entry, Boot),
    Control(ProfileId, u64, Op),
    Viewer(ProfileId, u64, Arc<viewer::Snapshot>, ViewerAction),
}

enum Message {
    Action(Request),
    Report(ProfileId, u64, Option<io::Result<worker::Event>>),
    Exit(mpsc::Sender<()>),
}

struct Session {
    entry: Entry,
    generation: u64,
    child: Process,
    state: State,
    console: bool,
    installer: bool,
    guest_catalog: Option<Arc<GuestCatalog>>,
    viewer: Option<viewer::Viewer>,
    install_percent: Option<u8>,
    shutdown_requested: bool,
    message: Option<String>,
    deadline: Option<Instant>,
}

struct Owner {
    index: PathBuf,
    helper: Helper,
    sender: mpsc::SyncSender<Message>,
    sessions: HashMap<ProfileId, Session>,
    serial: u64,
    view: View,
}

impl Owner {
    fn scan(&mut self) -> io::Result<()> {
        let mut previous = HashMap::new();
        let catalog = Library::load(&self.index)?;
        for row in self
            .view
            .rows
            .iter()
            .filter(|r| r.state == State::Failed && !r.active())
        {
            previous.insert(row.entry.spec.id, (row.entry.clone(), row.issue.clone()));
        }
        self.view.folder = catalog.folder;
        self.view.rows = catalog
            .entries
            .into_iter()
            .filter(|e| !self.sessions.contains_key(&e.spec.id))
            .chain(self.sessions.values().map(|s| s.entry.clone()))
            .map(|entry| {
                let inspection = entry.inspect();
                let active = self.sessions.get(&entry.spec.id);
                let info = inspection.as_ref().ok();
                let failure = previous
                    .remove(&entry.spec.id)
                    .filter(|(old, _)| old == &entry && info.is_some_and(|i| !i.busy));
                Row {
                    state: if failure.is_some() {
                        State::Failed
                    } else {
                        State::Stopped
                    },
                    generation: None,
                    guest_catalog: None,
                    viewer: None,
                    viewer_counters: None,
                    shutdown_requested: false,
                    console: false,
                    installer: false,
                    install_percent: None,
                    busy: active.is_none() && info.is_some_and(|i| i.busy),
                    owned: info.is_some_and(|i| i.owned),
                    allocated: info.map(|i| i.allocated),
                    can_install: info.is_some_and(|i| i.can_install),
                    issue: inspection
                        .err()
                        .map(|e| e.to_string())
                        .or_else(|| failure.and_then(|(_, msg)| msg)),
                    entry,
                }
            })
            .collect();
        self.view
            .rows
            .sort_by_cached_key(|r| r.entry.spec.name.to_lowercase());
        self.update_sessions();
        Ok(())
    }

    fn update_sessions(&mut self) {
        let viewer_available = self.view.viewer_available();
        for row in &mut self.view.rows {
            if let Some(session) = self.sessions.get(&row.entry.spec.id) {
                row.generation = Some(session.generation);
                row.state = session.state;
                row.console = session.console;
                row.shutdown_requested =
                    session.shutdown_requested && session.state == State::Running;
                row.installer = session.installer;
                row.guest_catalog = session.guest_catalog.clone();
                let viewer = session.viewer.as_ref().filter(|_| viewer_available);
                row.viewer = viewer.and_then(viewer::Viewer::snapshot);
                row.viewer_counters = viewer.and_then(viewer::Viewer::counters);
                row.install_percent = session.install_percent;
                row.issue = session.message.clone();
            }
        }
    }

    fn limits(&mut self) -> io::Result<Limits> {
        if self.view.limits.is_none() {
            self.view.limits = Some(self.helper.probe()?);
        }
        Ok(self.view.limits.clone().unwrap())
    }

    fn idle(&self, entry: &Entry) -> io::Result<()> {
        if self.sessions.contains_key(&entry.spec.id) {
            return Err(invalid("The virtual machine is already in use."));
        }
        Ok(())
    }

    fn boot(&mut self, entry: Entry, boot: Boot) -> io::Result<()> {
        self.idle(&entry)?;
        if boot == Boot::GuestTools && entry.spec.provider != Provider::Linux {
            return Err(invalid("Guest Tools require a Linux disk boot."));
        }
        let limits = self.limits()?;
        if boot == Boot::Viewer {
            viewer::check_boot(&entry)?;
            if !limits.surface_viewer {
                return Err(invalid("Window reception is unavailable on this Mac."));
            }
        }
        entry.spec.check_host(&limits)?;
        Library::load(&self.index)?.current(&entry)?;
        let installer = boot == Boot::Installer;
        entry.check_boot(installer)?;
        let id = entry.spec.id;
        self.serial += 1;
        let generation = self.serial;
        let tx = self.sender.clone();
        let child = self.helper.start(&entry, boot, &limits, move |event| {
            tx.send(Message::Report(id, generation, event)).is_ok()
        })?;
        self.sessions.insert(
            id,
            Session {
                entry,
                generation,
                child,
                state: State::Starting,
                console: false,
                installer,
                guest_catalog: GuestCatalog::initial(boot),
                viewer: viewer::Viewer::initial(boot),
                install_percent: None,
                shutdown_requested: false,
                message: None,
                deadline: Some(Instant::now() + Duration::from_secs(45)),
            },
        );
        Ok(())
    }

    fn session(&mut self, id: ProfileId, generation: u64) -> io::Result<&mut Session> {
        self.sessions
            .get_mut(&id)
            .filter(|s| s.generation == generation)
            .ok_or_else(|| invalid("The machine state changed. Reload and try again."))
    }

    fn action(&mut self, request: Request) -> io::Result<()> {
        match request {
            Request::Refresh | Request::Inspect => {
                let previously_available = self.view.viewer_available();
                self.view.limits = None;
                let probe = self.limits();
                if !self.view.viewer_available() {
                    for viewer in self.sessions.values_mut().filter_map(|s| s.viewer.as_mut()) {
                        viewer.update(None);
                    }
                    self.update_sessions();
                } else if !previously_available {
                    // A failed capability probe revoked the UI snapshot.
                    // Ask once for a fresh offer; don't poll a quiet guest.
                    for session in self.sessions.values_mut().filter(|s| s.viewer.is_some()) {
                        session.child.send("status")?;
                    }
                }
                probe?;
            }
            Request::Create(draft) => {
                let limits = self.limits()?;
                let (provider, translation) = (draft.provider, draft.translation);
                let entry = library::create(&self.index, draft, &limits, |path, id| {
                    self.helper.prepare(path, id, provider, translation)
                })?;
                self.boot(entry, Boot::Installer)?;
            }
            Request::Register(path, previous) => {
                if let Some(e) = &previous {
                    self.idle(e)?;
                }
                Library::edit(&self.index, |catalog| {
                    catalog.register(&path, previous.as_ref())
                })?;
            }
            Request::Forget(entry) => {
                self.idle(&entry)?;
                Library::edit(&self.index, |catalog| catalog.remove(&entry))?;
            }
            Request::Trash(entry) => {
                self.idle(&entry)?;
                Library::edit(&self.index, |catalog| catalog.remove(&entry)?.trash(trash))?;
            }
            Request::Start(entry, boot) => self.boot(entry, boot)?,
            Request::Control(id, generation, op) => {
                let session = self.session(id, generation)?;
                session.child.send(op.wire(session.state)?)?;
                session.message = None;
            }
            Request::Viewer(id, generation, snapshot, action) => {
                if !self.view.viewer_available() {
                    return Err(invalid("Window reception is unavailable on this Mac."));
                }
                let session = self.session(id, generation)?;
                let viewer = session
                    .viewer
                    .as_mut()
                    .filter(|_| session.state == State::Running && !session.shutdown_requested)
                    .ok_or_else(|| invalid("Window reception is not active."))?;
                viewer.send(&snapshot, action, |command| session.child.send(command))?;
                session.message = None;
                self.update_sessions();
            }
        }
        Ok(())
    }
}

impl Owner {
    fn report(&mut self, id: ProfileId, generation: u64, event: Option<io::Result<worker::Event>>) {
        let Some(s) = self
            .sessions
            .get_mut(&id)
            .filter(|s| s.generation == generation)
        else {
            return;
        };
        match event {
            Some(Ok(mut event)) => {
                s.state = event.state;
                s.install_percent = event
                    .install_percent
                    .filter(|p| *p <= 100 && event.state == State::Installing);
                s.console = event.console;
                s.shutdown_requested = event.shutdown_requested;
                s.message = event.issue(s.message.take());
                GuestCatalog::update(&mut s.guest_catalog, event.state, event.guest_catalog);
                if let Some(viewer) = &mut s.viewer {
                    viewer.update(event.viewer);
                }
                match s.state {
                    State::Starting => {}
                    State::Stopped | State::Failed => {
                        s.viewer = None;
                        s.deadline = Some(Instant::now() + Duration::from_secs(5))
                    }
                    _ => s.deadline = None,
                }
            }
            Some(Err(error)) => {
                s.child.close();
                s.state = State::Failed;
                s.guest_catalog = None;
                s.viewer = None;
                s.message = Some(error.to_string());
                s.deadline = Some(Instant::now() + Duration::from_secs(15));
            }
            None => {
                let mut s = self.sessions.remove(&id).unwrap();
                let result = s.child.finish(Instant::now() + Duration::from_secs(3));
                let failure = if s.state == State::Stopped && result.is_ok() {
                    None
                } else {
                    Some(s.message.unwrap_or_else(|| {
                        result.err().map(|e| e.to_string()).unwrap_or_else(|| {
                            "The virtual machine disconnected unexpectedly.".into()
                        })
                    }))
                };
                if let Some(row) = self.view.rows.iter_mut().find(|r| r.entry.spec.id == id) {
                    row.generation = None;
                    row.state = if failure.is_some() {
                        State::Failed
                    } else {
                        State::Stopped
                    };
                    row.console = false;
                    row.shutdown_requested = false;
                    row.installer = false;
                    row.guest_catalog = None;
                    row.viewer = None;
                    row.viewer_counters = None;
                    row.install_percent = None;
                    row.issue = failure;
                    if let Ok(info) = row.entry.inspect() {
                        row.allocated = Some(info.allocated);
                    }
                }
            }
        }
        self.update_sessions();
    }

    fn run(mut self, rx: mpsc::Receiver<Message>, publish: impl Fn(View)) {
        self.view.error = self.scan().err().map(|e| e.to_string());
        if !self.view.rows.is_empty() {
            self.view.error = self.limits().err().map(|e| e.to_string());
        }
        publish(self.view.clone());
        loop {
            let message = match self.sessions.values().filter_map(|s| s.deadline).min() {
                None => rx.recv().ok(),
                Some(d) => match rx.recv_timeout(d.saturating_duration_since(Instant::now())) {
                    Ok(msg) => Some(msg),
                    Err(mpsc::RecvTimeoutError::Disconnected) => None,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if let Some(s) = self.sessions.values_mut().find(|s| s.deadline == Some(d))
                        {
                            s.state = State::Failed;
                            s.message.get_or_insert_with(|| {
                                "The virtual machine helper timed out.".into()
                            });
                            let id = s.entry.spec.id;
                            let generation = s.generation;
                            self.report(id, generation, None);
                            publish(self.view.clone());
                        }
                        continue;
                    }
                },
            };
            match message {
                Some(Message::Action(request)) => {
                    let refresh = !matches!(request, Request::Control(..) | Request::Viewer(..));
                    let previous = if matches!(request, Request::Inspect) {
                        self.view.error.clone()
                    } else {
                        None
                    };
                    if refresh {
                        self.view.working = true;
                        self.view.error = None;
                        publish(self.view.clone());
                    }
                    let mut result = self.action(request);
                    if refresh {
                        result = result.and(self.scan());
                        self.view.working = false;
                    }
                    self.view.error = result.err().map(|e| e.to_string()).or(previous);
                }
                Some(Message::Report(id, generation, report)) => {
                    self.report(id, generation, report)
                }
                Some(Message::Exit(done)) => {
                    for s in self.sessions.values_mut() {
                        s.child.close();
                    }
                    let deadline = Instant::now() + Duration::from_secs(15);
                    for s in self.sessions.values_mut() {
                        let _ = s.child.finish(deadline);
                    }
                    self.sessions.clear();
                    let _ = done.send(());
                    break;
                }
                None => break,
            }
            publish(self.view.clone());
        }
    }
}

struct Controller {
    sender: mpsc::SyncSender<Message>,
    view: Arc<Mutex<View>>,
}

impl Controller {
    fn init(
        index: PathBuf,
        helper: PathBuf,
        notify: impl Fn() + Send + 'static,
    ) -> io::Result<Self> {
        let (sender, rx) = mpsc::sync_channel(64);
        let view = Arc::new(Mutex::new(View {
            working: true,
            ..View::default()
        }));
        let shared = view.clone();
        let actor = Owner {
            index,
            helper: Helper(helper),
            sender: sender.clone(),
            sessions: HashMap::new(),
            serial: 0,
            view: View::default(),
        };
        std::thread::Builder::new()
            .name("cw-machines".into())
            .spawn(move || {
                actor.run(rx, |new| {
                    *shared.lock().unwrap() = new;
                    notify();
                })
            })?;
        Ok(Self { sender, view })
    }

    fn exit(&self) {
        let (done, rx) = mpsc::channel();
        if self.sender.try_send(Message::Exit(done)).is_ok() {
            let _ = rx.recv_timeout(Duration::from_secs(16));
        }
    }
}

static SERVICE: OnceLock<Result<Controller, String>> = OnceLock::new();

pub(crate) fn initialize(tx: Sender<CompositorMessage>) {
    SERVICE.get_or_init(|| {
        let index = crate::container_sessions::config_path().with_file_name("machines.json");
        if !index.is_absolute() {
            return Err("Missing home directory.".into());
        }
        let helper = std::env::current_exe()
            .map_err(|e| e.to_string())?
            .with_file_name("cocoa-way-vm");
        Controller::init(index, helper, move || {
            let _ = tx.send_timeout(
                CompositorMessage::MachinesChanged,
                Duration::from_millis(500),
            );
        })
        .map_err(|e| e.to_string())
    });
}

pub(crate) fn snapshot() -> View {
    match SERVICE.get() {
        Some(Ok(service)) => service.view.lock().unwrap().clone(),
        Some(Err(error)) => View {
            error: Some(error.clone()),
            ..View::default()
        },
        None => View::default(),
    }
}

pub(crate) fn request(request: Request) -> Result<(), String> {
    let Some(Ok(service)) = SERVICE.get() else {
        return Err("Virtual machine manager is unavailable.".into());
    };
    service
        .sender
        .try_send(Message::Action(request))
        .map_err(|_| "Virtual machine manager is busy. Try again.".into())
}

pub(crate) fn shutdown() {
    if let Some(Ok(service)) = SERVICE.get() {
        service.exit();
    }
}

fn trash(path: &Path) -> io::Result<()> {
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    // Never fall back to permanent deletion if this volume has no Trash.
    objc2::rc::autoreleasepool(|_| unsafe {
        let url = NSURL::fileURLWithPath_isDirectory(
            &NSString::from_str(
                path.to_str()
                    .ok_or_else(|| invalid("Invalid machine folder."))?,
            ),
            true,
        );
        NSFileManager::defaultManager()
            .trashItemAtURL_resultingItemURL_error(&url, None)
            .map_err(|_| invalid("Cannot move this machine to the Trash. No files were deleted."))
    })
}
