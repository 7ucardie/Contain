//! A process to act on: its start time and name from `ps`, so a pid that was given to another program
//! in the meantime is never signalled. Every signal is checked against the start time first.

use std::process::{Command, Stdio};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proc {
    pub pid: i32,
    /// `ps -o lstart`: "Sat Dec 12 18:00:01 2026", the same text as long as it is the same process.
    pub start: String,
    pub name: String,
    /// `ps -o stat` starts with T while it is stopped.
    pub stopped: bool,
}

/// `ps -o stat= -o lstart= -o comm= -p <pid>`: "T    Sat Dec 12 18:00:01 2026 /usr/bin/agent".
pub fn parse_ps(pid: i32, out: &str) -> Option<Proc> {
    let line = out.lines().find(|l| !l.trim().is_empty())?.trim_start();
    let (stat, rest) = line.split_once(char::is_whitespace)?;
    let rest = rest.trim_start();
    // lstart is always five words: weekday, month, day, time, year; days below 10 get two spaces.
    let words: Vec<&str> = rest.split_whitespace().collect();
    if words.len() < 6 {
        return None;
    }
    let start = words[..5].join(" ");
    let command = words[5..].join(" ");
    let name = command.rsplit('/').next().unwrap_or("").to_string();
    Some(Proc {
        pid,
        start,
        name,
        stopped: stat.starts_with('T'),
    })
}

/// Looks a process up now. Runs `ps`: call it on a thread.
pub fn look(pid: i32) -> Option<Proc> {
    if pid <= 1 {
        return None;
    }
    let out = Command::new("ps")
        .args([
            "-o",
            "stat=",
            "-o",
            "lstart=",
            "-o",
            "comm=",
            "-p",
            &pid.to_string(),
        ])
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    parse_ps(pid, &String::from_utf8_lossy(&out.stdout))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    Stop,
    Continue,
    Terminate,
    Kill,
}

impl Signal {
    fn raw(self) -> i32 {
        match self {
            Signal::Stop => libc::SIGSTOP,
            Signal::Continue => libc::SIGCONT,
            Signal::Terminate => libc::SIGTERM,
            Signal::Kill => libc::SIGKILL,
        }
    }
}

/// Whether a signal may go to this pid now: only to the process that started at `start`, never to
/// launchd or init, and never to Contain itself.
pub fn allowed(pid: i32, start: &str, now: Option<&Proc>) -> Result<(), String> {
    if pid <= 1 || pid == std::process::id() as i32 {
        return Err("Contain never signals pid 0, 1 or itself".into());
    }
    match now {
        None => Err(format!("process {pid} is gone")),
        Some(p) if p.start != start => Err(format!(
            "pid {pid} is now another program ({}): nothing was done",
            p.name
        )),
        Some(_) => Ok(()),
    }
}

/// Sends the signal after checking the start time again. Call it on a thread.
pub fn signal(pid: i32, start: &str, sig: Signal) -> Result<(), String> {
    allowed(pid, start, look(pid).as_ref())?;
    // SAFETY: kill with a checked pid > 1 and a valid signal number has no memory effects.
    let r = unsafe { libc::kill(pid, sig.raw()) };
    if r == 0 {
        Ok(())
    } else {
        Err(match std::io::Error::last_os_error().raw_os_error() {
            Some(libc::EPERM) => {
                format!("process {pid} belongs to another user: Contain only acts on yours")
            }
            Some(libc::ESRCH) => format!("process {pid} is gone"),
            _ => std::io::Error::last_os_error().to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ps_output_reads() {
        let p = parse_ps(
            42,
            "T    Sat Dec 12 18:00:01 2026 /Users/me/.updater/agent\n",
        )
        .unwrap();
        assert_eq!(p.start, "Sat Dec 12 18:00:01 2026");
        assert_eq!(p.name, "agent");
        assert!(p.stopped);
        let r = parse_ps(7, "Ss   Mon Jan  5 09:03:00 2026 sshd\n").unwrap();
        assert_eq!(
            (r.start.as_str(), r.stopped),
            ("Mon Jan 5 09:03:00 2026", false)
        );
        assert_eq!(parse_ps(1, ""), None);
    }

    #[test]
    fn a_recycled_pid_is_never_signalled() {
        let now = Proc {
            pid: 42,
            start: "Sat Dec 12 18:05:00 2026".into(),
            name: "other".into(),
            stopped: false,
        };
        assert!(
            allowed(42, "Sat Dec 12 18:00:01 2026", Some(&now))
                .unwrap_err()
                .contains("another program")
        );
        assert!(allowed(42, &now.start, Some(&now)).is_ok());
        assert!(allowed(42, &now.start, None).unwrap_err().contains("gone"));
        assert!(allowed(1, "", Some(&now)).is_err());
        assert!(allowed(std::process::id() as i32, &now.start, Some(&now)).is_err());
    }

    #[test]
    fn a_child_of_this_test_is_paused_resumed_and_ended() {
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let pid = child.id() as i32;
        let p = look(pid).unwrap();
        assert_eq!(p.name, "sleep");
        signal(pid, &p.start, Signal::Stop).unwrap();
        // The kernel shows the stop a moment later, longer on a busy CI runner: wait up to 5 s.
        let stopped = (0..50).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(100));
            look(pid).unwrap().stopped
        });
        assert!(stopped);
        signal(pid, &p.start, Signal::Continue).unwrap();
        signal(pid, &p.start, Signal::Terminate).unwrap();
        child.wait().unwrap();
        assert!(signal(pid, &p.start, Signal::Terminate).is_err());
    }
}
