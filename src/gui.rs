//! Contain's window, on its own or as a section of Patina: what to act on, the action behind a
//! dialog that says exactly what happens and whether it can be undone, and the journal with Undo.
//! Every action runs on a thread of its own; the window never waits on a process, the disk or the
//! password dialog.

use crate::firewall;
use crate::journal::{self, Action, Entry};
use crate::menu::{Menu, MenuItem};
use crate::process::{self, Proc, Signal};
use crate::quarantine;
use eframe::egui;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

/// What another app of the suite hands Contain to act on. Patina passes these in; Contain raises
/// no links of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Process(i32),
    File(PathBuf),
    Address(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {}

/// One thing Contain can do now. The buttons and the Contain menu are built from this one list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Do {
    Pause,
    Resume,
    End,
    ForceEnd,
    Quarantine,
    Block,
}

/// The actions with their labels, and whether each can be used with what is filled in. Plain, so
/// tested.
pub fn actions(process: Option<&Proc>, file: bool, address: bool) -> Vec<(Do, &'static str, bool)> {
    let stopped = process.is_some_and(|p| p.stopped);
    vec![
        (Do::Pause, "Pause Process…", process.is_some() && !stopped),
        (Do::Resume, "Resume Process…", stopped),
        (Do::End, "End Process…", process.is_some()),
        (Do::ForceEnd, "Force End Process…", process.is_some()),
        (Do::Quarantine, "Quarantine File…", file),
        (Do::Block, "Block Address…", address),
    ]
}

/// What the confirmation dialog is about.
#[derive(Clone, Debug, PartialEq)]
enum Pending {
    Signal(Do, Proc),
    Quarantine(PathBuf),
    Block(IpAddr),
    Undo(u64),
}

/// What happens, in the dialog's words, and whether it can be undone. Plain, so tested.
fn explain(p: &Pending, journal: &[Entry]) -> (String, String) {
    match p {
        Pending::Signal(Do::Pause, pr) => (
            format!("Pause {} (pid {})?", pr.name, pr.pid),
            "It stops running until you resume it: no CPU, no network, nothing. Resume undoes it.".into(),
        ),
        Pending::Signal(Do::Resume, pr) => (
            format!("Resume {} (pid {})?", pr.name, pr.pid),
            "It runs again from where it was paused.".into(),
        ),
        Pending::Signal(Do::ForceEnd, pr) => (
            format!("Force end {} (pid {})?", pr.name, pr.pid),
            "It is stopped at once, without a chance to save anything. This cannot be undone.".into(),
        ),
        Pending::Signal(_, pr) => (
            format!("End {} (pid {})?", pr.name, pr.pid),
            "It is asked to quit and may save first. This cannot be undone; if it does not quit, Force End stops it.".into(),
        ),
        Pending::Quarantine(path) => (
            format!("Put {} in quarantine?", path.display()),
            "It is moved into Contain's own folder and can no longer be run from there. Restore puts it back as it was.".into(),
        ),
        Pending::Block(a) => (
            format!("Block {a}?"),
            "All traffic to and from this address is dropped by macOS's firewall (pf), for every app. macOS asks for an administrator's password. Unblock undoes it.".into(),
        ),
        Pending::Undo(id) => {
            let what = journal
                .iter()
                .find(|e| e.id == *id)
                .map_or(String::new(), |e| e.action.text());
            (format!("Undo: {what}?"), "Contain reverses exactly this action.".into())
        }
    }
}

enum Msg {
    Looked(Result<Proc, String>),
    /// An action done: a new entry, or the id of one that was undone.
    Done(Result<Option<Entry>, String>, Option<u64>),
}

pub struct App {
    embedded: bool,
    journal: Vec<Entry>,
    pid: String,
    file: String,
    address: String,
    looked: Option<Result<Proc, String>>,
    pending: Option<Pending>,
    busy: bool,
    note: Option<Result<String, String>>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    wake: egui::Context,
}

