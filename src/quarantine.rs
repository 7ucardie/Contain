//! A file in quarantine: moved into Contain's own folder with its permissions taken down to read and
//! write for its owner, so nothing runs it from where it was. Restore puts it back as it was, and
//! refuses when something else now has its place.

use std::path::{Path, PathBuf};

/// Where the file with this journal id goes: its own folder, so two files of one name never meet.
pub fn stored_path(root: &Path, id: u64, original: &Path) -> Option<PathBuf> {
    let name = original.file_name()?;
    Some(root.join("quarantine").join(id.to_string()).join(name))
}

/// What is refused before anything moves.
pub fn check(original: &Path) -> Result<(), String> {
    if !original.is_absolute() {
        return Err("the path must be absolute".into());
    }
    // The system's own files first: some are links (/usr/bin/true on Ubuntu), and the reason
    // should be the right one.
    let s = original.to_string_lossy();
    for system in ["/System/", "/usr/", "/bin/", "/sbin/", "/Library/Apple/"] {
        if s.starts_with(system) && !s.starts_with("/usr/local/") {
            return Err("a file of the operating system is never moved".into());
        }
    }
    let meta =
        std::fs::symlink_metadata(original).map_err(|e| format!("{}: {e}", original.display()))?;
    if !meta.is_file() {
        return Err("only a single file can go in quarantine, not a folder or a link".into());
    }
    if !crate::journal::clean(&s) {
        return Err("a path with a tab or a line break cannot be recorded".into());
    }
    Ok(())
}

/// Moves across disks too: a rename where it can, else a copy that is checked and then removed.
fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    match std::fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(_) => {
            std::fs::copy(from, to)?;
            if std::fs::metadata(from)?.len() != std::fs::metadata(to)?.len() {
                let _ = std::fs::remove_file(to);
                return Err(std::io::Error::other("the copy is not complete"));
            }
            std::fs::remove_file(from)
        }
    }
}

/// Puts a file in quarantine; returns where it went and its permission bits before. A folder that is
/// already there holds another file: the next free number is taken, so nothing is ever replaced.
pub fn put(root: &Path, mut id: u64, original: &Path) -> Result<(PathBuf, u32), String> {
    check(original)?;
    let mode = mode_of(original);
    std::fs::create_dir_all(root.join("quarantine")).map_err(|e| e.to_string())?;
    let stored = loop {
        let stored = stored_path(root, id, original).ok_or("no file name")?;
        match std::fs::create_dir(stored.parent().ok_or("no folder")?) {
            Ok(()) => break stored,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => id += 1,
            Err(e) => return Err(e.to_string()),
        }
    };
    move_file(original, &stored).map_err(|e| format!("could not move it: {e}"))?;
    set_mode(&stored, 0o600);
    Ok((stored, mode))
}

/// Back where it was, with its permissions.
pub fn restore(original: &Path, stored: &Path, mode: u32) -> Result<(), String> {
    if original.exists() {
        return Err(format!(
            "{} exists again: move that away first",
            original.display()
        ));
    }
    if let Some(parent) = original.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    move_file(stored, original).map_err(|e| format!("could not move it back: {e}"))?;
    set_mode(original, mode);
    if let Some(dir) = stored.parent() {
        let _ = std::fs::remove_dir(dir);
    }
    Ok(())
}

#[cfg(unix)]
fn mode_of(p: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p)
        .map(|m| m.permissions().mode() & 0o7777)
        .unwrap_or(0o644)
}

#[cfg(unix)]
fn set_mode(p: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_goes_in_and_comes_back_as_it_was() {
        let dir = std::env::temp_dir().join(format!("contain-q-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Downloads")).unwrap();
        let file = dir.join("Downloads/installer");
        std::fs::write(&file, b"#!/bin/sh\necho hi\n").unwrap();
        set_mode(&file, 0o755);
        let (stored, mode) = put(&dir, 7, &file).unwrap();
        assert_eq!(mode, 0o755);
        assert!(!file.exists());
        assert_eq!(stored, dir.join("quarantine/7/installer"));
        assert_eq!(mode_of(&stored), 0o600, "no longer executable");
        std::fs::write(&file, b"new").unwrap();
        assert!(
            restore(&file, &stored, mode)
                .unwrap_err()
                .contains("exists again")
        );
        std::fs::remove_file(&file).unwrap();
        restore(&file, &stored, mode).unwrap();
        assert_eq!(mode_of(&file), 0o755);
        assert_eq!(std::fs::read(&file).unwrap(), b"#!/bin/sh\necho hi\n");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_file_in_quarantine_is_never_replaced() {
        let dir = std::env::temp_dir().join(format!("contain-two-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for text in ["first", "second"] {
            std::fs::create_dir_all(dir.join(text)).unwrap();
            std::fs::write(dir.join(text).join("agent"), text).unwrap();
            // Two windows that both think 1 is free.
            put(&dir, 1, &dir.join(text).join("agent")).unwrap();
        }
        let read =
            |id: &str| std::fs::read_to_string(dir.join("quarantine").join(id).join("agent"));
        assert_eq!(read("1").unwrap(), "first");
        assert_eq!(read("2").unwrap(), "second");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_is_never_moved() {
        assert!(check(Path::new("relative/file")).is_err());
        assert!(
            check(Path::new("/usr/bin/true"))
                .unwrap_err()
                .contains("operating system")
        );
        assert!(
            check(&std::env::temp_dir())
                .unwrap_err()
                .contains("single file")
        );
        assert!(check(Path::new("/no/such/file")).is_err());
    }
}
