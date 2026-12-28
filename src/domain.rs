//! Platform-independent application models and lexical Windows path identity.
#![forbid(unsafe_code)]
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PreferenceMode {
    #[default]
    Default,
    PowerSaving,
    HighPerformance,
    /// Retains unavailable and legacy IDs when reading; new assignments validate the ID.
    Specific(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preference {
    pub mode: PreferenceMode,
    pub extra_flags: BTreeMap<String, String>,
    pub raw: String,
}

impl Preference {
    pub fn parse(raw: &str) -> Self {
        let mut flags = BTreeMap::new();
        for token in raw.split(';') {
            if let Some((key, value)) = token.trim().split_once('=') {
                flags.insert(key.trim().to_owned(), value.trim().to_owned());
            }
        }
        let gpu = flags.remove("GpuPreference").unwrap_or_default();
        let specific = flags.remove("SpecificAdapter").unwrap_or_default();
        // Baseline precedence: explicit power/high wins over a legacy SpecificAdapter,
        // except for the modern specific sentinel.
        let mode = match (gpu.as_str(), specific.is_empty()) {
            ("1073741824", false) => PreferenceMode::Specific(specific),
            ("1", _) => PreferenceMode::PowerSaving,
            ("2", _) => PreferenceMode::HighPerformance,
            (_, false) => PreferenceMode::Specific(specific),
            _ => PreferenceMode::Default,
        };
        Self {
            mode,
            extra_flags: flags,
            raw: raw.into(),
        }
    }

    pub fn build(
        mode: &PreferenceMode,
        flags: &BTreeMap<String, String>,
    ) -> Result<String, String> {
        if let PreferenceMode::Specific(id) = mode {
            if !is_full_adapter_id(id) {
                return Err("specific adapter requires VEN&DEV&SUBSYS (4/4/8 hex digits)".into());
            }
        }
        let mut tokens = Vec::new();
        for (key, value) in flags {
            if key != "GpuPreference" && key != "SpecificAdapter" {
                if key.contains([';', '=']) || value.contains(';') {
                    return Err("preference flag contains a token delimiter".into());
                }
                tokens.push(format!("{key}={value}"));
            }
        }
        match mode {
            PreferenceMode::Default => tokens.push("GpuPreference=0".into()),
            PreferenceMode::PowerSaving => tokens.push("GpuPreference=1".into()),
            PreferenceMode::HighPerformance => tokens.push("GpuPreference=2".into()),
            PreferenceMode::Specific(id) => {
                tokens.push(format!("SpecificAdapter={}", id.trim().to_uppercase()));
                tokens.push("GpuPreference=1073741824".into());
            }
        }
        Ok(tokens.join(";") + ";")
    }
}

pub fn is_full_adapter_id(id: &str) -> bool {
    let groups: Vec<_> = id.trim().split('&').collect();
    groups.len() == 3
        && groups
            .iter()
            .zip([4, 4, 8])
            .all(|(s, n)| s.len() == n && s.bytes().all(|b| b.is_ascii_hexdigit()))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GpuAdapter {
    pub name: String,
    pub adapter_id: String,
    pub vendor: String,
    pub role: String,
    pub vram_mb: u64,
    pub driver_version: String,
    pub pnp_device_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AppTarget {
    FilePath(String),
    ApplicationId(String),
}

impl AppTarget {
    /// Original registry value name; never use a basename as an identifier.
    pub fn storage_name(&self) -> &str {
        match self {
            Self::FilePath(s) | Self::ApplicationId(s) => s,
        }
    }
    pub fn identity(&self) -> AppIdentity {
        match self {
            Self::FilePath(s) => AppIdentity::Path(normalize_windows_path(s)),
            Self::ApplicationId(s) => AppIdentity::ApplicationId(s.clone()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AppIdentity {
    Path(NormalizedPath),
    ApplicationId(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NormalizedPath {
    pub anchor: String,
    pub components: Vec<String>,
}

/// Lexical only: no existence checks, symlink resolution, or basename collapsing.
/// Drive-relative (`C:foo`) and rooted (`C:\foo`) paths have distinct anchors.
pub fn normalize_windows_path(path: &str) -> NormalizedPath {
    let mut path = path.trim().replace('/', "\\").to_lowercase();
    for prefix in ["\\\\?\\", "\\??\\"] {
        if let Some(rest) = path.strip_prefix(prefix) {
            path = if let Some(unc) = rest.strip_prefix("unc\\") {
                format!("\\\\{unc}")
            } else {
                rest.into()
            };
            break;
        }
    }
    let (anchor, rest, rooted) = if let Some(unc) = path.strip_prefix("\\\\") {
        let mut parts = unc.split('\\').filter(|s| !s.is_empty());
        let server = parts.next().unwrap_or("");
        let share = parts.next().unwrap_or("");
        (
            format!("\\\\{server}\\{share}"),
            parts.collect::<Vec<_>>().join("\\"),
            true,
        )
    } else if path.as_bytes().get(1) == Some(&b':') && path.as_bytes()[0].is_ascii_alphabetic() {
        let rooted = path.as_bytes().get(2) == Some(&b'\\');
        (
            format!("{}{}", &path[..2], if rooted { "\\" } else { "" }),
            path[2..].trim_start_matches('\\').into(),
            rooted,
        )
    } else if let Some(rest) = path.strip_prefix('\\') {
        ("\\".into(), rest.into(), true)
    } else {
        (String::new(), path, false)
    };
    let mut components: Vec<String> = Vec::new();
    for part in rest.split('\\') {
        match part {
            "" | "." => {}
            ".." if components.last().is_some_and(|s| s != "..") => {
                components.pop();
            }
            ".." if rooted => {}
            _ => components.push(part.into()),
        }
    }
    NormalizedPath { anchor, components }
}

pub fn is_directory_prefix(directory: &str, path: &str) -> bool {
    let parent = normalize_windows_path(directory);
    let child = normalize_windows_path(path);
    parent.anchor == child.anchor && child.components.starts_with(&parent.components)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AppSource {
    GraphicsPreference,
    Store,
    Registry,
    Steam,
    Shortcut,
    Folder,
    Other(String),
}
impl AppSource {
    pub fn priority(&self) -> u8 {
        match self {
            Self::GraphicsPreference | Self::Store => 3,
            Self::Registry | Self::Steam => 2,
            Self::Folder => 0,
            _ => 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AppEntry {
    pub name: String,
    pub target: AppTarget,
    pub publisher: String,
    pub version: String,
    pub source: AppSource,
    pub size_mb: f64,
    pub preference: Preference,
    pub is_running: bool,
}
impl AppEntry {
    pub fn new(name: impl Into<String>, target: AppTarget) -> Self {
        Self {
            name: name.into(),
            target,
            publisher: String::new(),
            version: String::new(),
            source: AppSource::Registry,
            size_mb: 0.0,
            preference: Preference::default(),
            is_running: false,
        }
    }
    pub fn is_assigned(&self) -> bool {
        self.preference.mode != PreferenceMode::Default
    }

    /// Display-only, conservative classification. Positive discovery evidence
    /// wins over filename heuristics; an unknown executable is not a service.
    pub fn is_background_component(&self) -> bool {
        if matches!(
            self.source,
            AppSource::Registry
                | AppSource::Shortcut
                | AppSource::Steam
                | AppSource::Store
                | AppSource::Folder
        ) {
            return false;
        }
        let AppTarget::FilePath(path) = &self.target else {
            return false;
        };
        let path = path.replace('/', "\\").to_ascii_lowercase();
        let name = path.rsplit('\\').next().unwrap_or(&path);
        let system_host = (path.contains("\\windows\\system32\\")
            || path.contains("\\windows\\syswow64\\"))
            && matches!(
                name,
                "svchost.exe"
                    | "services.exe"
                    | "spoolsv.exe"
                    | "dllhost.exe"
                    | "wmiprvse.exe"
                    | "lsass.exe"
                    | "csrss.exe"
                    | "smss.exe"
                    | "wininit.exe"
                    | "winlogon.exe"
                    | "audiodg.exe"
                    | "searchindexer.exe"
                    | "securityhealthservice.exe"
            );
        let helper = matches!(
            name,
            "crashpad_handler.exe"
                | "crashreporter.exe"
                | "crashhandler.exe"
                | "notification_helper.exe"
                | "uninstall.exe"
                | "uninstaller.exe"
                | "updater.exe"
        );
        let numbered_uninstaller = name
            .strip_prefix("unins")
            .and_then(|s| s.strip_suffix(".exe"))
            .is_some_and(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()));
        system_host || helper || numbered_uninstaller
    }
}

/// Only confirmed missing files on accessible volumes may be auto-cleaned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathAccess {
    Present,
    MissingOnAccessibleVolume,
    PermissionDenied,
    Offline,
    Unknown,
    ApplicationId,
}

pub fn deduplicate_apps(apps: Vec<AppEntry>) -> (Vec<AppEntry>, usize) {
    fn display(a: &AppEntry, b: &AppEntry) -> Ordering {
        b.is_assigned()
            .cmp(&a.is_assigned())
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.target.identity().cmp(&b.target.identity()))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.target.cmp(&b.target))
    }
    fn size(app: &AppEntry) -> f64 {
        if app.size_mb.is_finite() {
            app.size_mb.max(0.0)
        } else {
            0.0
        }
    }
    let count = apps.len();
    let mut best: HashMap<AppIdentity, AppEntry> = HashMap::new();
    for app in apps {
        best.entry(app.target.identity())
            .and_modify(|previous| {
                let ordering = app
                    .is_assigned()
                    .cmp(&previous.is_assigned())
                    .then(app.source.priority().cmp(&previous.source.priority()))
                    .then_with(|| size(&app).total_cmp(&size(previous)))
                    .then_with(|| display(previous, &app));
                if ordering == Ordering::Greater {
                    *previous = app.clone();
                }
            })
            .or_insert(app);
    }
    let mut apps: Vec<_> = best.into_values().collect();
    apps.sort_by(display);
    let removed = count - apps.len();
    (apps, removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_only_classifies_only_known_background_executables() {
        for path in [
            r"C:\Windows\System32\svchost.exe",
            r"C:\Windows\System32\wbem\WmiPrvSE.exe",
            "C:/Windows/SysWOW64/dllhost.exe",
            r"D:\Tools\crashpad_handler.exe",
            r"D:\Tools\unins000.exe",
            r"D:\Tools\updater.exe",
        ] {
            let mut app = AppEntry::new("Entry", AppTarget::FilePath(path.into()));
            app.source = AppSource::GraphicsPreference;
            assert!(app.is_background_component(), "{path}");
        }
    }

    #[test]
    fn apps_only_keeps_unknown_programs_and_positive_application_evidence() {
        for path in [
            r"D:\Tools\service.exe",
            r"D:\Tools\service-editor.exe",
            r"D:\Tools\svchost.exe",
            r"C:\Windows\System32\notepad.exe",
            r"C:\Windows\explorer.exe",
            r"D:\Tools\update.exe",
            r"D:\Tools\my-crashreporter-editor.exe",
        ] {
            let mut app = AppEntry::new("Service Pack Editor", AppTarget::FilePath(path.into()));
            app.source = AppSource::GraphicsPreference;
            assert!(!app.is_background_component(), "{path}");
        }
        for source in [
            AppSource::Registry,
            AppSource::Shortcut,
            AppSource::Steam,
            AppSource::Folder,
            AppSource::Store,
        ] {
            let mut app = AppEntry::new(
                "User-facing tool",
                AppTarget::FilePath(r"D:\Tools\updater.exe".into()),
            );
            app.source = source;
            assert!(!app.is_background_component());
        }
    }

    #[test]
    fn preference_modes_flags_and_legacy() {
        for mode in [
            PreferenceMode::Default,
            PreferenceMode::PowerSaving,
            PreferenceMode::HighPerformance,
            PreferenceMode::Specific("8086&1234&00000000".into()),
        ] {
            let flags = BTreeMap::from([
                ("AutoHDR".into(), "1".into()),
                ("Future".into(), "x=y".into()),
            ]);
            let parsed = Preference::parse(&Preference::build(&mode, &flags).unwrap());
            assert_eq!(parsed.mode, mode);
            assert_eq!(parsed.extra_flags, flags);
        }
        assert_eq!(
            Preference::parse("SpecificAdapter=unavailable;").mode,
            PreferenceMode::Specific("unavailable".into())
        );
        assert_eq!(
            Preference::parse("SpecificAdapter=legacy;GpuPreference=1;").mode,
            PreferenceMode::PowerSaving
        );
        assert_eq!(
            Preference::parse("SpecificAdapter=legacy;GpuPreference=1073741824;").mode,
            PreferenceMode::Specific("legacy".into())
        );
        for id in [
            "8086&1234",
            "8086&1234&0000000G",
            "8086&1234&000000000",
            "8086&1234&00000000&1",
        ] {
            assert!(!is_full_adapter_id(id));
        }
        assert!(is_full_adapter_id("10de&abcd&1234abcd"));
        assert!(
            Preference::build(&PreferenceMode::Specific("bad".into()), &BTreeMap::new()).is_err()
        );
    }

    #[test]
    fn path_aliases_anchors_boundaries_unicode() {
        for (a, b) in [
            (r"C:\First\bin\..\APP.exe", "c:/first/app.exe"),
            (r"\\?\C:\First\app.exe", r"c:\first\app.exe"),
            (r"\\?\UNC\主机\共享\a\..\应用.exe", r"\\主机\共享\应用.exe"),
            (r"C:\..\app.exe", r"C:\app.exe"),
        ] {
            assert_eq!(normalize_windows_path(a), normalize_windows_path(b));
        }
        assert!(!is_directory_prefix(
            r"C:\Apps\Alpha",
            r"C:\Apps\AlphaBeta\a.exe"
        ));
        assert!(is_directory_prefix(
            r"C:\Apps\Alpha\",
            r"c:/apps/alpha/bin/a.exe"
        ));
        assert_ne!(
            normalize_windows_path("C:app.exe"),
            normalize_windows_path(r"C:\app.exe")
        );
        assert_ne!(
            normalize_windows_path(r"\\host\share\app.exe"),
            normalize_windows_path(r"\\host\other\app.exe")
        );
        assert_ne!(
            AppTarget::ApplicationId("x".into()).identity(),
            AppTarget::FilePath("x".into()).identity()
        );
    }

    #[test]
    fn dedup_assignment_priority_size_and_order() {
        let entry = |name: &str, path: &str| AppEntry::new(name, AppTarget::FilePath(path.into()));
        let a = entry("A", r"C:\First\app.exe");
        let mut assigned = entry("Z", "c:/first/bin/../app.exe");
        assigned.source = AppSource::Folder;
        assigned.preference = Preference::parse("GpuPreference=2;");
        let second = entry("B", r"C:\Second\app.exe");
        let (apps, removed) = deduplicate_apps(vec![a, assigned.clone(), second]);
        assert_eq!(removed, 1);
        assert_eq!(apps[0], assigned);
        assert_eq!(apps.len(), 2);
        let mut small = entry("Small", "c:/a.exe");
        small.size_mb = 1.0;
        let mut big = small.clone();
        big.name = "Big".into();
        big.size_mb = 2.0;
        assert_eq!(deduplicate_apps(vec![small.clone(), big.clone()]).0[0], big);
        small.source = AppSource::GraphicsPreference;
        assert_eq!(deduplicate_apps(vec![big, small.clone()]).0[0], small);
    }
}