impl App {
    pub fn embedded(ctx: &egui::Context) -> Self {
        Self::new(ctx, true)
    }

    pub fn new(ctx: &egui::Context, embedded: bool) -> Self {
        let (tx, rx) = channel();
        App {
            embedded,
            journal: journal::load(),
            pid: String::new(),
            file: String::new(),
            address: String::new(),
            looked: None,
            pending: None,
            busy: false,
            note: None,
            tx,
            rx,
            wake: ctx.clone(),
        }
    }

    pub fn is_embedded(&self) -> bool {
        self.embedded
    }

    pub fn take_links(&mut self) -> Vec<Link> {
        Vec::new()
    }

    /// Patina hands over what to act on; nothing happens until the user chooses an action.
    pub fn show_target(&mut self, t: Target) {
        match t {
            Target::Process(pid) => {
                self.pid = pid.to_string();
                self.look();
            }
            Target::File(p) => self.file = p.to_string_lossy().into_owned(),
            Target::Address(a) => self.address = a,
        }
    }

    /// A pid, a path or an address typed into the search of the suite.
    pub fn show_search(&mut self, text: &str) {
        let t = text.trim();
        if let Ok(pid) = t.parse::<i32>() {
            self.show_target(Target::Process(pid));
        } else if t.parse::<IpAddr>().is_ok() {
            self.address = t.to_string();
        } else if t.starts_with('/') {
            self.file = t.to_string();
        }
    }

    fn look(&mut self) {
        let Ok(pid) = self.pid.trim().parse::<i32>() else {
            self.looked = Some(Err("a pid is a number".into()));
            return;
        };
        let (tx, wake) = (self.tx.clone(), self.wake.clone());
        std::thread::spawn(move || {
            let r = process::look(pid).ok_or(format!("no process {pid}"));
            let _ = tx.send(Msg::Looked(r));
            wake.request_repaint();
        });
    }

    fn proc(&self) -> Option<&Proc> {
        self.looked.as_ref().and_then(|r| r.as_ref().ok())
    }

    fn current_actions(&self) -> Vec<(Do, &'static str, bool)> {
        let file = quarantine::check(std::path::Path::new(self.file.trim())).is_ok();
        let address = firewall::parse_address(&self.address).is_ok();
        actions(self.proc(), file, address)
    }

    fn ask(&mut self, d: Do) {
        let pending = match d {
            Do::Quarantine => Pending::Quarantine(PathBuf::from(self.file.trim())),
            Do::Block => match firewall::parse_address(&self.address) {
                Ok(a) => Pending::Block(a),
                Err(e) => {
                    self.note = Some(Err(e));
                    return;
                }
            },
            other => match self.proc() {
                Some(p) => Pending::Signal(other, p.clone()),
                None => return,
            },
        };
        self.pending = Some(pending);
    }

    fn next_id(&self) -> u64 {
        self.journal.iter().map(|e| e.id).max().unwrap_or(0) + 1
    }

