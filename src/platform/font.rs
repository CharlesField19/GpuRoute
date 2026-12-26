//! One immutable system-font mapping per process. Avoids retaining two owned copies
//! of a large CJK collection in egui/ab_glyph. Font changes require process restart.
use std::{
    fs::{File, OpenOptions},
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    sync::OnceLock,
};
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::HANDLE,
        System::Memory::{
            CreateFileMappingW, MapViewOfFile, UnmapViewOfFile, FILE_MAP_READ,
            MEMORY_MAPPED_VIEW_ADDRESS, PAGE_READONLY,
        },
    },
};

struct FontMapping {
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    len: usize,
    path: PathBuf,
    _mapping: OwnedHandle,
    _file: File,
}
// SAFETY: The view is read-only, its backing file cannot be opened for writing or
// deletion while held, and the immutable mapping is never mutated through this API.
unsafe impl Send for FontMapping {}
unsafe impl Sync for FontMapping {}

impl FontMapping {
    fn open(path: &Path) -> Result<Self, String> {
        let file = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(path)
            .map_err(|e| e.to_string())?;
        let len = usize::try_from(file.metadata().map_err(|e| e.to_string())?.len())
            .map_err(|e| e.to_string())?;
        if len == 0 || len > 128 * 1024 * 1024 {
            return Err("Unsupported system font size".into());
        }
        // SAFETY: Valid live file handle, read-only file mapping, no mapping name.
        let mapping = unsafe {
            CreateFileMappingW(
                HANDLE(file.as_raw_handle()),
                None,
                PAGE_READONLY,
                0,
                0,
                PCWSTR::null(),
            )
        }
        .map_err(|e| e.to_string())?;
        // SAFETY: Successful CreateFileMappingW transfers ownership of this handle.
        let mapping = unsafe { OwnedHandle::from_raw_handle(mapping.0) };
        // SAFETY: Valid read-only mapping; map the entire nonempty file.
        let view =
            unsafe { MapViewOfFile(HANDLE(mapping.as_raw_handle()), FILE_MAP_READ, 0, 0, 0) };
        if view.Value.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(Self {
            view,
            len,
            path: path.to_owned(),
            _mapping: mapping,
            _file: file,
        })
    }

    fn bytes(&self) -> &[u8] {
        // SAFETY: Mapping is valid for len bytes and remains live for self's lifetime.
        unsafe { std::slice::from_raw_parts(self.view.Value.cast(), self.len) }
    }
}

impl Drop for FontMapping {
    fn drop(&mut self) {
        // SAFETY: Exactly one unmap per successful MapViewOfFile; no bytes outlive self.
        let _ = unsafe { UnmapViewOfFile(self.view) };
    }
}

pub fn system_cjk() -> Result<(&'static [u8], &'static Path), &'static str> {
    static FONT: OnceLock<Result<FontMapping, String>> = OnceLock::new();
    FONT.get_or_init(|| {
        let windir = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let override_font = std::env::var("GPUROUTE_PROBE_FONT").ok();
        let candidates = override_font
            .as_deref()
            .map(|name| vec![name])
            .unwrap_or_else(|| vec!["msyh.ttc", "msyh.ttf", "simsun.ttc", "simhei.ttf"]);
        for candidate in candidates {
            if let Ok(mapping) = FontMapping::open(&windir.join("Fonts").join(candidate)) {
                return Ok(mapping);
            }
        }
        Err("No readable system Chinese font".into())
    })
    .as_ref()
    .map(|font| (font.bytes(), font.path.as_path()))
    .map_err(String::as_str)
}

#[derive(Clone, Debug)]
pub struct FontChoice {
    pub family: String,
    pub path: PathBuf,
    pub index: u32,
    pub mono: bool,
}

/// Enumerate actual font faces, including TTC indices, without retaining their bytes.
/// Used to resolve automatic startup faces;
/// unrelated font bytes are mapped temporarily, then released, never retained.
pub fn installed_fonts() -> Vec<FontChoice> {
    let mut directories = vec![std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
        .join("Fonts")];
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        directories.push(PathBuf::from(local).join("Microsoft/Windows/Fonts"));
    }
    let mut choices = std::collections::BTreeMap::new();
    let mut ranks = std::collections::BTreeMap::new();
    for directory in directories {
        let Ok(files) = std::fs::read_dir(directory) else {
            continue;
        };
        for file in files.flatten() {
            let path = file.path();
            if !path.extension().is_some_and(|e| {
                ["ttf", "ttc", "otf"]
                    .iter()
                    .any(|x| e.eq_ignore_ascii_case(x))
            }) {
                continue;
            }
            let Ok(mapping) = FontMapping::open(&path) else {
                continue;
            };
            let bytes = mapping.bytes();
            for index in 0..ttf_parser::fonts_in_collection(bytes).unwrap_or(1).min(64) {
                let Ok(face) = ttf_parser::Face::parse(bytes, index) else {
                    continue;
                };
                let names = face.names();
                let family = names
                    .into_iter()
                    .filter(|n| n.name_id == ttf_parser::name_id::FAMILY)
                    .find_map(|n| n.to_string());
                let Some(family) = family else { continue };
                // Some Windows faces advertise REGULAR together with BOLD.
                // A family label alone must not let directory order pick 700.
                let rank = (
                    face.is_italic(),
                    face.weight().to_number().abs_diff(400),
                    !face.is_regular(),
                );
                let choice = FontChoice {
                    family: family.clone(),
                    path: path.clone(),
                    index,
                    mono: face.is_monospaced(),
                };
                if ranks.get(&family).is_none_or(|previous| rank < *previous) {
                    ranks.insert(family.clone(), rank);
                    choices.insert(family, choice);
                }
            }
        }
    }
    choices.into_values().collect()
}

