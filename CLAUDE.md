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
`explain` and `menus`. A test may signal only a child it started itself, never another process, and
never runs `pfctl` or asks for a password. Fixtures use documentation addresses (192.0.2.x,
198.51.100.x, 203.0.113.x, 2001:db8::).

## Rules

- Contain acts only after the user confirmed a dialog that says exactly what happens and whether it can
  be undone (`explain`). Every action is a line in the journal (src/journal.rs); everything but ending
  a process has Undo.
- Contain is never started by AI: no command line, no tool for Patina's AI mode, no action from a link
  without the dialog. A link from another app only fills in what to act on (`show_target`).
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
- Comment only the why. Update README.md when an action, a rule or a script changes.
