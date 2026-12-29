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
| Block an address | macOS's firewall (pf) drops all traffic to and from it, for every app, until this Mac restarts | Unblock |

- **Every action asks first**, in a dialog that says exactly what happens and whether it can be undone.
- **Every action is in the journal**, with Undo where it exists. The journal is a small file in
  `~/Library/Application Support/Contain` (`~/.local/share/contain` on Linux), next to the quarantine.
- **Never started by AI.** Contain has no tool in Patina's AI mode, and nothing on its command line
  names a target or acts: the one argument it reads is `--patina-module`, which Patina passes. Another
  app can hand it a process, file or address; acting still takes your click and your yes.
- **Never the wrong process.** A pid is checked against the start time Contain saw before any signal,
  so a pid given to another program in the meantime is left alone. Only your own processes: Contain
  never uses sudo for signals.
- **Blocking without touching the system's configuration.** Contain's rules live in an anchor of their
  own (`com.apple/250.Contain`), which macOS's pf.conf already loads. Changing pf needs root, so macOS
  asks for an administrator's password in its own dialog; Contain never sees it. Only something that
  parses as an IP address reaches the rules.

**Flows:** [docs/FLOWS.md](docs/FLOWS.md) shows an action and Undo step by step.

## Install

On a Mac, the app needs macOS 26 or newer.

Download `contain-<version>-darwin-arm64.tar.gz` (Apple silicon) or `-darwin-amd64.tar.gz` (Intel)
from the [latest release](https://github.com/7ucardie/Contain/releases/latest), unpack it and move
`Contain.app` to Applications. `SHA256SUMS` in the release lists the checksum of each file. The app is signed with a Developer ID and notarized by Apple, so macOS opens it
without asking.

Or [build it yourself](#build). A tag `vX.Y.Z` that matches the version in Cargo.toml makes a release:
the Release workflow runs CI, builds both archives and publishes them.

A release can also be started from GitHub's Actions tab, on a phone too: Release › Run workflow, with the tag (it must match the version in Cargo.toml). Publishing `patina-contain` to crates.io comes after, by hand, once the release has been tried: Publish › Run workflow publishes the commit of the release whose version is in Cargo.toml, and refuses when that release is not published yet. It needs the repository secret `CARGO_REGISTRY_TOKEN`.

**Where a download comes from.** Every file of a release, `SHA256SUMS` included, has a build attestation from GitHub: proof that this repository's Release workflow made it from the tagged commit. Check one with `gh attestation verify <file> -R 7ucardie/Contain`. It does not replace Apple's signature: the release signs the app with a Developer ID and has Apple notarize it, with the six signing secrets named at the top of .github/workflows/release.yml; a release made without them would be signed ad hoc, and macOS would ask once before opening it.

## As a Patina module

Patina installs Contain from its Apps window and runs `contain --patina-module`: Contain without a
window of its own, drawn inside Patina's. Patina sends it the mouse, the keyboard and its theme over
stdin; Contain answers with what it drew and its Contain menu over stdout (the protocol is
src/module.rs, the same file in Patina and every module). Lookups and actions run in that process, and
it quits when Patina tells it to or goes away.

Scout, Redline and Relay offer **Contain…** on a process, a file or an address: Patina opens Contain
with it filled in, and nothing more. The action still takes your click and the dialog's yes, and lands
in the same journal as in Contain's own window. Patina's AI mode never reaches Contain.

Blocking works the same as a module: the pf line goes to `osascript`, and macOS shows its own
administrator's password dialog, from the module's process as from the app's. Contain never asks for
the password itself, and as a module it takes its look from Patina.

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
sh packaging/macos-app.sh target/release/contain 0.1.0 out   # out/Contain.app, signed ad hoc
cargo fmt --check && cargo clippy --all-targets --locked -- -D warnings && cargo test --locked
```

## Part of the Patina suite

Contain works on its own, and is one of the apps of the [Patina suite](https://7ucardie.github.io/Patina/):
Redline (processes), RustDU (disk), Hangar (AI coding projects), Ignition (startup items), Spare
(backups), Relay (network), Scout (what stands out), Lookout (other computers and clusters) and
Contain (acting, after asking). [Patina](https://github.com/7ucardie/Patina) runs them in one window,
with one menu bar and links from one app to another. In Contain on its own, "Part of the Patina suite" at the bottom right of the window lists the
others, opens the ones you have installed and links to the download of the rest; inside Patina it is
not shown. The list is src/suite.rs, the same file in every app.

## Bills of materials

Every CI run stores what the build is made of under its Artifacts (`bom`): an SBOM and a CBOM (the
cryptography the crates and the system programs bring), CycloneDX 1.7, and the SBOM again in 1.6 for
tools that read no newer. They come from Patina's action, `.github/actions/bom`, pinned to a commit;
see [Patina's README](https://github.com/7ucardie/Patina#bills-of-materials).

## Layout

```text
src/journal.rs     what was done, when, and whether it was undone
src/process.rs     a process's start time and name from ps; signals after checking them
src/quarantine.rs  moving a file in and back out
src/firewall.rs    pf rules in Contain's anchor, loaded with the administrator's consent
src/gui.rs         the window: what to act on, the actions, the dialog, the journal
src/menu.rs        the suite's menu types
src/module.rs      the Patina module protocol, copied verbatim from Patina
tests/module.rs    the binary run as a module: hello, frames, a jump, Quit
packaging/         Contain.app for the release
```

## From crates.io

Published as `patina-contain` when a release is made:

```sh
cargo install patina-contain
```

It installs `contain`; the library is still called `contain` in Rust code.

## Support

Free and open source (MIT). [Sponsor on GitHub](https://github.com/sponsors/evandervecht) if it helps you.
