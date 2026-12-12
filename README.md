# Contain

The one app of the [Patina](https://github.com/7ucardie/Patina) suite that acts. The others only look;
when what they show is something you do not trust, Contain does something about it, and only after
you said yes.

| Action | What happens | Undo |
| --- | --- | --- |
| Pause a process | `SIGSTOP`: it stops running until resumed, no CPU, no network | Resume |
| End a process | `SIGTERM`: it is asked to quit and may save first | none |
| Force end a process | `SIGKILL`: it stops at once | none |
| Quarantine a file | Moved into Contain's folder, permissions down to read and write for you | Restore, with its old permissions |
| Block an address | macOS's firewall (pf) drops all traffic to and from it, for every app | Unblock |

- **Every action asks first**, in a dialog that says exactly what happens and whether it can be undone.
- **Every action is in the journal**, with Undo where it exists. The journal is a small file in
  `~/Library/Application Support/Contain` (`~/.local/share/contain` on Linux), next to the quarantine.
- **Never started by AI.** Contain has no command line and no tool in Patina's AI mode. Another app
  can hand it a process, file or address; acting still takes your click and your yes.
- **Never the wrong process.** A pid is checked against the start time Contain saw before any signal,
  so a pid given to another program in the meantime is left alone. Only your own processes: Contain
  never uses sudo for signals.
- **Blocking without touching the system's configuration.** Contain's rules live in an anchor of their
  own (`com.apple/250.Contain`), which macOS's pf.conf already loads. Changing pf needs root, so macOS
  asks for an administrator's password in its own dialog; Contain never sees it. Only something that
  parses as an IP address reaches the rules.

**Flows:** [docs/FLOWS.md](docs/FLOWS.md) shows an action and Undo step by step.

## Why a separate app

The rest of the suite promises to only read. Keeping every action here means you can leave Contain
out entirely, and that a bug or a misunderstanding elsewhere can never act. Redline's Quit and Force
Quit, Ignition's Disable and Spare's Back Up Now stay where they are, behind their own dialogs.

## Platforms

macOS first. On Linux pausing, ending and quarantine work the same; blocking an address is macOS only
for now.

## Build

```sh
cargo run --release
cargo fmt --check && cargo clippy --all-targets --locked -- -D warnings && cargo test --locked
```

## Layout

```text
src/journal.rs     what was done, when, and whether it was undone
src/process.rs     a process's start time and name from ps; signals after checking them
src/quarantine.rs  moving a file in and back out
src/firewall.rs    pf rules in Contain's anchor, loaded with the administrator's consent
src/gui.rs         the window: what to act on, the actions, the dialog, the journal
src/menu.rs        the suite's menu types
```

## From crates.io

Published as `patina-contain` when a release is made:

```sh
cargo install patina-contain
```

It installs `contain`; the library is still called `contain` in Rust code.

## Support

Free and open source (MIT). [Sponsor on GitHub](https://github.com/sponsors/evandervecht) if it helps you.
