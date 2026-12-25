//! Explicit-path configuration with field-wise normalization, migration backups,
//! and atomic replacement. Loading never writes; preview is the default location.
#![forbid(unsafe_code)]
use serde_json::{json, Map, Value};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const CURRENT_SCHEMA_VERSION: u64 = 1;
pub const DEFAULT_UI_FONT: &str = "Segoe UI Variable Text";
pub const DEFAULT_MONO_FONT: &str = "Cascadia Mono";

#[derive(Clone, Debug, PartialEq)]
pub struct AppSettings {
    pub language: String,
    pub theme: String,
    /// Historical data only; not a new UI control.
    pub nav_position: String,
    pub ui_scale: u16,
    pub font_size: u8,
    pub ui_font: String,
    pub mono_font: String,
    /// Historical data only; not a new UI control.
    pub window_animation: String,
    pub ui_animation: String,
    /// Historical data only; not a new UI control.
    pub sparkline_fps: u8,
    pub hardware_accel: bool,
    pub render_gpu: String,
    pub unknown_fields: Map<String, Value>,
}
impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: "system".into(),
            theme: "system".into(),
            nav_position: "side".into(),
            ui_scale: 100,
            font_size: 13,
            ui_font: DEFAULT_UI_FONT.into(),
            mono_font: DEFAULT_MONO_FONT.into(),
            window_animation: "system".into(),
            ui_animation: "system".into(),
            sparkline_fps: 0,
            hardware_accel: true,
            render_gpu: "auto".into(),
            unknown_fields: Map::new(),
        }
    }
}

