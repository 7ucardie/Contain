//! Every action Contain took, kept in a small file next to its quarantine: what, on what, when, and
//! whether it was undone. The window lists it with Undo; nothing acts without a line here.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// SIGSTOP. `start` is the process's start time as `ps` gives it, to never touch a recycled pid.
    Pause {
        pid: i32,
        start: String,
        name: String,
    },
    /// SIGTERM, or SIGKILL with `force`. Cannot be undone.
    End {
        pid: i32,
        start: String,
        name: String,
        force: bool,
    },
    /// Moved into the quarantine folder; `mode` is the file's permission bits before.
    Quarantine {
        original: String,
        stored: String,
        mode: u32,
    },
    /// Outgoing and incoming traffic to this address dropped by the firewall.
    Block { address: String },
}

impl Action {
    pub fn kind(&self) -> &'static str {
        match self {
            Action::Pause { .. } => "pause",
            Action::End { force: false, .. } => "end",
            Action::End { force: true, .. } => "force-end",
            Action::Quarantine { .. } => "quarantine",
            Action::Block { .. } => "block",
        }
    }

    /// In words, for the list.
    pub fn text(&self) -> String {
        match self {
            Action::Pause { pid, name, .. } => format!("Paused {name} (pid {pid})"),
            Action::End {
                pid, name, force, ..
            } => format!(
                "{} {name} (pid {pid})",
                if *force { "Force-ended" } else { "Ended" }
            ),
            Action::Quarantine { original, .. } => format!("Quarantined {original}"),
            Action::Block { address } => format!("Blocked {address}"),
        }
    }

    pub fn can_undo(&self) -> bool {
        !matches!(self, Action::End { .. })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: u64,
    /// Unix seconds.
    pub at: i64,
    pub action: Action,
    pub undone: bool,
}

/// Fields may not hold a tab or a newline: they separate the file. A path with one is refused
/// before anything acts.
pub fn clean(s: &str) -> bool {
    !s.contains(['\t', '\n', '\r'])
}

pub fn line(e: &Entry) -> String {
    let undone = if e.undone { "undone" } else { "done" };
    let fields: Vec<String> = match &e.action {
        Action::Pause { pid, start, name } => vec![pid.to_string(), start.clone(), name.clone()],
        Action::End {
            pid, start, name, ..
        } => vec![pid.to_string(), start.clone(), name.clone()],
        Action::Quarantine {
            original,
            stored,
            mode,
        } => vec![original.clone(), stored.clone(), format!("{mode:o}")],
        Action::Block { address } => vec![address.clone()],
    };
    format!(
        "{}\t{}\t{}\t{}\t{}\n",
        e.id,
        e.at,
        e.action.kind(),
        undone,
        fields.join("\t")
    )
}

pub fn parse(text: &str) -> Vec<Entry> {
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            let (id, at, kind, undone) = (f.first()?, f.get(1)?, f.get(2)?, f.get(3)?);
            let rest = &f[4..];
            let action = match (*kind, rest) {
                ("pause", [pid, start, name]) => Action::Pause {
                    pid: pid.parse().ok()?,
                    start: start.to_string(),
                    name: name.to_string(),
                },
                ("end" | "force-end", [pid, start, name]) => Action::End {
                    pid: pid.parse().ok()?,
                    start: start.to_string(),
                    name: name.to_string(),
                    force: *kind == "force-end",
                },
                ("quarantine", [original, stored, mode]) => Action::Quarantine {
                    original: original.to_string(),
                    stored: stored.to_string(),
                    mode: u32::from_str_radix(mode, 8).ok()?,
                },
                ("block", [address]) => Action::Block {
                    address: address.to_string(),
                },
                _ => return None,
            };
            Some(Entry {
                id: id.parse().ok()?,
                at: at.parse().ok()?,
                action,
                undone: *undone == "undone",
            })
        })
        .collect()
}

/// Whether a restart of the Mac ended this block: the firewall's rules do not outlive one.
pub fn ended_by_restart(e: &Entry, booted: i64) -> bool {
    matches!(e.action, Action::Block { .. }) && e.at < booted
}