/// At most two selected mappings per process. Changes explicitly require restart;
/// this cannot leak a new static mapping on each settings edit. FontData's static
/// borrow is backed by these owned, immutable process-lifetime mappings.
type SelectedFontData = Result<Vec<(FontChoice, &'static [u8])>, String>;
pub fn selected_fonts(ui: &str, mono: &str) -> &'static SelectedFontData {
    static SELECTED: OnceLock<Result<Vec<(FontChoice, FontMapping)>, String>> = OnceLock::new();
    static DATA: OnceLock<SelectedFontData> = OnceLock::new();
    DATA.get_or_init(|| {
        let mappings = SELECTED.get_or_init(|| {
            let installed = installed_fonts();
            [ui, mono]
                .iter()
                .enumerate()
                .map(|(index, name)| {
                    let fallback = if index == 0 { "Segoe UI" } else { "Consolas" };
                    let choice = installed
                        .iter()
                        .filter(|f| index == 0 || f.mono)
                        .find(|f| f.family.eq_ignore_ascii_case(name))
                        .or_else(|| {
                            installed
                                .iter()
                                .filter(|f| index == 0 || f.mono)
                                .find(|f| f.family.eq_ignore_ascii_case(fallback))
                        })
                        .ok_or_else(|| format!("Installed font unavailable: {name}"))?
                        .clone();
                    let mapping = FontMapping::open(&choice.path)?;
                    Ok((choice, mapping))
                })
                .collect()
        });
        match mappings {
            Ok(fonts) => Ok(fonts
                .iter()
                .map(|(choice, mapping)| (choice.clone(), mapping.bytes()))
                .collect()),
            Err(error) => Err(error.clone()),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn temporary_file() -> PathBuf {
        static SEQUENCE: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir()
            .join("opencode")
            .join("gpuroute-font-tests");
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(format!(
            "{}-{}.bin",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ))
    }

    #[test]
    fn readonly_view_preserves_bytes_and_releases_handles() {
        let path = temporary_file();
        let bytes = b"immutable mapped system-font test";
        std::fs::write(&path, bytes).unwrap();
        let mapping = FontMapping::open(&path).unwrap();
        assert_eq!(mapping.bytes(), bytes);
        // Sharing is deliberately read-only so concurrent truncation cannot invalidate the slice.
        assert!(OpenOptions::new().write(true).open(&path).is_err());
        drop(mapping);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn empty_and_missing_files_fail_without_retaining_handles() {
        let path = temporary_file();
        assert!(FontMapping::open(&path).is_err());
        std::fs::write(&path, []).unwrap();
        assert!(FontMapping::open(&path).is_err());
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn installed_selection_uses_real_faces_and_is_process_bounded() {
        let installed = installed_fonts();
        assert!(!installed.is_empty());
        let ui = &installed[0];
        let mono = installed
            .iter()
            .find(|f| f.mono)
            .expect("Windows mono face");
        let fonts = selected_fonts(&ui.family, &mono.family).as_ref().unwrap();
        assert_eq!(fonts.len(), 2);
        assert_eq!(fonts[0].0.family, ui.family);
        assert_eq!(fonts[1].0.family, mono.family);
        for (choice, bytes) in fonts {
            let face = ttf_parser::Face::parse(bytes, choice.index).unwrap();
            assert_eq!(face.is_monospaced(), choice.mono);
        }
        let later = selected_fonts("a new runtime request", "another request")
            .as_ref()
            .unwrap();
        assert!(std::ptr::eq(fonts, later));
        assert_eq!(later.len(), 2);
    }
    #[test]
    fn restoration_default_ui_family_prefers_normal_weight() {
        let fonts = installed_fonts();
        let selected = fonts
            .iter()
            .find(|f| f.family.eq_ignore_ascii_case("Segoe UI"))
            .expect("Windows baseline Segoe UI family");
        let mapping = FontMapping::open(&selected.path).unwrap();
        let face = ttf_parser::Face::parse(mapping.bytes(), selected.index).unwrap();
        assert_eq!(
            face.weight().to_number(),
            400,
            "default UI face should not become a heavy face: {}",
            selected.path.display()
        );
        assert!(!face.is_italic());
    }
}
