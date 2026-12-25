#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod platform;
mod ui;

fn main() {
    if let Err(error) = ui::run() {
        // GUI-subsystem binaries have no console: always persist startup failures.
        let directory = std::env::temp_dir()
            .join("opencode")
            .join("gpuroute-preview");
        let _ = std::fs::create_dir_all(&directory);
        let _ = std::fs::write(directory.join("startup-error.txt"), &error);
        eprintln!("GpuRoute: {error}");
        std::process::exit(1);
    }
}
