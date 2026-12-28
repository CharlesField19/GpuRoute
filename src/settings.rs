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

/// Parse JSON bytes without interpreting literal object keys as serde's private
/// number/raw-value markers. Use this boundary for configuration input, not
/// `serde_json::from_slice::<Value>`, which can change such objects' shape.
///
/// json-syntax parses JSON into a literal syntax tree without serde's tagged-map
/// convention. Containers/strings are converted directly; only numeric literals
/// pass through serde_json's number parser, retaining exact precision. Conversion
/// is bounded to 128 containers; duplicate keys are last-wins, as before.
/// Formatting/key order is not retained by the editable model.
pub fn parse_json_preserving_objects(bytes: &[u8]) -> io::Result<Value> {
    use json_syntax::{JsonParse, JsonValue};

    // Resource guard only, not a JSON grammar/parser: count container delimiters
    // outside quoted strings before constructing a recursive syntax tree. Syntax,
    // matching brackets, escapes, UTF-8 and numeric validation remain the library's
    // job. Bounding before parsing also bounds tree cleanup on invalid deep input.
    let (mut depth, mut quoted, mut escaped) = (0usize, false, false);
    for &byte in bytes {
        if quoted {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                quoted = false;
            }
        } else {
            match byte {
                b'"' => quoted = true,
                b'{' | b'[' => {
                    depth += 1;
                    if depth > 128 {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "configuration nesting exceeds 128 containers",
                        ));
                    }
                }
                b'}' | b']' => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
    }

    fn convert(value: &JsonValue) -> io::Result<Value> {
        match value {
            JsonValue::Object(children) => {
                let mut fields = Map::new();
                for (key, child) in children.iter() {
                    fields.insert(key.to_string(), convert(child)?);
                }
                Ok(Value::Object(fields))
            }
            JsonValue::Array(children) => {
                let mut values = Vec::with_capacity(children.len());
                for child in children {
                    values.push(convert(child)?);
                }
                Ok(Value::Array(values))
            }
            JsonValue::Number(number) => Ok(serde_json::from_str(number.as_str())?),
            JsonValue::String(string) => Ok(Value::String(string.to_string())),
            JsonValue::Boolean(boolean) => Ok(Value::Bool(*boolean)),
            JsonValue::Null => Ok(Value::Null),
        }
    }

    let (value, _) = JsonValue::parse_slice(bytes)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?;
    convert(&value)
}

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
    pub only_apps: bool,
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
            only_apps: false,
            unknown_fields: Map::new(),
        }
    }
}

impl AppSettings {
    /// Normalize independently so a bad field never discards valid neighbors.
    /// Booleans are not numbers. Like Python int(), finite numeric values truncate,
    /// but numeric strings must contain a signed decimal integer, not a fraction.
    /// Accepts an already constructed Value without deserializing it again. For
    /// JSON bytes use parse_json_preserving_objects first: corruption introduced
    /// by another Value deserializer cannot be inferred or repaired here.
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
            let raw = match v {
                Value::Number(n) => n.to_string(),
                Value::String(s) => {
                    let s = s.trim();
                    let digits = s.strip_prefix(['+', '-']).unwrap_or(s);
                    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                        return None;
                    }
                    s.to_owned()
                }
                _ => return None,
            };
            Some(json!(clamped_decimal_integer(&raw, low, high)))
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
        let only_apps = take(&mut fields, &mut warnings, "only_apps", json!(false), |v| {
            v.as_bool().map(|b| json!(b))
        });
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
                only_apps: only_apps.as_bool().unwrap(),
                unknown_fields: fields,
            },
            warnings,
        )
    }

    /// Builds an editable JSON tree, retaining unknown objects and precise numbers.
    /// Serialize it directly, or reparse its bytes with parse_json_preserving_objects;
    /// a generic Value deserializer may interpret private-marker object keys.
    pub fn to_json(&self) -> Value {
        let mut fields = self.unknown_fields.clone();
        let known = json!({
            "schema_version": CURRENT_SCHEMA_VERSION,
            "language": self.language, "theme": self.theme, "nav_position": self.nav_position,
            "ui_scale": self.ui_scale, "font_size": self.font_size, "ui_font": self.ui_font, "mono_font": self.mono_font,
            "window_animation": self.window_animation, "ui_animation": self.ui_animation, "sparkline_fps": self.sparkline_fps,
            "hardware_accel": self.hardware_accel, "render_gpu": self.render_gpu,
            "only_apps": self.only_apps,
        });
        fields.extend(known.as_object().unwrap().clone());
        Value::Object(fields)
    }
}

