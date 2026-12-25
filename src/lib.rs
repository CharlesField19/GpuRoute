//! Testable application core. No production registry or configuration I/O happens at startup.
pub mod domain;
pub mod preferences;
pub mod settings;

#[path = "platform/atomic_file.rs"]
mod atomic_file;