    /// Runs what the dialog confirmed, on a thread.
    fn run(&mut self, p: Pending) {
        self.busy = true;
        let id = self.next_id();
        let at = now();
        let blocked = journal::blocked(&self.journal);
        let entry_of = move |action: Action| Entry {
            id,
            at,
            action,
            undone: false,
        };
        let journal = self.journal.clone();
        let (tx, wake) = (self.tx.clone(), self.wake.clone());
        std::thread::spawn(move || {
            let (result, undone) = match p {
                Pending::Signal(d, pr) => {
                    let sig = match d {
                        Do::Pause => Signal::Stop,
                        Do::Resume => Signal::Continue,
                        Do::End => Signal::Terminate,
                        _ => Signal::Kill,
                    };
                    let r = process::signal(pr.pid, &pr.start, sig).map(|()| match d {
                        Do::Pause => Some(entry_of(Action::Pause {
                            pid: pr.pid,
                            start: pr.start.clone(),
                            name: pr.name.clone(),
                        })),
                        Do::End | Do::ForceEnd => Some(entry_of(Action::End {
                            pid: pr.pid,
                            start: pr.start.clone(),
                            name: pr.name.clone(),
                            force: d == Do::ForceEnd,
                        })),
                        _ => None,
                    });
                    // Resuming by hand undoes the pause of that process, if Contain made it.
                    let undone = (d == Do::Resume)
                        .then(|| {
                            journal.iter().rev().find(|e| {
                                !e.undone
                                    && matches!(&e.action, Action::Pause { pid, start, .. } if *pid == pr.pid && *start == pr.start)
                            })
                        })
                        .flatten()
                        .map(|e| e.id);
                    (r, undone)
                }
                Pending::Quarantine(path) => {
                    let r = journal::dir()
                        .ok_or("no home folder".to_string())
                        .and_then(|root| {
                            quarantine::put(&root, id, &path).map(|(stored, mode)| {
                                Some(entry_of(Action::Quarantine {
                                    original: path.to_string_lossy().into_owned(),
                                    stored: stored.to_string_lossy().into_owned(),
                                    mode,
                                }))
                            })
                        });
                    (r, None)
                }
                Pending::Block(a) => {
                    let mut list: Vec<IpAddr> =
                        blocked.iter().filter_map(|b| b.parse().ok()).collect();
                    if !list.contains(&a) {
                        list.push(a);
                    }
                    let r = firewall::apply(&list).map(|()| {
                        Some(entry_of(Action::Block {
                            address: a.to_string(),
                        }))
                    });
                    (r, None)
                }
                Pending::Undo(target) => {
                    let r = match journal
                        .iter()
                        .find(|e| e.id == target)
                        .map(|e| e.action.clone())
                    {
                        Some(Action::Pause { pid, start, .. }) => {
                            process::signal(pid, &start, Signal::Continue)
                        }
                        Some(Action::Quarantine {
                            original,
                            stored,
                            mode,
                        }) => quarantine::restore(
                            std::path::Path::new(&original),
                            std::path::Path::new(&stored),
                            mode,
                        ),
                        Some(Action::Block { address }) => {
                            let list: Vec<IpAddr> = blocked
                                .iter()
                                .filter(|b| **b != address)
                                .filter_map(|b| b.parse().ok())
                                .collect();
                            firewall::apply(&list)
                        }
                        Some(Action::End { .. }) => Err("ending a process cannot be undone".into()),
                        None => Err("that entry is not in the journal".into()),
                    };
                    (r.map(|()| None), Some(target))
                }
            };
            let ok = result.is_ok();
            let _ = tx.send(Msg::Done(result, if ok { undone } else { None }));
            wake.request_repaint();
        });
    }