impl AppSettings {
    /// Normalize independently so a bad field never discards valid neighbors.
    /// Booleans are not numbers. Like Python int(), finite numeric values truncate,
    /// but numeric strings must contain a signed decimal integer, not a fraction.
    pub fn from_json(value: Value) -> (Self, Vec<String>) {
        let Value::Object(mut fields) = value else {
            return (
                Self::default(),
                vec![
                    "configuration must be a JSON object; defaults loaded; original retained"
                        .into(),
                ],
            );
        };
        let mut warnings = Vec::new();
        fn take(
            fields: &mut Map<String, Value>,
            warnings: &mut Vec<String>,
            name: &str,
            default: Value,
            normalize: impl FnOnce(&Value) -> Option<Value>,
        ) -> Value {
            match fields.remove(name) {
                None => default,
                Some(input) => {
                    let output = normalize(&input).unwrap_or(default);
                    if input != output {
                        warnings.push(format!("normalized invalid or noncanonical field: {name}"));
                    }
                    output
                }
            }
        }
        fn choice(v: &Value, options: &[&str]) -> Option<Value> {
            v.as_str().filter(|s| options.contains(s)).map(|s| json!(s))
        }
        fn text(v: &Value) -> Option<Value> {
            v.as_str()
                .filter(|s| !s.trim().is_empty())
                .map(|s| json!(s))
        }
        fn number(v: &Value, low: u16, high: u16) -> Option<Value> {
            let n = match v {
                Value::Number(n) => n.as_f64()?,
                Value::String(s) => {
                    let s = s.trim();
                    let digits = s.strip_prefix(['+', '-']).unwrap_or(s);
                    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                        return None;
                    }
                    s.parse::<f64>().ok()?
                }
                _ => return None,
            };
            n.is_finite()
                .then(|| json!(n.trunc().clamp(low.into(), high.into()) as u16))
        }
        let language = take(
            &mut fields,
            &mut warnings,
            "language",
            json!("system"),
            |v| choice(v, &["system", "zh_CN", "en_US"]),
        );
        let theme = take(&mut fields, &mut warnings, "theme", json!("system"), |v| {
            choice(v, &["system", "light", "dark"])
        });
        let nav_position = take(
            &mut fields,
            &mut warnings,
            "nav_position",
            json!("side"),
            |v| choice(v, &["side", "top"]),
        );
        let ui_scale = take(&mut fields, &mut warnings, "ui_scale", json!(100), |v| {
            number(v, 80, 150)
        });
        let font_size = take(&mut fields, &mut warnings, "font_size", json!(13), |v| {
            number(v, 11, 20)
        });
        let ui_font = take(
            &mut fields,
            &mut warnings,
            "ui_font",
            json!(DEFAULT_UI_FONT),
            text,
        );
        let mono_font = take(
            &mut fields,
            &mut warnings,
            "mono_font",
            json!(DEFAULT_MONO_FONT),
            text,
        );
        let window_animation = take(
            &mut fields,
            &mut warnings,
            "window_animation",
            json!("system"),
            |v| choice(v, &["system", "on", "off"]),
        );
        let ui_animation = take(
            &mut fields,
            &mut warnings,
            "ui_animation",
            json!("system"),
            |v| choice(v, &["system", "on", "off"]),
        );
        let sparkline_fps = take(&mut fields, &mut warnings, "sparkline_fps", json!(0), |v| {
            let n = v.as_f64()?;
            [0.0, 15.0, 30.0, 60.0].contains(&n).then(|| json!(n as u8))
        });
        let hardware_accel = take(
            &mut fields,
            &mut warnings,
            "hardware_accel",
            json!(true),
            |v| v.as_bool().map(|b| json!(b)),
        );
        let render_gpu = take(
            &mut fields,
            &mut warnings,
            "render_gpu",
            json!("auto"),
            text,
        );
        fields.remove("schema_version");
        // All the conversions below follow normalization to the exact JSON type.
        (
            Self {
                language: language.as_str().unwrap().into(),
                theme: theme.as_str().unwrap().into(),
                nav_position: nav_position.as_str().unwrap().into(),
                ui_scale: ui_scale.as_u64().unwrap() as u16,
                font_size: font_size.as_u64().unwrap() as u8,
                ui_font: ui_font.as_str().unwrap().into(),
                mono_font: mono_font.as_str().unwrap().into(),
                window_animation: window_animation.as_str().unwrap().into(),
                ui_animation: ui_animation.as_str().unwrap().into(),
                sparkline_fps: sparkline_fps.as_u64().unwrap() as u8,
                hardware_accel: hardware_accel.as_bool().unwrap(),
                render_gpu: render_gpu.as_str().unwrap().into(),
                unknown_fields: fields,
            },
            warnings,
        )
    }

    pub fn to_json(&self) -> Value {
        let mut fields = self.unknown_fields.clone();
        let known = json!({
            "schema_version": CURRENT_SCHEMA_VERSION,
            "language": self.language, "theme": self.theme, "nav_position": self.nav_position,
            "ui_scale": self.ui_scale, "font_size": self.font_size, "ui_font": self.ui_font, "mono_font": self.mono_font,
            "window_animation": self.window_animation, "ui_animation": self.ui_animation, "sparkline_fps": self.sparkline_fps,
            "hardware_accel": self.hardware_accel, "render_gpu": self.render_gpu,
        });
        fields.extend(known.as_object().unwrap().clone());
        Value::Object(fields)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConfigMode {
    #[default]
    Preview,
    Live,
}

/// Pure location selection for testing without changing the process environment.
pub fn config_path(appdata: &Path, override_dir: Option<&Path>, mode: ConfigMode) -> PathBuf {
    if let Some(directory) = override_dir.filter(|p| !p.as_os_str().is_empty()) {
        return directory.join("settings.json");
    }
    let directory = match mode {
        ConfigMode::Preview => appdata.join("GpuRoute-preview").join("1.1.0"),
        ConfigMode::Live => appdata.join("GpuRoute"),
    };
    directory.join("settings.json")
}

/// Environment lookup is explicit and performs no file access.
pub fn resolve_config_path(mode: ConfigMode) -> io::Result<PathBuf> {
    let override_dir = std::env::var_os("GPUROUTE_CONFIG_DIR")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    if let Some(directory) = override_dir {
        return Ok(directory.join("settings.json"));
    }
    let appdata = std::env::var_os("APPDATA")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .map(|s| PathBuf::from(s).join("AppData").join("Roaming"))
        })
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "APPDATA and USERPROFILE are unavailable; supply an explicit configuration path",
            )
        })?;
    Ok(config_path(&appdata, None, mode))
}

/// On error implementations MUST leave the destination unchanged. Source and
/// destination are in the same directory. This is not a cross-process transaction.
pub trait AtomicReplace: Send + Sync {
    fn replace(&self, source: &Path, destination: &Path) -> io::Result<()>;

