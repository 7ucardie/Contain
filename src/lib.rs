//! Contain: the one app of the Patina suite that acts. Pause, resume or end a process, put a file in
//! quarantine, block an address with macOS's firewall: each behind a dialog that says what happens
//! and whether it can be undone, each kept in a journal with Undo. The other apps only read; acting
//! is here, apart, and optional. Nothing here is ever started by AI: Contain has no command line and
//! no tool for Patina's AI mode.

pub mod firewall;
mod gui;
pub mod journal;
pub mod menu;
pub mod process;
pub mod quarantine;

pub use gui::{App, Do, Link, Target, actions, run};
pub use menu::{Menu, MenuItem};
