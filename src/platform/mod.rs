pub mod font;
pub mod renderer;
pub mod window;

// The probe binary keeps its existing font adapter; future product UI imports
// these shared native adapters instead of compiling a second implementation.
#[cfg(windows)]
#[allow(unused_imports)]
pub use gpuroute::windows;
