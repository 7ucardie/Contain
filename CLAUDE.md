# Contain

The one app of the Patina suite that acts: Rust (edition 2024), the same stack as
[Redline](https://github.com/7ucardie/Redline). A library with a window (`contain`, and `App::embedded`
for Patina). macOS first; pause, end and quarantine also work on Linux, blocking is macOS only.

## Checks

Run all three before saying a change works, and quote their result:

```sh
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

Keep the rules in plain functions with a test: `journal::parse`, `line`, `blocked`, `clean`,
`process::parse_ps`, `allowed`, `quarantine::check`, `stored_path`, `put` and `restore` (in a temp
folder), `firewall::parse_address`, `rules`, `shell`, `osascript_argv`, and for the window `actions`,
`explain` and `menus`. tests/module.rs runs the binary as a module: hello, a first frame, an
off-screen frame, a jump that fills in a process without acting, Quit, quitting when stdin closes, and
leaving a Patina of another protocol. A test may signal only a child it started itself, never another process, and
never runs `pfctl` or asks for a password. Fixtures use documentation addresses (192.0.2.x,
198.51.100.x, 203.0.113.x, 2001:db8::).

## Rules

- Code by [ponytail](https://github.com/DietrichGebert/ponytail): the smallest change that fully solves the task.
  In this order: leave it out, reuse what is here, std or macOS itself, a crate already in Cargo.toml, and only
  then new code. No new dependency for a few lines, no option or abstraction nobody asked for; deleting beats
  adding. Never cut checks on input from outside, errors that would lose data, security, accessibility or tests.
- Contain acts only after the user confirmed a dialog that says exactly what happens and whether it can
  be undone (`explain`). Every action is a line in the journal (src/journal.rs); everything but ending
  a process has Undo.
- Contain is never started by AI: no tool for Patina's AI mode, no action from a link without the
  dialog. The only argument is `--patina-module`, which Patina passes; nothing on the command line
  names a target or acts. A link or a jump from another app only fills in what to act on
  (`show_target`, `show_search`).
- A signal goes only to the process that started at the recorded start time (`process::allowed`),
  never to pid 0 or 1 or to Contain, and only to the user's own processes: no sudo.
- Quarantine moves one file into Contain's folder with mode 0600 and records its old mode; Restore
  refuses when something else took its place. Files of the operating system are never moved.
- Blocking uses pf in Contain's own anchor (`com.apple/250.Contain`), never the system's pf.conf. Only a
  parsed IP address reaches the rules; the shell line goes to `osascript` as an argument, and macOS
  asks for the password in its own dialog. Contain never sees, stores or asks for a password itself.
- The window never waits: lookups and actions run on threads and answer over a channel. Embedded it
  never sets visuals; Patina owns the look. The buttons and the Contain menu come from `actions`.
- `App::embedded`, `logic`, `ui`, `menus`, `menu_action`, `take_links`, `show_search` and
  `show_target` are what Patina builds against: change them together with Patina.
- src/module.rs is the Patina suite's module protocol, copied verbatim from Patina: never edit it here;
  change it in Patina and copy it into every module, and `cmp` it against Patina's. `contain
  --patina-module` serves `App` through it (`serve_module` in src/gui.rs), macOS only like Patina; its
  crates are macOS-only dependencies. Served, Contain takes its look from Patina, never sets visuals and
  asks for no password itself: blocking still goes to `osascript` and macOS's own dialog. A jump
  (`module::Request`) only fills in, as a link does; Contain sends no links. File panels, should Contain
  ever show one, go through `module::ask` and `module::answer`, never rfd directly.
- Releases come from a tag `vX.Y.Z` equal to the version in Cargo.toml, pushed or given to Run
  workflow: .github/workflows/release.yml runs CI, then bundles Contain.app with packaging/macos-app.sh for both Mac architectures, signed with the
  Developer ID and notarized when the signing secrets are set, ad hoc otherwise. Publishing `patina-contain` to crates.io is Patina's
  Publish apps, only for a version whose release is published, and from that release's tag.
- src/suite.rs is the Patina suite as an app on its own shows it, the same file in every app: change
  it in all of them at once. Its window and entry are only in the standalone window, never embedded.
- Comment only the why. Update README.md when an action, a rule or a script changes.
