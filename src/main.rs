#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod platform;
mod ui;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let outcome = export_notices(&args).unwrap_or_else(ui::run);
    if let Err(error) = outcome {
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

// Packaging-only path: no UI, configuration, registry, renderer or application actions.
// create_new prevents an explicit export from overwriting an existing user file.
fn export_notices(args: &[String]) -> Option<Result<(), String>> {
    use std::io::Write;
    if !args.iter().any(|arg| arg == "--export-notices") {
        return None;
    }
    Some((|| {
        if args.len() != 2 || args[0] != "--export-notices" {
            return Err("Use only --export-notices NEW_FILE".into());
        }
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&args[1])
            .map_err(|e| e.to_string())?;
        file.write_all(include_bytes!("../assets/third-party/NOTICES.txt"))
            .map_err(|e| e.to_string())
    })())
}

#[cfg(test)]
mod packaging_tests {
    use super::*;
    #[test]
    fn notice_export_is_exact_and_refuses_overwrite_or_combined_capabilities() {
        assert!(export_notices(&[]).is_none());
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "gpuroute-notices-{}-{nonce}.txt",
            std::process::id()
        ));
        let args = vec![
            "--export-notices".into(),
            path.to_string_lossy().into_owned(),
        ];
        export_notices(&args).unwrap().unwrap();
        assert_eq!(
            std::fs::read(&path).unwrap(),
            include_bytes!("../assets/third-party/NOTICES.txt")
        );
        assert!(export_notices(&args).unwrap().is_err());
        assert!(
            export_notices(&["--live".into(), "--export-notices".into()])
                .unwrap()
                .is_err()
        );
        std::fs::remove_file(path).unwrap();
    }
}
