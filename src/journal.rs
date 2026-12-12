//! Every action Contain took, kept in a small file next to its quarantine: what, on what, when, and
//! whether it was undone. The window lists it with Undo; nothing acts without a line here.

use std::path::PathBuf;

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

/// The addresses that are blocked now: blocked and not undone.
pub fn blocked(entries: &[Entry]) -> Vec<String> {
    let mut out: Vec<String> = entries
        .iter()
        .filter(|e| !e.undone)
        .filter_map(|e| match &e.action {
            Action::Block { address } => Some(address.clone()),
            _ => None,
        })
        .collect();
    out.sort();
    out.dedup();
    out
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

pub fn load() -> Vec<Entry> {
    dir()
        .and_then(|d| std::fs::read_to_string(d.join("journal")).ok())
        .map(|t| parse(&t))
        .unwrap_or_default()
}

/// The whole journal, written next to it and renamed over it.
pub fn save(entries: &[Entry]) -> Result<(), String> {
    let d = dir().ok_or("no home folder")?;
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let text: String = entries.iter().map(line).collect();
    let tmp = d.join("journal.new");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, d.join("journal")).map_err(|e| e.to_string())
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
        assert_eq!(blocked(&entries), vec!["203.0.113.9"]);
        assert!(!entries[1].action.can_undo() && entries[0].action.can_undo());
        assert_eq!(entries[1].action.text(), "Force-ended curl (pid 43)");
        assert!(!clean("a\tb") && clean("/Users/me/file name"));
    }
}