    fn poll(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Looked(r) => self.looked = Some(r),
                Msg::Done(r, undone) => {
                    self.busy = false;
                    match r {
                        Ok(entry) => {
                            if let Some(id) = undone
                                && let Some(e) = self.journal.iter_mut().find(|e| e.id == id)
                            {
                                e.undone = true;
                            }
                            let text = entry
                                .as_ref()
                                .map(|e| e.action.text())
                                .unwrap_or_else(|| "Undone.".into());
                            if let Some(e) = entry {
                                self.journal.push(e);
                            }
                            self.note = Some(match journal::save(&self.journal) {
                                Ok(()) => Ok(text),
                                Err(e) => {
                                    Err(format!("{text}, but the journal could not be saved: {e}"))
                                }
                            });
                            if !self.pid.is_empty() {
                                self.look();
                            }
                        }
                        Err(e) => self.note = Some(Err(e)),
                    }
                }
            }
        }
    }

    pub fn logic(&mut self, _ctx: &egui::Context, _active: bool) {
        self.poll();
    }

    pub fn menus(&self) -> Vec<Menu> {
        let items = self
            .current_actions()
            .into_iter()
            .enumerate()
            .map(|(i, (_, label, on))| {
                MenuItem::action(&format!("contain.{i}"), label).enabled(on && !self.busy)
            })
            .collect();
        vec![Menu {
            title: "Contain".into(),
            items,
        }]
    }

    pub fn menu_action(&mut self, _ctx: &egui::Context, id: &str) {
        if let Some(i) = id
            .strip_prefix("contain.")
            .and_then(|i| i.parse::<usize>().ok())
            && let Some((d, _, true)) = self.current_actions().into_iter().nth(i)
        {
            self.ask(d);
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        egui::Panel::bottom("contain-status").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if self.busy {
                    ui.spinner();
                }
                match &self.note {
                    Some(Ok(t)) => {
                        ui.label(t);
                    }
                    Some(Err(e)) => {
                        ui.label(egui::RichText::new(e).color(ui.visuals().error_fg_color));
                    }
                    None => {
                        ui.weak("Every action asks first, is kept in the journal, and is never started by AI.");
                    }
                }
            });
        });
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("Act on");
            ui.add_space(4.0);
            egui::Grid::new("contain-targets")
                .num_columns(3)
                .spacing([10.0, 6.0])
                .show(ui, |ui| {
                    // A text field in a grid is never wider than its column, which starts at the
                    // grid's minimum and so stayed there: the fields get their size explicitly.
                    let row = ui.spacing().interact_size.y;
                    ui.label("Process");
                    let r = ui.add_sized(
                        [120.0, row],
                        egui::TextEdit::singleline(&mut self.pid).hint_text("pid"),
                    );
                    if r.lost_focus() || r.changed() && self.pid.trim().parse::<i32>().is_ok() {
                        self.look();
                    }
                    match &self.looked {
                        Some(Ok(p)) => ui.label(format!(
                            "{}{}, started {}",
                            p.name,
                            if p.stopped { " (paused)" } else { "" },
                            p.start
                        )),
                        Some(Err(e)) => ui.weak(e),
                        None => ui.weak("Redline, Relay or Scout can hand one over"),
                    };
                    ui.end_row();
                    ui.label("File");
                    ui.add_sized(
                        [420.0, row],
                        egui::TextEdit::singleline(&mut self.file).hint_text("/path/to/file"),
                    );
                    let check = quarantine::check(std::path::Path::new(self.file.trim()));
                    match (&check, self.file.trim().is_empty()) {
                        (_, true) => ui.weak(""),
                        (Ok(()), _) => ui.weak("can go in quarantine"),
                        (Err(e), _) => ui.weak(e.as_str()),
                    };
                    ui.end_row();
                    ui.label("Address");
                    // Room for an IPv6 address.
                    ui.add_sized(
                        [280.0, row],
                        egui::TextEdit::singleline(&mut self.address).hint_text("203.0.113.9"),
                    );
                    match (
                        firewall::parse_address(&self.address),
                        self.address.trim().is_empty(),
                    ) {
                        (_, true) => ui.weak(""),
                        (Ok(_), _) => ui.weak(if cfg!(target_os = "macos") {
                            "can be blocked"
                        } else {
                            "blocking is macOS only"
                        }),
                        (Err(e), _) => ui.weak(e),
                    };
                    ui.end_row();
                });
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                for (d, label, on) in self.current_actions() {
                    if ui
                        .add_enabled(on && !self.busy, egui::Button::new(label))
                        .clicked()
                    {
                        self.ask(d);
                    }
                }
            });
            ui.add_space(12.0);
            ui.separator();
            ui.heading("Journal");
            if self.journal.is_empty() {
                ui.weak("Nothing done yet.");
            }
            let mut undo = None;
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Grid::new("contain-journal")
                        .num_columns(3)
                        .striped(true)
                        .spacing([12.0, 4.0])
                        .show(ui, |ui| {
                            for e in self.journal.iter().rev() {
                                ui.monospace(clock(e.at));
                                ui.label(e.action.text());
                                if e.undone {
                                    ui.weak("undone");
                                } else if e.action.can_undo() {
                                    let label = match e.action {
                                        Action::Quarantine { .. } => "Restore…",
                                        Action::Block { .. } => "Unblock…",
                                        _ => "Resume…",
                                    };
                                    if ui
                                        .add_enabled(!self.busy, egui::Button::new(label).small())
                                        .clicked()
                                    {
                                        undo = Some(e.id);
                                    }
                                } else {
                                    ui.weak("cannot be undone");
                                }
                                ui.end_row();
                            }
                        });
                });
            if let Some(id) = undo {
                self.pending = Some(Pending::Undo(id));
            }
        });
        self.dialog(&ctx);
    }

    fn dialog(&mut self, ctx: &egui::Context) {
        let Some(p) = self.pending.clone() else {
            return;
        };
        let (title, body) = explain(&p, &self.journal);
        let mut decided = None;
        egui::Modal::new(egui::Id::unique("contain-confirm")).show(ctx, |ui| {
            ui.set_width(440.0);
            ui.heading(&title);
            ui.add_space(4.0);
            ui.label(&body);
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let danger = matches!(p, Pending::Signal(Do::End | Do::ForceEnd, _));
                let go = if danger {
                    egui::Button::new(
                        egui::RichText::new("Do It").color(ui.visuals().error_fg_color),
                    )
                } else {
                    egui::Button::new("Do It")
                };
                if ui.add(go).clicked() {
                    decided = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    decided = Some(false);
                }
            });
        });
        match decided {
            Some(true) => {
                self.pending = None;
                self.run(p);
            }
            Some(false) => self.pending = None,
            None => {}
        }
    }
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// "2026-12-12 18:03", in UTC.
fn clock(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let s = secs.rem_euclid(86_400);
    // Civil date from days since the epoch (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}", s / 3600, s % 3600 / 60)
}

