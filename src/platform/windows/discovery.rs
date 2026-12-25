//! Read-only native source adapters. No subprocess, Shell Resolve, or execution.
use super::{
    registry::{wide, Hive, NativePreferenceStore, RegistryKey},
    system::{running_processes, ComApartment},
};
use crate::{domain::*, preferences::StoreError, scanner::*};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};
use windows::{
    core::{Interface, PCWSTR},
    Win32::{
        System::{Com::*, Registry::*},
        UI::Shell::*,
    },
};

pub struct NativeSources {
    pub folders: Vec<PathBuf>,
    shortcuts: Vec<(String, String)>,
}
impl NativeSources {
    pub fn new(folders: Vec<PathBuf>) -> Self {
        Self {
            folders,
            shortcuts: Vec::new(),
        }
    }
}

/// COM lives and dies on the calling worker. Never calls Resolve (including MSI).
pub fn shortcut_target(path: &str) -> Result<String, StoreError> {
    let _apartment = ComApartment::new().map_err(|e| StoreError::new("COM", e.to_string()))?;
    let path = wide(path)?;
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| StoreError::new("ShellLink", e.to_string()))?;
        let file: IPersistFile = link
            .cast()
            .map_err(|e| StoreError::new("IPersistFile", e.to_string()))?;
        file.Load(PCWSTR(path.as_ptr()), STGM_READ)
            .map_err(|e| StoreError::new("load link", e.to_string()))?;
        // GetPath offers a caller-provided length, but no required-size query.
        // Use the full Win32 Unicode bound and reject any unterminated result.
        let mut buffer = vec![0u16; 32768];
        link.GetPath(&mut buffer, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)
            .map_err(|e| StoreError::new("link target", e.to_string()))?;
        let len = buffer
            .iter()
            .position(|u| *u == 0)
            .ok_or_else(|| StoreError::new("link target", "truncated path"))?;
        if len == 0 {
            return Err(StoreError::new(
                "link target",
                "no filesystem target (empty or non-filesystem link)",
            ));
        }
        if len == 32767 {
            return Err(StoreError::new("link target", "possibly truncated path"));
        }
        String::from_utf16(&buffer[..len])
            .map_err(|e| StoreError::new("link target", e.to_string()))
    }
}
/// Expand environment references without invoking a command interpreter.
pub fn expand_environment(text: &str) -> String {
    expand_windows_environment(text, |key| {
        if key.is_empty() || key.contains(['\0', '=']) {
            None
        } else {
            std::env::var(key).ok()
        }
    })
}
pub fn clean_icon_path(raw: &str) -> Option<String> {
    let text = raw.trim_matches(python_whitespace);
    let text = if let Some(rest) = text.strip_prefix('"') {
        rest.split_once('"')?.0
    } else {
        text.split(',').next()?.trim()
    };
    let expanded = expand_environment(text);
    (is_exe(&expanded) && std::path::Path::new(&expanded).is_file()).then_some(expanded)
}
fn fields(key: &RegistryKey, ctx: &mut ScanContext, source: &str) -> BTreeMap<String, String> {
    let mut fields = BTreeMap::new();
    for field in [
        "DisplayName",
        "UninstallString",
        "SystemComponent",
        "ParentKeyName",
        "ReleaseType",
        "Publisher",
        "DisplayVersion",
        "InstallLocation",
        "DisplayIcon",
        "EstimatedSize",
    ] {
        let value = key.read(field).and_then(|v| {
            v.map(|v| {
                if v.kind == REG_DWORD || v.kind == REG_QWORD {
                    v.integer().map(|n| n.to_string())
                } else {
                    v.string()
                }
            })
            .transpose()
        });
        match value {
            Ok(Some(v)) => {
                fields.insert(field.into(), v);
            }
            Ok(None) => {}
            Err(e) => ctx.warn(source, format!("{field}: {e}")),
        }
    }
    fields
}
/// Sibling keys are isolated: one unreadable application does not discard its hive.
fn each_key(
    hive: Hive,
    path: &str,
    view: REG_SAM_FLAGS,
    ctx: &mut ScanContext,
    mut visit: impl FnMut(&str, &RegistryKey, &mut ScanContext),
) -> Result<(), ScanError> {
    ctx.check()?;
    let root = match RegistryKey::open(hive, path, view) {
        Ok(Some(k)) => k,
        Ok(None) => return Ok(()),
        Err(e) => {
            ctx.warn(path, e.to_string());
            return Ok(());
        }
    };
    let names = match root.subkeys_checked(|| {
        ctx.check()
            .map_err(|e| StoreError::new("cancel", e.to_string()))
    }) {
        Ok(n) => n,
        Err(e) => {
            ctx.check()?;
            ctx.warn(path, e.to_string());
            return Ok(());
        }
    };
    for name in names {
        ctx.check()?;
        match root.child(&name) {
            Ok(Some(k)) => visit(&name, &k, ctx),
            Ok(None) => ctx.warn(path, format!("subkey disappeared: {name}")),
            Err(e) => ctx.warn(path, format!("{name}: {e}")),
        }
    }
    Ok(())
}
impl NativeSources {
    fn start_menu(&mut self, ctx: &mut ScanContext) -> Result<Vec<AppEntry>, ScanError> {
        self.shortcuts.clear();
        let mut apps = Vec::new();
        for variable in ["ProgramData", "APPDATA"] {
            ctx.check()?;
            let root = match std::env::var_os(variable) {
                Some(base) => PathBuf::from(base).join(r"Microsoft\Windows\Start Menu\Programs"),
                None => {
                    ctx.warn("Start Menu", format!("{variable} unavailable"));
                    continue;
                }
            };
            for (_, path) in walk_files(&root, usize::MAX, ctx, "Start Menu")? {
                ctx.check()?;
                if !path
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("lnk"))
                {
                    continue;
                }
                let name = path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .trim_matches(python_whitespace)
                    .to_owned();
                if name.is_empty() || skip_shortcut(&name) {
                    continue;
                }
                match shortcut_target(&path.to_string_lossy()) {
                    Ok(target) => {
                        let target = expand_environment(&target);
                        if is_exe(&target)
                            && !is_junk_exe(&target)
                            && std::path::Path::new(&target).is_file()
                        {
                            self.shortcuts.push((name.clone(), target.clone()));
                            if !is_runtime_package(&name) {
                                let mut app = AppEntry::new(name, AppTarget::FilePath(target));
                                app.source = AppSource::Shortcut;
                                apps.push(app);
                            }
                        }
                    }
                    Err(e) => ctx.warn("Start Menu", format!("{}: {e}", path.display())),
                }
            }
        }
        Ok(apps)
    }
    fn registry(&self, ctx: &mut ScanContext) -> Result<Vec<AppEntry>, ScanError> {
        let mut lookup = BTreeMap::new();
        for hive in [Hive::LocalMachine, Hive::CurrentUser] {
            each_key(
                hive,
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths",
                KEY_WOW64_64KEY,
                ctx,
                |name, key, ctx| match key.read("").and_then(|v| v.map(|v| v.string()).transpose())
                {
                    Ok(Some(raw)) => {
                        if let Some(path) = clean_icon_path(&raw) {
                            if !is_junk_exe(&path) {
                                lookup.insert(slug(&exe_stem_display(name)), path);
                            }
                        }
                    }
                    Ok(None) => {}
                    Err(e) => ctx.warn("App Paths", format!("{name}: {e}")),
                },
            )?;
        }
        let mut apps = Vec::new();
        for hive in [Hive::LocalMachine, Hive::CurrentUser] {
            // Match both physical baseline paths explicitly. HKCU Software is
            // largely shared between WOW64 views, so merely requesting the 32-bit
            // view can miss an explicitly stored HKCU\Software\WOW6432Node tree.
            for path in [
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
                r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
            ] {
                each_key(hive, path, KEY_WOW64_64KEY, ctx, |name, key, ctx| {
                    let values = fields(key, ctx, "Uninstall");
                    if !uninstall_allowed(name, &values) {
                        return;
                    }
                    let get = |key: &str| {
                        values
                            .get(key)
                            .map(|s| s.trim_matches(python_whitespace))
                            .unwrap_or("")
                    };
                    let display = get("DisplayName");
                    let install = expand_environment(get("InstallLocation"));
                    let target = match_shortcut_target(display, &install, &self.shortcuts)
                        .or_else(|| clean_icon_path(get("DisplayIcon")).filter(|p| !is_junk_exe(p)))
                        .or_else(|| lookup.get(&slug(display)).cloned());
                    if let Some(target) = target {
                        if !is_exe(&target)
                            || is_junk_exe(&target)
                            || !std::path::Path::new(&target).is_file()
                        {
                            return;
                        }
                        let mut app = AppEntry::new(display, AppTarget::FilePath(target));
                        app.publisher = get("Publisher").into();
                        app.version = get("DisplayVersion").into();
                        app.source = AppSource::Registry;
                        app.size_mb = get("EstimatedSize")
                            .parse::<u64>()
                            .map(|n| ((n as f64 / 1024.0) * 10.0).round() / 10.0)
                            .unwrap_or(0.0);
                        apps.push(app);
                    }
                })?;
            }
        }
        let mut seen = BTreeSet::new();
        apps.retain(|app| seen.insert(app.target.identity()));
        Ok(apps)
    }
    fn steam(&self, ctx: &mut ScanContext) -> Result<Vec<AppEntry>, ScanError> {
        let mut root = None;
        for view in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
            ctx.check()?;
            match RegistryKey::open(Hive::LocalMachine, r"SOFTWARE\Valve\Steam", view)
                .and_then(|key| {
                    key.map(|k| k.read("InstallPath"))
                        .transpose()
                        .map(Option::flatten)
                })
                .and_then(|v| v.map(|v| v.string()).transpose())
            {
                Ok(Some(value)) if !value.is_empty() => {
                    root = Some(PathBuf::from(value));
                    break;
                }
                Ok(_) => {}
                Err(e) => ctx.warn("Steam registry", e.to_string()),
            }
        }
        let Some(root) = root else {
            return Ok(Vec::new());
        };
        let mut libraries = vec![root.clone()];
        let vdf = root.join("steamapps").join("libraryfolders.vdf");
        match read_vdf_file(&vdf, ctx) {
            Ok(text) => match steam_library_paths(&text, &ctx.cancel) {
                Ok(paths) => libraries.extend(paths),
                Err(ScanError::Cancelled) => return Err(ScanError::Cancelled),
                Err(e) => ctx.warn("Steam libraries", e.to_string()),
            },
            Err(ScanError::Cancelled) => return Err(ScanError::Cancelled),
            Err(e) => ctx.warn("Steam libraries", e.to_string()),
        }
        scan_steam(&libraries, ctx)
    }
}
impl DiscoverySources for NativeSources {
    fn discover(
        &mut self,
        source: Source,
        ctx: &mut ScanContext,
    ) -> Result<Vec<AppEntry>, ScanError> {
        match source {
            Source::StartMenu => self.start_menu(ctx),
            Source::Registry => self.registry(ctx),
            Source::Steam => self.steam(ctx),
            Source::Folders => {
                let folders: Vec<_> = self
                    .folders
                    .iter()
                    .map(|p| PathBuf::from(expand_environment(&p.to_string_lossy())))
                    .collect();
                scan_folders(&folders, ctx)
            }
        }
    }
    fn running(&mut self, ctx: &mut ScanContext) -> Result<BTreeSet<AppIdentity>, ScanError> {
        running_processes(ctx)
    }
    fn classify(&self, target: &AppTarget) -> PathAccess {
        classify_target(target)
    }
}

