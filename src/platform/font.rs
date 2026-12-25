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
}