/// Contain on its own.
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Contain")
            .with_inner_size([900.0, 640.0])
            .with_min_inner_size([640.0, 420.0])
            .with_app_id("contain")
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/contain.png"))
                    .expect("bundled icon is a valid png"),
            ),
        ..Default::default()
    };
    eframe::run_native(
        "Contain",
        opts,
        Box::new(|cc| {
            Ok(Box::new(Window(
                App::new(&cc.egui_ctx, false),
                Suite::default(),
            )))
        }),
    )?;
    Ok(())
}

/// Contain as a module of the Patina window: this process looks up and acts, Patina shows what it
/// drew. Returns when Patina says Quit or goes away.
#[cfg(target_os = "macos")]
pub fn serve_module() -> std::io::Result<()> {
    crate::module::serve("Contain", env!("CARGO_PKG_VERSION"), App::embedded)
}

#[cfg(target_os = "macos")]
impl crate::module::Module for App {
    fn logic(&mut self, ctx: &egui::Context, active: bool) {
        App::logic(self, ctx, active);
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        App::ui(self, ui);
    }

    fn menus(&self) -> Vec<Menu> {
        App::menus(self)
    }

    fn menu_action(&mut self, ctx: &egui::Context, id: &str) {
        App::menu_action(self, ctx, id);
    }

    fn take_links(&mut self) -> Vec<crate::module::Link> {
        Vec::new()
    }

    /// A jump from another app only fills in what to act on; the dialog still asks.
    fn open(&mut self, request: crate::module::Request) {
        use crate::module::Request;
        match request {
            Request::Pid(pid) => self.show_target(Target::Process(pid)),
            Request::Search(text) => self.show_search(&text),
            Request::Folder(path) => self.show_target(Target::File(path)),
        }
    }
}

/// The app as the only thing in its own window, with the way to the rest of the suite.
struct Window(App, Suite);

/// Whether the suite window is open, and the bundles found when it opened.
#[derive(Default)]
struct Suite {
    open: bool,
    found: Option<Vec<Option<std::path::PathBuf>>>,
}

