//! Native boundary. COM objects and OS handles never escape these adapters.
#[cfg(test)]
mod diagnostics;
pub mod discovery;
pub mod icons;
pub mod registry;
pub mod system;

pub use registry::NativePreferenceStore;
