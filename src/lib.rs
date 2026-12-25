//! Testable application core. No production registry or configuration I/O happens at startup.
pub mod domain;
pub mod preferences;
pub mod scanner;
pub mod settings;

#[cfg(windows)]
#[path = "platform/windows/mod.rs"]
pub mod windows;

#[path = "platform/atomic_file.rs"]
mod atomic_file;
