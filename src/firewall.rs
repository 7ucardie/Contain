//! Blocking an address with macOS's own firewall, pf: Contain's rules live in an anchor of their own
//! under `com.apple/`, which the system's pf.conf already loads, so nothing of the system's
//! configuration is edited. Changing pf needs root: macOS asks for an administrator's password in
//! its own dialog (`do shell script … with administrator privileges`); Contain never sees it.

use std::net::IpAddr;

pub const ANCHOR: &str = "com.apple/250.Contain";

/// Only an address that parses as one: nothing else reaches the rules or the shell.
pub fn parse_address(text: &str) -> Result<IpAddr, String> {
    text.trim()
        .parse::<IpAddr>()
        .map_err(|_| format!("{text:?} is not an IP address"))
        .and_then(|a| {
            if a.is_loopback() || a.is_unspecified() || a.is_multicast() {
                Err("loopback, unspecified and multicast addresses are not blocked".into())
            } else {
                Ok(a)
            }
        })
}

/// The anchor's rules: traffic to and from each address dropped.
pub fn rules(addresses: &[IpAddr]) -> String {
    let mut s = String::new();
    for a in addresses {
        s.push_str(&format!(
            "block drop out quick to {a}\nblock drop in quick from {a}\n"
        ));
    }
    s
}

/// The shell line that loads the rules (or flushes the anchor when there are none) and makes sure
/// pf is on. It fails when either did not happen: Contain only calls an address blocked when it is.
/// The rules come in on a here-document of addresses already parsed as IP addresses.
pub fn shell(addresses: &[IpAddr]) -> String {
    if addresses.is_empty() {
        format!("/sbin/pfctl -a {ANCHOR} -F rules")
    } else {
        format!(
            "/sbin/pfctl -a {ANCHOR} -f - <<'RULES' || exit 1\n{}RULES\n/sbin/pfctl -E\n\
             /sbin/pfctl -s info | grep -q 'Status: Enabled' || {{ echo 'the firewall (pf) is not on' >&2; exit 1; }}",
            rules(addresses)
        )
    }
}

/// `osascript` with the shell line as an argument, run with administrator privileges: macOS shows its
/// own password dialog.
pub fn osascript_argv(shell: &str) -> Vec<String> {
    [
        "osascript",
        "-e",
        "on run argv",
        "-e",
        "do shell script (item 1 of argv) with administrator privileges",
        "-e",
        "end run",
        shell,
    ]
    .map(String::from)
    .to_vec()
}

/// Loads exactly these addresses as Contain's block list. macOS only. Call it on a thread: it waits
/// for the password dialog.
pub fn apply(addresses: &[IpAddr]) -> Result<(), String> {
    if !cfg!(target_os = "macos") {
        return Err("blocking an address is macOS only for now".into());
    }
    let out = std::process::Command::new("/usr/bin/osascript")
        .args(&osascript_argv(&shell(addresses))[1..])
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(if err.contains("-128") || err.contains("User canceled") {
            "the password dialog was cancelled: nothing changed".into()
        } else {
            err.trim().to_string()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_addresses_get_through() {
        assert_eq!(
            parse_address(" 203.0.113.9 ").unwrap().to_string(),
            "203.0.113.9"
        );
        assert!(parse_address("2001:db8::1").is_ok());
        assert!(parse_address("203.0.113.9; rm -rf /").is_err());
        assert!(parse_address("example.com").is_err());
        assert!(parse_address("127.0.0.1").is_err());
        assert!(parse_address("0.0.0.0").is_err());
    }

    #[test]
    fn the_rules_and_the_shell_line() {
        let a = vec![
            parse_address("203.0.113.9").unwrap(),
            parse_address("2001:db8::1").unwrap(),
        ];
        assert_eq!(
            rules(&a),
            "block drop out quick to 203.0.113.9\nblock drop in quick from 203.0.113.9\nblock drop out quick to 2001:db8::1\nblock drop in quick from 2001:db8::1\n"
        );
        let s = shell(&a);
        assert!(s.starts_with("/sbin/pfctl -a com.apple/250.Contain -f - <<'RULES' || exit 1\nblock drop out quick to 203.0.113.9"));
        assert!(s.contains("RULES\n/sbin/pfctl -E"));
        assert_eq!(shell(&[]), "/sbin/pfctl -a com.apple/250.Contain -F rules");
        let argv = osascript_argv(&s);
        assert_eq!(
            argv.last().unwrap(),
            &s,
            "the line is an argument, never part of the script"
        );
        assert!(argv[4].contains("with administrator privileges"));
    }

    /// The shell line with a stand-in for pfctl that fails, or does not turn pf on.
    #[cfg(unix)]
    #[test]
    fn a_firewall_that_refuses_is_an_error() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("contain-pf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fake = dir.join("pfctl");
        let run = |body: &str| {
            std::fs::write(&fake, format!("#!/bin/sh\ncat > /dev/null\n{body}\n")).unwrap();
            std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
            let line = shell(&[parse_address("203.0.113.9").unwrap()])
                .replace("/sbin/pfctl", fake.to_str().unwrap());
            std::process::Command::new("/bin/sh")
                .args(["-c", &line])
                .stdin(std::process::Stdio::null())
                .output()
                .unwrap()
                .status
                .success()
        };
        assert!(run("echo 'Status: Enabled for 0 days'"));
        assert!(!run(
            "[ \"$1\" = -a ] && exit 1; echo 'Status: Enabled for 0 days'"
        ));
        assert!(!run("echo 'Status: Disabled'"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