    /// Default backup persistence is complete write + flush + sync. Overridable
    /// for failure injection; callers own and clean up an incomplete backup.
    fn persist_backup(&self, file: &mut File, bytes: &[u8]) -> io::Result<()> {
        write_synced(file, bytes)
    }
}
pub struct NativeAtomicReplace;
impl AtomicReplace for NativeAtomicReplace {
    fn replace(&self, source: &Path, destination: &Path) -> io::Result<()> {
        crate::atomic_file::replace(source, destination)
    }
}

pub struct ConfigService {
    path: PathBuf,
    settings: AppSettings,
    diagnostics: Vec<String>,
    original: Option<Vec<u8>>,
    source_version: u64,
    needs_backup: bool,
    backup_path: Option<PathBuf>,
    replacer: Box<dyn AtomicReplace>,
}
impl ConfigService {
    pub fn load(path: impl Into<PathBuf>) -> io::Result<Self> {
        Self::load_with_replacer(path, Box::new(NativeAtomicReplace))
    }
    pub fn load_with_replacer(
        path: impl Into<PathBuf>,
        replacer: Box<dyn AtomicReplace>,
    ) -> io::Result<Self> {
        let path = path.into();
        let original = read_optional(&path)?;
        let mut source_version = 0;
        let mut needs_backup = false;
        let (settings, mut diagnostics) = match &original {
            None => (AppSettings::default(), Vec::new()),
            Some(bytes) => match serde_json::from_slice::<Value>(bytes) {
                Ok(value) => {
                    source_version = value
                        .get("schema_version")
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                    needs_backup = source_version < CURRENT_SCHEMA_VERSION || !value.is_object();
                    AppSettings::from_json(value)
                }
                Err(error) => {
                    needs_backup = true;
                    (AppSettings::default(), vec![format!("corrupt configuration: {error}; defaults loaded; original retained for backup before save")])
                }
            },
        };
        needs_backup |= original.is_some() && !diagnostics.is_empty();
        if needs_backup {
            diagnostics.push("migration/recovery backup required before first save; load has not modified the original".into());
        }
        if source_version > CURRENT_SCHEMA_VERSION {
            diagnostics
                .push("configuration was created by a newer version; saving is disabled".into());
        }
        Ok(Self {
            path,
            settings,
            diagnostics,
            original,
            source_version,
            needs_backup,
            backup_path: None,
            replacer,
        })
    }
    pub fn settings(&self) -> &AppSettings {
        &self.settings
    }
    pub fn diagnostics(&self) -> &[String] {
        &self.diagnostics
    }
    pub fn backup_path(&self) -> Option<&Path> {
        self.backup_path.as_deref()
    }
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Candidate/runtime model is committed only after the durable temporary file
    /// was replaced successfully. Callers apply runtime settings after this returns.
    /// Detects ordinary stale writers; a race after the comparison is still possible.
    pub fn save(&mut self, candidate: &AppSettings) -> io::Result<()> {
        if self.source_version > CURRENT_SCHEMA_VERSION {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "refusing to downgrade future configuration schema",
            ));
        }
        // Settings editors need not know about future fields. Do not silently
        // drop them when a caller constructs a candidate instead of cloning it.
        let mut candidate = candidate.clone();
        let mut unknown = self.settings.unknown_fields.clone();
        unknown.extend(candidate.unknown_fields);
        candidate.unknown_fields = unknown;
        let (normalized, warnings) = AppSettings::from_json(candidate.to_json());
        let bytes = serde_json::to_vec_pretty(&normalized.to_json())?;
        if read_optional(&self.path)? != self.original {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "configuration changed externally; reload before saving",
            ));
        }
        let parent = self
            .path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent)?;
        if self.needs_backup && self.backup_path.is_none() {
            if let Some(original) = &self.original {
                let (backup, mut stream) = unique_file(parent, "settings.pre-v1", "bak")?;
                let mut owned = OwnedTemporary(Some(backup.clone()));
                let result = self.replacer.persist_backup(&mut stream, original);
                drop(stream);
                result?;
                owned.0 = None; // A complete, synced recovery copy now belongs to the user.
                self.backup_path = Some(backup);
            }
        }
        let (temporary, mut stream) = unique_file(parent, "settings", "tmp")?;
        let _owned = OwnedTemporary(Some(temporary.clone()));
        let result = write_synced(&mut stream, &bytes);
        drop(stream);
        result?;
        self.replacer.replace(&temporary, &self.path)?;
        self.settings = normalized;
        self.original = Some(bytes);
        self.source_version = CURRENT_SCHEMA_VERSION;
        self.needs_backup = false;
        self.diagnostics.extend(warnings);
        Ok(())
    }
}