impl eframe::App for Window {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.0.logic(ctx, true);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        crate::suite::strip(ui, &mut self.1.open);
        self.0.ui(ui);
        let ctx = ui.ctx().clone();
        crate::suite::window(&ctx, &mut self.1.open, "Contain", &mut self.1.found);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proc(stopped: bool) -> Proc {
        Proc {
            pid: 42,
            start: "Sat Dec 12 18:00:01 2026".into(),
            name: "agent".into(),
            stopped,
        }
    }

    #[test]
    fn the_actions_follow_what_is_filled_in() {
        let none = actions(None, false, false);
        assert!(none.iter().all(|(_, _, on)| !on));
        let running = actions(Some(&proc(false)), false, true);
        let on: Vec<&str> = running.iter().filter(|a| a.2).map(|a| a.1).collect();
        assert_eq!(
            on,
            [
                "Pause Process…",
                "End Process…",
                "Force End Process…",
                "Block Address…"
            ]
        );
        let paused = actions(Some(&proc(true)), true, false);
        assert!(paused.iter().any(|a| a.0 == Do::Resume && a.2));
        assert!(paused.iter().any(|a| a.0 == Do::Pause && !a.2));
    }

    #[test]
    fn the_dialog_says_what_cannot_be_undone() {
        let (t, b) = explain(&Pending::Signal(Do::ForceEnd, proc(false)), &[]);
        assert_eq!(t, "Force end agent (pid 42)?");
        assert!(b.contains("cannot be undone"));
        let (_, b) = explain(&Pending::Signal(Do::Pause, proc(false)), &[]);
        assert!(b.contains("Resume undoes it"));
        let (_, b) = explain(&Pending::Block("203.0.113.9".parse().unwrap()), &[]);
        assert!(b.contains("administrator's password"));
        let j = vec![Entry {
            id: 3,
            at: 0,
            action: Action::Block {
                address: "203.0.113.9".into(),
            },
            undone: false,
        }];
        assert_eq!(
            explain(&Pending::Undo(3), &j).0,
            "Undo: Blocked 203.0.113.9?"
        );
    }

    #[test]
    fn the_menu_is_the_same_list_as_the_buttons() {
        let app = App::new(&egui::Context::default(), true);
        let labels: Vec<String> = app.menus()[0]
            .items
            .iter()
            .filter_map(|i| match i {
                MenuItem::Action { label, .. } => Some(label.clone()),
                _ => None,
            })
            .collect();
        let want: Vec<String> = actions(None, false, false)
            .iter()
            .map(|a| a.1.to_string())
            .collect();
        assert_eq!(labels, want);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn opening_from_patina_only_fills_in() {
        use crate::module::{Module, Request};
        let on_disk = || journal::dir().and_then(|d| std::fs::read(d.join("journal")).ok());
        let before = on_disk();
        let ctx = egui::Context::default();
        let mut app = App::embedded(&ctx);
        let journal = app.journal.clone();
        let me = std::process::id() as i32;
        app.open(Request::Pid(me));
        app.open(Request::Search("203.0.113.9".into()));
        app.open(Request::Folder(PathBuf::from("/tmp/contain-test-nothing")));
        assert_eq!(app.pid, me.to_string());
        assert_eq!(app.address, "203.0.113.9");
        assert_eq!(app.file, "/tmp/contain-test-nothing");
        // The lookup runs on a thread; wait for its answer, then check nothing else came.
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while app.looked.is_none() && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(20));
            Module::logic(&mut app, &ctx, true);
        }
        assert_eq!(app.proc().map(|p| p.pid), Some(me));
        assert_eq!(app.pending, None);
        assert!(!app.busy);
        assert_eq!(app.note, None);
        assert_eq!(app.journal, journal);
        assert_eq!(on_disk(), before);
        assert!(Module::take_links(&mut app).is_empty());
    }

    #[test]
    fn times_read_as_dates() {
        assert_eq!(clock(0), "1970-01-01 00:00");
        assert_eq!(clock(1_765_540_800), "2025-12-12 12:00");
    }
}