/// Truncate a validated JSON decimal (or validated signed integer string) without
/// f64 rounding/overflow. Only the bounded integer prefix is needed for settings;
/// unknown JSON numbers never pass through this conversion and retain precision.
fn clamped_decimal_integer(raw: &str, low: u16, high: u16) -> u16 {
    if raw.starts_with('-') {
        return low;
    }
    let raw = raw.strip_prefix('+').unwrap_or(raw);
    let (mantissa, exponent) = raw.split_once(['e', 'E']).unwrap_or((raw, "0"));
    let exponent = exponent.parse::<i64>().unwrap_or_else(|_| {
        if exponent.starts_with('-') {
            i64::MIN
        } else {
            i64::MAX
        }
    });
    let before_decimal = mantissa.find('.').unwrap_or(mantissa.len());
    // Ignore leading zeroes before deciding the magnitude (e.g. 0.00012e5).
    let digits: Vec<_> = mantissa.bytes().filter(|b| *b != b'.').collect();
    let first_nonzero = digits
        .iter()
        .position(|b| *b != b'0')
        .unwrap_or(digits.len());
    if first_nonzero == digits.len() {
        return low;
    }
    let integer_digits = (before_decimal as i64)
        .saturating_add(exponent)
        .saturating_sub(first_nonzero as i64);
    if integer_digits <= 0 {
        return low;
    }
    // A u16 bound is at most five decimal digits. A longer nonzero integer
    // necessarily exceeds it; no allocation/loop scales with exponent magnitude.
    if integer_digits > 5 {
        return high;
    }
    let mut integer = 0u32;
    for index in 0..integer_digits as usize {
        let digit = digits.get(first_nonzero + index).copied().unwrap_or(b'0');
        integer = integer * 10 + u32::from(digit - b'0');
    }
    integer.clamp(low.into(), high.into()) as u16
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
        ConfigMode::Preview => appdata
            .join("GpuRoute-preview")
            .join(env!("CARGO_PKG_VERSION")),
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
            Some(bytes) => match parse_json_preserving_objects(bytes) {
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

    #[test]
    fn apps_only_setting_roundtrips_without_losing_unknown_fields() {
        let (settings, warnings) =
            AppSettings::from_json(json!({"only_apps":true,"future":{"keep":[1,"x"]}}));
        assert!(warnings.is_empty());
        assert!(settings.only_apps);
        let (loaded, warnings) = AppSettings::from_json(settings.to_json());
        assert!(warnings.is_empty());
        assert_eq!(loaded, settings);
        assert_eq!(loaded.unknown_fields["future"], json!({"keep":[1,"x"]}));
        let (invalid, warnings) = AppSettings::from_json(json!({"only_apps":"true"}));
        assert!(!invalid.only_apps);
        assert!(!warnings.is_empty());
        assert!(!AppSettings::from_json(json!({})).0.only_apps);
    }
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
            root.join("GpuRoute-preview")
                .join(env!("CARGO_PKG_VERSION"))
                .join("settings.json")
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

    #[test]
    fn unrelated_edits_preserve_exact_unknown_numbers_current_and_legacy() {
        // Literal strings are intentional: float literals in json! would already
        // have lost precision before entering the configuration service.
        const TOKENS: [&str; 5] = [
            "18446744073709551617",
            "-18446744073709551617000000000000000001",
            "0.123456789012345678901234567890123456789",
            "12345678901234567890.000000000000000000000000000001",
            "6.12345678901234567890123456789e+100",
        ];
        for schema in ["\"schema_version\":1,", ""] {
            let dir = TestDirectory::new();
            let path = dir.path();
            let original = format!(
                "{{{schema}\"theme\":\"light\",\"future\":{},\"nested\":{{\"array\":[{},{{\"fraction\":{},\"large_fraction\":{},\"exponent\":{}}}]}}}}",
                TOKENS[0], TOKENS[1], TOKENS[2], TOKENS[3], TOKENS[4],
            );
            fs::write(&path, &original).unwrap();
            let mut service = ConfigService::load(&path).unwrap();
            assert_eq!(service.settings().theme, "light");
            let mut candidate = service.settings().clone();
            candidate.theme = "dark".into();
            service.save(&candidate).unwrap();
            let saved = fs::read_to_string(&path).unwrap();
            for token in TOKENS {
                assert!(saved.contains(token), "lost exact number {token}: {saved}");
            }
            let reloaded = ConfigService::load(&path).unwrap();
            assert_eq!(reloaded.settings(), service.settings());
            assert_eq!(
                reloaded.settings().unknown_fields["future"].to_string(),
                TOKENS[0]
            );
            let nested = &reloaded.settings().unknown_fields["nested"]["array"];
            assert_eq!(nested[0].to_string(), TOKENS[1]);
            assert_eq!(nested[1]["fraction"].to_string(), TOKENS[2]);
            assert_eq!(nested[1]["large_fraction"].to_string(), TOKENS[3]);
            assert_eq!(nested[1]["exponent"].to_string(), TOKENS[4]);
            if schema.is_empty() {
                assert_eq!(
                    fs::read(service.backup_path().unwrap()).unwrap(),
                    original.as_bytes()
                );
            } else {
                assert!(service.backup_path().is_none());
                assert!(service.diagnostics().is_empty());
            }
        }
    }

    #[test]
    fn current_schema_normalization_recovery_backs_up_exact_original() {
        let dir = TestDirectory::new();
        let path = dir.path();
        let original = br#"{ "schema_version":1, "theme":"light", "ui_scale":false, "future":18446744073709551617 }"#;
        fs::write(&path, original).unwrap();
        let mut service = ConfigService::load(&path).unwrap();
        assert_eq!(service.settings().ui_scale, 100);
        assert_eq!(service.settings().theme, "light");
        assert!(!service.diagnostics().is_empty());
        assert_eq!(fs::read(&path).unwrap(), original);
        assert_eq!(dir.files("bak"), 0);
        let mut candidate = service.settings().clone();
        candidate.theme = "dark".into();
        service.save(&candidate).unwrap();
        assert_eq!(fs::read(service.backup_path().unwrap()).unwrap(), original);
        assert_eq!(
            service.settings().unknown_fields["future"].to_string(),
            "18446744073709551617"
        );
        assert_eq!(dir.files("tmp"), 0);
    }

    #[test]
    fn precise_known_numeric_values_truncate_and_clamp_without_float_overflow() {
        for (raw, scale, font) in [
            ("119.999999999999999999999999999999999999", 119, 20),
            ("11.999999999999999999999999999999999999", 80, 11),
            ("18446744073709551617", 150, 20),
            ("1e10000", 150, 20),
            ("1e-10000", 80, 11),
            ("-1e10000", 80, 11),
            ("0.00012e6", 120, 20),
            ("0e999999999999999999999999999", 80, 11),
            ("1e999999999999999999999999999", 150, 20),
            ("1e-999999999999999999999999999", 80, 11),
        ] {
            let input = format!("{{\"ui_scale\":{raw},\"font_size\":{raw}}}");
            let value = serde_json::from_slice(input.as_bytes()).unwrap();
            let (settings, _) = AppSettings::from_json(value);
            assert_eq!(settings.ui_scale, scale, "{raw}");
            assert_eq!(settings.font_size, font, "{raw}");
        }
        // Integer strings historically accept arbitrary-sized integers before
        // clamping as well. Fraction/exponent strings remain rejected elsewhere.
        let (settings, _) = AppSettings::from_json(
            json!({"ui_scale":"9".repeat(400),"font_size":format!("-{}", "9".repeat(400))}),
        );
        assert_eq!(settings.ui_scale, 150);
        assert_eq!(settings.font_size, 11);
    }

    #[cfg(windows)]
    #[test]
    fn native_replace_supports_unicode_and_long_destination_directories() {
        use std::os::windows::ffi::OsStrExt;
        let dir = TestDirectory::new();
        for long in [false, true] {
            let mut parent = dir.0.join(if long {
                "长路径配置"
            } else {
                "配置存储"
            });
            if long {
                while parent.as_os_str().encode_wide().count() < 300 {
                    parent.push("应用程序设置_长期存储目录");
                }
            }
            let path = parent.join("settings.json");
            // Deliberately pass ordinary absolute paths, not a caller-supplied
            // extended-path prefix. The adapter must handle creation and replace.
            let mut service = ConfigService::load(&path).unwrap();
            let mut candidate = AppSettings {
                ui_font: "中文字体".into(),
                ..Default::default()
            };
            service.save(&candidate).unwrap();
            assert_eq!(ConfigService::load(&path).unwrap().settings(), &candidate);
            candidate.theme = "dark".into();
            service.save(&candidate).unwrap();
            assert_eq!(ConfigService::load(&path).unwrap().settings(), &candidate);
            assert!(fs::read_dir(parent).unwrap().all(|e| e
                .unwrap()
                .path()
                .extension()
                .is_none_or(|e| e != "tmp")));
        }
    }

    #[test]
    fn unrelated_edits_preserve_marker_objects_current_and_legacy() {
        // Expected objects are built as objects, never deserialized into Value:
        // Value's arbitrary_precision visitor is the collision being tested.
        let cases = [
            (
                r#"{"$serde_json::private::Number":"123"}"#,
                json!({"$serde_json::private::Number":"123"}),
            ),
            (
                r#"{"$serde_json::private::Number":"not a number"}"#,
                json!({"$serde_json::private::Number":"not a number"}),
            ),
            (
                r#"{"$serde_json::private::Number":""}"#,
                json!({"$serde_json::private::Number":""}),
            ),
            (
                r#"{"$serde_json::private::Number":"123","other":true}"#,
                json!({"$serde_json::private::Number":"123","other":true}),
            ),
            (
                r#"{"other":true,"$serde_json::private::Number":"123"}"#,
                json!({"$serde_json::private::Number":"123","other":true}),
            ),
            (
                r#"{"$serde_json::private::Number":123}"#,
                json!({"$serde_json::private::Number":123}),
            ),
            (
                r#"{"$serde_json::private::Number":null}"#,
                json!({"$serde_json::private::Number":null}),
            ),
            (
                r#"{"$serde_json::private::Number":{"inner":"literal"}}"#,
                json!({"$serde_json::private::Number":{"inner":"literal"}}),
            ),
            (
                r#"{"$serde_json::private::RawValue":"{\"nested\":true}"}"#,
                json!({"$serde_json::private::RawValue":"{\"nested\":true}"}),
            ),
            (
                r#"{"$serde_json::private::RawValue":"not json","other":false}"#,
                json!({"$serde_json::private::RawValue":"not json","other":false}),
            ),
        ];
        for schema in ["\"schema_version\":1,", ""] {
            for (raw, expected) in &cases {
                let dir = TestDirectory::new();
                let path = dir.path();
                let original = format!("{{{schema}\"theme\":\"light\",\"ui_scale\":120,\"future\":{raw},\"array\":[[{raw}],{{\"nested\":{raw}}}],\"precise\":18446744073709551617}}");
                fs::write(&path, &original).unwrap();
                let mut service = ConfigService::load(&path).unwrap();
                assert_eq!(service.settings().theme, "light", "{original}");
                assert_eq!(service.settings().ui_scale, 120);
                assert_eq!(
                    &service.settings().unknown_fields["future"],
                    expected,
                    "{original}"
                );
                let mut candidate = service.settings().clone();
                candidate.theme = "dark".into();
                service.save(&candidate).unwrap();
                let reloaded = ConfigService::load(&path).unwrap();
                assert_eq!(reloaded.settings(), &candidate);
                assert_eq!(&reloaded.settings().unknown_fields["future"], expected);
                assert_eq!(&reloaded.settings().unknown_fields["array"][0][0], expected);
                assert_eq!(
                    &reloaded.settings().unknown_fields["array"][1]["nested"],
                    expected
                );
                assert_eq!(
                    reloaded.settings().unknown_fields["precise"].to_string(),
                    "18446744073709551617"
                );
                if schema.is_empty() {
                    assert_eq!(
                        fs::read(service.backup_path().unwrap()).unwrap(),
                        original.as_bytes()
                    );
                } else {
                    assert!(service.diagnostics().is_empty());
                    assert!(service.backup_path().is_none());
                }
            }
        }
    }

    #[test]
    fn public_json_boundary_and_value_contract_preserve_literal_shapes() {
        let original = br#"{
            "$serde_json::private::Numb\u0065r":"123",
            "$serde_json::private::RawValue":"invalid json",
            "nested":[{"$serde_json::private::Number":"not numeric","extra":[true,null,"escaped \"text\""]}],
            "precise":0.123456789012345678901234567890123456789
        }"#;
        let parsed = parse_json_preserving_objects(original).unwrap();
        assert!(parsed.is_object());
        assert_eq!(parsed["$serde_json::private::Number"], json!("123"));
        assert_eq!(
            parsed["$serde_json::private::RawValue"],
            json!("invalid json")
        );
        assert!(parsed["nested"][0].is_object());
        assert_eq!(
            parsed["nested"][0]["extra"],
            json!([true, null, "escaped \"text\""])
        );
        assert_eq!(
            parsed["precise"].to_string(),
            "0.123456789012345678901234567890123456789"
        );
        let (settings, warnings) = AppSettings::from_json(parsed.clone());
        assert!(warnings.is_empty());
        assert_eq!(settings.unknown_fields, parsed.as_object().unwrap().clone());
        let tree = settings.to_json();
        for (key, value) in parsed.as_object().unwrap() {
            assert_eq!(&tree[key], value);
        }
        let bytes = serde_json::to_vec_pretty(&tree).unwrap();
        assert_eq!(parse_json_preserving_objects(&bytes).unwrap(), tree);
        // Byte parsing is also safe when the root is itself a marker object.
        for (bytes, expected) in [
            (
                br#"{"$serde_json::private::Number":"123"}"#.as_slice(),
                json!({"$serde_json::private::Number":"123"}),
            ),
            (
                br#"{"$serde_json::private::RawValue":"null"}"#.as_slice(),
                json!({"$serde_json::private::RawValue":"null"}),
            ),
        ] {
            assert_eq!(parse_json_preserving_objects(bytes).unwrap(), expected);
        }
    }

    #[test]
    fn json_boundary_validates_syntax_and_bounds_nesting() {
        for invalid in [
            b"{bad".as_slice(),
            b"[1,]",
            b"{} trailing",
            br#"{"x":01}"#,
            &[0xff],
            b"",
        ] {
            assert!(parse_json_preserving_objects(invalid).is_err());
        }
        for primitive in ["null", "true", "false", "\"text\"", "18446744073709551617"] {
            let parsed = parse_json_preserving_objects(primitive.as_bytes()).unwrap();
            assert_eq!(parsed.to_string(), primitive);
        }
        let bounded = format!("{}null{}", "[".repeat(128), "]".repeat(128));
        assert!(parse_json_preserving_objects(bounded.as_bytes()).is_ok());
        let excessive = format!("{}null{}", "[".repeat(129), "]".repeat(129));
        assert!(parse_json_preserving_objects(excessive.as_bytes()).is_err());
        // The pre-parse guard must ignore brackets/escaped quotes in strings;
        // the library, not the guard, remains responsible for JSON validation.
        let text = format!("{}\\\"{}\\", "[{".repeat(200), "}]".repeat(200));
        let expected = json!({"text":text});
        let bytes = serde_json::to_vec_pretty(&expected).unwrap();
        assert_eq!(parse_json_preserving_objects(&bytes).unwrap(), expected);
        let very_deep = format!("{}null{}", "[".repeat(10_000), "]".repeat(10_000));
        assert!(parse_json_preserving_objects(very_deep.as_bytes()).is_err());
        let duplicate = br#"{"future":{"$serde_json::private::Number":"first"},"future":{"$serde_json::private::Number":"last"}}"#;
        assert_eq!(
            parse_json_preserving_objects(duplicate).unwrap(),
            json!({"future":{"$serde_json::private::Number":"last"}})
        );
    }
}
