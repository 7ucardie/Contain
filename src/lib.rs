//! Contain: the one app of the Patina suite that acts. Pause, resume or end a process, put a file in
//! quarantine, block an address with macOS's firewall: each behind a dialog that says what happens
//! and whether it can be undone, each kept in a journal with Undo. The other apps only read; acting
//! is here, apart, and optional. Nothing here is ever started by AI: nothing on the command line
//! names a target or acts, and there is no tool for Patina's AI mode.

pub mod firewall;
mod gui;
pub mod journal;
pub mod menu;
/// The Patina suite's module protocol, the same file in Patina and in every module.
#[cfg(target_os = "macos")]
pub mod module;
pub mod process;
pub mod quarantine;
/// The rest of the Patina suite, as the window on its own shows it; the same file in every app.
pub mod suite;

#[cfg(target_os = "macos")]
pub use gui::serve_module;
pub use gui::{App, Do, Link, Target, actions, run};
pub use menu::{Menu, MenuItem};