fn read_optional(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
fn write_synced(file: &mut File, bytes: &[u8]) -> io::Result<()> {
    file.write_all(bytes)?;
    file.flush()?;
    file.sync_all()
}
static NEXT_FILE: AtomicU64 = AtomicU64::new(0);
fn unique_file(parent: &Path, stem: &str, extension: &str) -> io::Result<(PathBuf, File)> {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    for _ in 0..64 {
        let serial = NEXT_FILE.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!(
            "{stem}.{}.{timestamp}.{serial}.{extension}",
            std::process::id()
        ));
        match OpenOptions::new().create_new(true).write(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not allocate unique temporary file",
    ))
}
struct OwnedTemporary(Option<PathBuf>);
impl Drop for OwnedTemporary {
    fn drop(&mut self) {
        if let Some(path) = &self.0 {
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // All file operations are confined to newly-created test directories. No
    // environment mutation or production registry/config path lookup occurs.
    struct TestDirectory(PathBuf);
    impl TestDirectory {
        fn new() -> Self {
            let parent = std::env::temp_dir().join("opencode");
            fs::create_dir_all(&parent).unwrap();
            let (path, stream) = unique_file(&parent, "gpuroute-core-test", "dir").unwrap();
            drop(stream);
            fs::remove_file(&path).unwrap();
            fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn path(&self) -> PathBuf {
            self.0.join("settings.json")
        }
        fn files(&self, extension: &str) -> usize {
            fs::read_dir(&self.0)
                .unwrap()
                .filter_map(Result::ok)
                .filter(|e| e.path().extension().is_some_and(|e| e == extension))
                .count()
        }
    }
    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    struct DenyReplace;
    impl AtomicReplace for DenyReplace {
        fn replace(&self, _: &Path, _: &Path) -> io::Result<()> {
            Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "injected replacement failure",
            ))
        }
    }
    struct DenyBackup;
    impl AtomicReplace for DenyBackup {
        fn replace(&self, _: &Path, _: &Path) -> io::Result<()> {
            panic!("replacement must not be attempted after backup failure")
        }
        fn persist_backup(&self, file: &mut File, _: &[u8]) -> io::Result<()> {
            file.write_all(b"partial backup")?;
            Err(io::Error::other("injected backup sync failure"))
        }
    }

    #[test]
    fn fieldwise_normalization_preserves_valid_and_unknown_fields() {
        let (settings, warnings) = AppSettings::from_json(
            json!({"theme":"light", "language":"en_US", "ui_scale":"oops", "ui_font":[1], "mono_font":"中文字体", "hardware_accel":"false", "render_gpu":42, "future":{"nested":true}, "ui_animation":"off", "window_animation":"on", "nav_position":"top", "sparkline_fps":30}),
        );
        assert_eq!(settings.theme, "light");
        assert_eq!(settings.language, "en_US");
        assert_eq!(settings.ui_scale, 100);
        assert_eq!(settings.ui_font, DEFAULT_UI_FONT);
        assert!(settings.hardware_accel);
        assert_eq!(settings.render_gpu, "auto");
        assert_eq!(settings.mono_font, "中文字体");
        assert_eq!(settings.unknown_fields["future"], json!({"nested":true}));
        assert_eq!(settings.nav_position, "top");
        assert_eq!(settings.sparkline_fps, 30);
        assert_eq!(settings.ui_animation, "off");
        assert_eq!(settings.window_animation, "on");
        assert_eq!(warnings.len(), 4);
    }

    #[test]
    fn ranges_defaults_booleans_and_nonfinite_numbers() {
        for (input, scale, font) in [
            (json!(true), 100, 13),
            (json!("NaN"), 100, 13),
            (json!("inf"), 100, 13),
            (json!(null), 100, 13),
            (json!(-12), 80, 11),
            (json!(99999), 150, 20),
            (json!(120.9), 120, 20),
            (json!("120.9"), 100, 13),
            (json!("+120"), 120, 20),
            (json!("1e2"), 100, 13),
        ] {
            let (s, _) = AppSettings::from_json(json!({"ui_scale":input, "font_size":input}));
            assert_eq!(s.ui_scale, scale);
            assert_eq!(s.font_size, font);
        }
        let (s, warnings) = AppSettings::from_json(
            json!({"language":"bad", "theme":{}, "nav_position":null, "window_animation":true, "ui_animation":[], "sparkline_fps":true, "ui_font":"  ", "mono_font":null, "render_gpu":""}),
        );
        assert_eq!(s, AppSettings::default());
        assert_eq!(warnings.len(), 9);
        for value in [Value::Null, json!([]), json!("oops"), json!(true)] {
            let (s, warnings) = AppSettings::from_json(value);
            assert_eq!(s, AppSettings::default());
            assert!(!warnings.is_empty());
        }
        let (s, _) = AppSettings::from_json(
            json!({"hardware_accel":false,"render_gpu":"unavailable adapter"}),
        );
        assert!(!s.hardware_accel);
        assert_eq!(s.render_gpu, "unavailable adapter");
        for value in [json!("30"), json!(15.9), json!(true), json!(5)] {
            let (s, _) = AppSettings::from_json(json!({"sparkline_fps":value}));
            assert_eq!(s.sparkline_fps, 0);
        }
    }

    #[test]
    fn pure_preview_live_and_override_paths() {
        let root = Path::new("isolated-appdata");
        assert_eq!(
            config_path(root, None, ConfigMode::default()),
            root.join("GpuRoute-preview/1.1.0/settings.json")
        );
        assert_eq!(
            config_path(root, None, ConfigMode::Live),
            root.join("GpuRoute/settings.json")
        );
        assert_eq!(
            config_path(root, Some(Path::new("override")), ConfigMode::Preview),
            Path::new("override/settings.json")
        );
    }

    #[test]
    fn native_atomic_roundtrip_and_one_time_versioned_migration() {
        let dir = TestDirectory::new();
        let path = dir.path();
        let original = br#"{"theme":"light","future":{"value":12}}"#;
        fs::write(&path, original).unwrap();
        let mut service = ConfigService::load(&path).unwrap();
        assert_eq!(fs::read(&path).unwrap(), original);
        assert_eq!(dir.files("bak"), 0);
        let mut candidate = service.settings().clone();
        candidate.font_size = 15;
        candidate.ui_font = "中文字体".into();
        service.save(&candidate).unwrap();
        let backup = service.backup_path().unwrap().to_path_buf();
        assert_eq!(fs::read(backup).unwrap(), original);
        assert_eq!(dir.files("tmp"), 0);
        let mut reloaded = ConfigService::load(&path).unwrap();
        assert_eq!(reloaded.settings(), &candidate);
        assert_eq!(
            reloaded.settings().unknown_fields["future"]["value"],
            json!(12)
        );
        candidate.theme = "dark".into();
        reloaded.save(&candidate).unwrap();
        assert_eq!(dir.files("bak"), 1);
        assert_eq!(ConfigService::load(&path).unwrap().settings().theme, "dark");
    }

    #[test]
    fn replacement_failure_rolls_back_model_file_and_cleans_owned_temp() {
        let dir = TestDirectory::new();
        let path = dir.path();
        let original = br#"{"theme":"light","future":true}"#;
        fs::write(&path, original).unwrap();
        let mut service = ConfigService::load_with_replacer(&path, Box::new(DenyReplace)).unwrap();
        let before = service.settings().clone();
        let mut candidate = before.clone();
        candidate.theme = "dark".into();
        assert!(service.save(&candidate).is_err());
        assert_eq!(service.settings(), &before);
        assert_eq!(fs::read(&path).unwrap(), original);
        assert_eq!(dir.files("tmp"), 0);
        assert_eq!(fs::read(service.backup_path().unwrap()).unwrap(), original);
    }

    #[test]
    fn corrupt_and_invalid_structure_retained_then_backed_up_before_recovery() {
        for original in [b"{bad".as_slice(), b"[]", &[0xff, 0x00]] {
            let dir = TestDirectory::new();
            let path = dir.path();
            fs::write(&path, original).unwrap();
            let mut service = ConfigService::load(&path).unwrap();
            assert_eq!(service.settings(), &AppSettings::default());
            assert!(!service.diagnostics().is_empty());
            assert_eq!(fs::read(&path).unwrap(), original);
            service.save(&AppSettings::default()).unwrap();
            assert_eq!(fs::read(service.backup_path().unwrap()).unwrap(), original);
            assert_eq!(
                ConfigService::load(&path).unwrap().settings(),
                &AppSettings::default()
            );
        }
    }

    #[test]
    fn missing_file_save_normalizes_then_commits() {
        let dir = TestDirectory::new();
        let path = dir.path();
        let mut service = ConfigService::load(&path).unwrap();
        assert!(!path.exists());
        let candidate = AppSettings {
            ui_scale: 200,
            font_size: 1,
            ..Default::default()
        };
        service.save(&candidate).unwrap();
        assert_eq!(service.settings().ui_scale, 150);
        assert_eq!(service.settings().font_size, 11);
        assert_eq!(dir.files("bak"), 0);
    }

    #[test]
    fn backup_failure_preserves_only_original_and_removes_partial_backup() {
        let dir = TestDirectory::new();
        let path = dir.path();
        let original = br#"{"theme":"light","future":"retained"}"#;
        fs::write(&path, original).unwrap();
        let mut service = ConfigService::load_with_replacer(&path, Box::new(DenyBackup)).unwrap();
        let before = service.settings().clone();
        assert!(service.save(&AppSettings::default()).is_err());
        assert_eq!(service.settings(), &before);
        assert_eq!(fs::read(&path).unwrap(), original);
        assert!(service.backup_path().is_none());
        assert_eq!(dir.files("bak"), 0);
        assert_eq!(dir.files("tmp"), 0);
    }

    #[test]
    fn read_failure_and_stale_writer_preserve_original() {
        let dir = TestDirectory::new();
        let path = dir.path();
        fs::write(&path, b"{}").unwrap();
        let mut service = ConfigService::load(&path).unwrap();
        // A directory cannot be replaced by a file; keep its only original elsewhere.
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(service.save(&AppSettings::default()).is_err());
        assert_eq!(service.settings(), &AppSettings::default());
        assert_eq!(dir.files("tmp"), 0);
        fs::remove_dir(&path).unwrap();
        fs::write(&path, b"{}").unwrap();
        let mut service = ConfigService::load(&path).unwrap();
        fs::write(&path, br#"{"future":"external"}"#).unwrap();
        assert!(service.save(&AppSettings::default()).is_err());
        assert_eq!(fs::read(&path).unwrap(), br#"{"future":"external"}"#);
        assert_eq!(dir.files("bak"), 0);
    }

    #[test]
    fn editor_candidates_do_not_drop_unknown_fields() {
        let dir = TestDirectory::new();
        let path = dir.path();
        fs::write(&path, r#"{"future":{"中文":true}}"#.as_bytes()).unwrap();
        let mut service = ConfigService::load(&path).unwrap();
        service
            .save(&AppSettings {
                theme: "dark".into(),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(
            service.settings().unknown_fields["future"]["中文"],
            json!(true)
        );
        assert_eq!(
            ConfigService::load(path).unwrap().settings(),
            service.settings()
        );
    }

    #[cfg(windows)]
    #[test]
    fn real_windows_replace_denial_preserves_file_and_model() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = TestDirectory::new();
        let path = dir.path();
        let original = br#"{"theme":"light"}"#;
        fs::write(&path, original).unwrap();
        let mut service = ConfigService::load(&path).unwrap();
        // FILE_SHARE_READ | FILE_SHARE_WRITE, deliberately no FILE_SHARE_DELETE:
        // snapshot reads succeed but native replacement must fail.
        let locked = OpenOptions::new()
            .read(true)
            .share_mode(3)
            .open(&path)
            .unwrap();
        let candidate = AppSettings {
            theme: "dark".into(),
            ..Default::default()
        };
        assert!(service.save(&candidate).is_err());
        assert_eq!(service.settings().theme, "light");
        assert_eq!(fs::read(&path).unwrap(), original);
        assert_eq!(dir.files("tmp"), 0);
        drop(locked);
        service.save(&candidate).unwrap();
        assert_eq!(service.settings().theme, "dark");
        assert_eq!(dir.files("bak"), 1);
    }

    #[test]
    fn future_schema_is_not_downgraded() {
        let dir = TestDirectory::new();
        let path = dir.path();
        let original = br#"{"schema_version":999,"theme":"light","future":123}"#;
        fs::write(&path, original).unwrap();
        let mut service = ConfigService::load(&path).unwrap();
        assert!(!service.diagnostics().is_empty());
        assert!(service.save(&AppSettings::default()).is_err());
        assert_eq!(fs::read(&path).unwrap(), original);
    }
}