/// The addresses that are blocked now: blocked since this Mac started, and not undone.
pub fn blocked(entries: &[Entry], booted: i64) -> Vec<String> {
    let mut out: Vec<String> = entries
        .iter()
        .filter(|e| !e.undone && !ended_by_restart(e, booted))
        .filter_map(|e| match &e.action {
            Action::Block { address } => Some(address.clone()),
            _ => None,
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

/// When this Mac started, in Unix seconds; 0 when that is not known.
pub fn booted() -> i64 {
    #[cfg(target_os = "macos")]
    {
        // SAFETY: timeval is plain data for which zero is valid, and the kernel gets its real size.
        let mut t: libc::timeval = unsafe { std::mem::zeroed() };
        let mut size = std::mem::size_of::<libc::timeval>();
        let r = unsafe {
            libc::sysctlbyname(
                c"kern.boottime".as_ptr(),
                (&raw mut t).cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if r == 0 { t.tv_sec } else { 0 }
    }
    #[cfg(not(target_os = "macos"))]
    0
}

/// Contain's folder: the journal and the quarantine.
pub fn dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    Some(if cfg!(target_os = "macos") {
        home.join("Library/Application Support/Contain")
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local/share"))
            .join("contain")
    })
}

fn read(dir: &Path) -> Result<String, String> {
    match std::fs::read_to_string(dir.join("journal")) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        r => r.map_err(|e| format!("the journal could not be read: {e}")),
    }
}

pub fn load(dir: &Path) -> Result<Vec<Entry>, String> {
    read(dir).map(|t| parse(&t))
}

/// Changes the journal as it is on disk now, not as this window last saw it: Contain can be open on its
/// own and in Patina at once. A line that cannot be read stays. Written next to it and renamed over it.
pub fn update(dir: &Path, change: impl FnOnce(&mut Vec<Entry>)) -> Result<Vec<Entry>, String> {
    let io = |e: std::io::Error| format!("the journal could not be written: {e}");
    std::fs::create_dir_all(dir).map_err(io)?;
    // Held until this returns.
    let lock = std::fs::File::create(dir.join("journal.lock")).map_err(io)?;
    lock.lock().map_err(io)?;
    let old = read(dir)?;
    let mut entries = parse(&old);
    change(&mut entries);
    let mut text: String = entries.iter().map(line).collect();
    for unread in old.lines().filter(|l| parse(l).is_empty()) {
        text.push_str(unread);
        text.push('\n');
    }
    let tmp = dir.join("journal.new");
    std::fs::write(&tmp, text).map_err(io)?;
    std::fs::rename(&tmp, dir.join("journal")).map_err(io)?;
    Ok(entries)
}

/// Adds an action, under a number of its own when another window took this one meanwhile.
pub fn add(entries: &mut Vec<Entry>, mut e: Entry) {
    if entries.iter().any(|o| o.id == e.id) {
        e.id = next_id(entries);
    }
    entries.push(e);
}

pub fn next_id(entries: &[Entry]) -> u64 {
    entries.iter().map(|e| e.id).max().unwrap_or(0) + 1
}

/// Marks an entry undone, and with a block every other one of that address: the rule was one.
pub fn undo(entries: &mut [Entry], id: u64) {
    let block = entries
        .iter()
        .find(|e| e.id == id)
        .map(|e| e.action.clone())
        .filter(|a| matches!(a, Action::Block { .. }));
    for e in entries {
        e.undone |= e.id == id || Some(&e.action) == block.as_ref();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_action_reads_back() {
        let entries = vec![
            Entry {
                id: 1,
                at: 100,
                action: Action::Pause {
                    pid: 42,
                    start: "Sat Dec 12 18:00:01 2026".into(),
                    name: "agent".into(),
                },
                undone: false,
            },
            Entry {
                id: 2,
                at: 101,
                action: Action::End {
                    pid: 43,
                    start: "Sat Dec 12 18:00:02 2026".into(),
                    name: "curl".into(),
                    force: true,
                },
                undone: false,
            },
            Entry {
                id: 3,
                at: 102,
                action: Action::Quarantine {
                    original: "/Users/me/Downloads/installer".into(),
                    stored: "/q/3/installer".into(),
                    mode: 0o755,
                },
                undone: true,
            },
            Entry {
                id: 4,
                at: 103,
                action: Action::Block {
                    address: "203.0.113.9".into(),
                },
                undone: false,
            },
        ];
        let text: String = entries.iter().map(line).collect();
        assert_eq!(parse(&text), entries);
        assert_eq!(parse("garbage\n1\t2\tblock\tdone\n"), vec![]);
        assert_eq!(blocked(&entries, 103), vec!["203.0.113.9"]);
        // The Mac started after it: the rule is gone.
        assert_eq!(blocked(&entries, 104), Vec::<String>::new());
        assert!(!entries[1].action.can_undo() && entries[0].action.can_undo());
        assert_eq!(entries[1].action.text(), "Force-ended curl (pid 43)");
        assert!(!clean("a\tb") && clean("/Users/me/file name"));
    }

    #[test]
    fn two_windows_keep_each_others_lines() {
        let dir = std::env::temp_dir().join(format!("contain-j-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let block = |id, address: &str| Entry {
            id,
            at: 100,
            action: Action::Block {
                address: address.into(),
            },
            undone: false,
        };
        assert_eq!(load(&dir).unwrap(), vec![]);
        // Both saw an empty journal, so both call theirs number 1.
        update(&dir, |j| add(j, block(1, "203.0.113.9"))).unwrap();
        std::fs::write(
            dir.join("journal"),
            line(&block(1, "203.0.113.9")) + "a line of a newer Contain\n",
        )
        .unwrap();
        update(&dir, |j| add(j, block(1, "203.0.113.10"))).unwrap();
        let both = update(&dir, |j| add(j, block(1, "203.0.113.9"))).unwrap();
        assert_eq!(both.iter().map(|e| e.id).collect::<Vec<_>>(), [1, 2, 3]);
        let after = update(&dir, |j| undo(j, 3)).unwrap();
        assert_eq!(blocked(&after, 0), ["203.0.113.10"]);
        assert_eq!(load(&dir).unwrap(), after);
        assert!(read(&dir).unwrap().contains("a line of a newer Contain"));
        // Not text: refused, never taken for an empty journal and written over.
        std::fs::write(dir.join("journal"), b"\xff\xfe").unwrap();
        assert!(load(&dir).is_err() && update(&dir, |_| {}).is_err());
        assert_eq!(std::fs::read(dir.join("journal")).unwrap(), b"\xff\xfe");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn this_mac_started_before_now() {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap();
        assert!((1..=now.as_secs() as i64).contains(&booted()));
    }
}