/// Safe default for upcoming UI scans: read-only authoritative storage and one
/// shared cancellation token, including native registry enumeration loops.
pub fn spawn_native_scan(job_id: u64, folders: Vec<PathBuf>) -> std::io::Result<ScanJob> {
    let cancel = CancelToken::default();
    let store = NativePreferenceStore::read_only().with_cancel(cancel.clone());
    ScanJob::spawn_with_cancel(
        job_id,
        cancel,
        Box::new(NativeSources::new(folders)),
        Box::new(store),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_unicode_link_roundtrip_without_resolve_or_execution() {
        let temp = crate::scanner::tests::Temp::new();
        let target = temp.file("应用 空格.exe");
        let linkpath = temp.0.join("应用.lnk");
        {
            let _apartment = ComApartment::new().unwrap();
            unsafe {
                let link: IShellLinkW =
                    CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
                let target = wide(target.to_str().unwrap()).unwrap();
                link.SetPath(PCWSTR(target.as_ptr())).unwrap();
                let file: IPersistFile = link.cast().unwrap();
                let path = wide(linkpath.to_str().unwrap()).unwrap();
                file.Save(PCWSTR(path.as_ptr()), true).unwrap();
            }
        }
        assert_eq!(
            AppTarget::FilePath(shortcut_target(linkpath.to_str().unwrap()).unwrap()).identity(),
            AppTarget::FilePath(target.to_string_lossy().into_owned()).identity()
        );
        let bad = temp.file("malformed.lnk");
        assert!(shortcut_target(bad.to_str().unwrap()).is_err());
    }
}
