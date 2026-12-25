//! Safe, cancellable discovery and job coordination. A completed result is the only
//! candidate for model replacement; cancelled/failed scans never expose partial rows.
#![forbid(unsafe_code)]
#[cfg(test)]
pub(crate) mod tests;
use crate::{
    domain::*,
    preferences::{PreferenceStore, StoreError},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread,
};

mod filtering;
pub use filtering::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScanError {
    Cancelled,
    Authoritative(StoreError),
    Source(String),
    Panic,
}
impl std::fmt::Display for ScanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for ScanError {}
#[derive(Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);
impl CancelToken {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release)
    }
    pub fn check(&self) -> Result<(), ScanError> {
        if self.0.load(Ordering::Acquire) {
            Err(ScanError::Cancelled)
        } else {
            Ok(())
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    StartMenu,
    Registry,
    Steam,
    Folders,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanWarning {
    pub source: String,
    pub message: String,
}
#[derive(Clone, Debug)]
pub enum Progress {
    Source(Source),
    Warning(ScanWarning),
}
#[derive(Clone, Debug)]
pub struct Tagged<T> {
    pub job_id: u64,
    pub value: T,
}
impl<T> Tagged<T> {
    pub fn for_job(self, current: u64) -> Option<T> {
        (self.job_id == current).then_some(self.value)
    }
}
pub struct ScanContext {
    #[cfg(test)]
    cancel_after: std::cell::Cell<usize>,
    #[cfg(test)]
    visited_directories: Vec<PathBuf>,
    pub cancel: CancelToken,
    warnings: Vec<ScanWarning>,
    omitted: usize,
    events: Option<(u64, mpsc::SyncSender<Tagged<Progress>>)>,
}
impl ScanContext {
    pub fn new(cancel: CancelToken) -> Self {
        Self {
            #[cfg(test)]
            cancel_after: std::cell::Cell::new(usize::MAX),
            #[cfg(test)]
            visited_directories: Vec::new(),
            cancel,
            warnings: Vec::new(),
            omitted: 0,
            events: None,
        }
    }
    pub fn check(&self) -> Result<(), ScanError> {
        #[cfg(test)]
        {
            let remaining = self.cancel_after.get();
            if remaining == 0 {
                self.cancel.cancel();
            } else {
                self.cancel_after.set(remaining - 1);
            }
        }
        self.cancel.check()
    }
    pub fn warn(&mut self, source: impl Into<String>, message: impl Into<String>) {
        if self.cancel.check().is_err() {
            return;
        }
        let warning = ScanWarning {
            source: source.into(),
            message: message.into(),
        };
        self.emit(Progress::Warning(warning.clone()));
        if self.warnings.len() < 256 {
            self.warnings.push(warning)
        } else {
            self.omitted += 1;
        }
    }
    fn emit(&self, value: Progress) {
        if let Some((job_id, tx)) = &self.events {
            let _ = tx.try_send(Tagged {
                job_id: *job_id,
                value,
            });
        }
    }
    pub fn warnings(&self) -> &[ScanWarning] {
        &self.warnings
    }
}
pub trait DiscoverySources: Send {
    fn discover(
        &mut self,
        source: Source,
        ctx: &mut ScanContext,
    ) -> Result<Vec<AppEntry>, ScanError>;
    fn running(&mut self, ctx: &mut ScanContext) -> Result<BTreeSet<AppIdentity>, ScanError>;
    fn classify(&self, target: &AppTarget) -> PathAccess;
}
#[derive(Debug)]
pub struct ScanResult {
    pub apps: Vec<AppEntry>,
    pub warnings: Vec<ScanWarning>,
    pub omitted_warnings: usize,
    pub duplicates_removed: usize,
}
pub fn scan(
    sources: &mut dyn DiscoverySources,
    store: &dyn PreferenceStore,
    mut ctx: ScanContext,
) -> Result<ScanResult, ScanError> {
    ctx.check()?;
    let mut apps = Vec::new();
    for source in [
        Source::StartMenu,
        Source::Registry,
        Source::Steam,
        Source::Folders,
    ] {
        ctx.check()?;
        ctx.emit(Progress::Source(source));
        match sources.discover(source, &mut ctx) {
            Ok(rows) => {
                let prior: BTreeSet<_> = apps
                    .iter()
                    .map(|app: &AppEntry| app.target.identity())
                    .collect();
                for row in rows {
                    ctx.check()?;
                    if matches!(source, Source::Steam | Source::Folders)
                        && prior.contains(&row.target.identity())
                    {
                        continue;
                    }
                    apps.push(row);
                }
            }
            Err(ScanError::Cancelled) => return Err(ScanError::Cancelled),
            Err(error) => ctx.warn(format!("{source:?}"), error.to_string()),
        }
    }
    ctx.check()?;
    let prefs = store.enumerate();
    ctx.check()?;
    let prefs = prefs.map_err(ScanError::Authoritative)?;
    // Registry names are authoritative write/delete targets. Conflicting lexical
    // aliases abort rather than choosing an alias and enabling destructive actions.
    let mut identities = BTreeMap::new();
    for (target, raw) in prefs {
        ctx.check()?;
        if let Some(previous) = identities.insert(target.identity(), (target.clone(), raw.clone()))
        {
            if previous.0.storage_name() != target.storage_name() {
                return Err(ScanError::Authoritative(StoreError::new(
                    "overlay preferences",
                    "conflicting registry path aliases",
                )));
            }
        }
    }
    for app in &mut apps {
        ctx.check()?;
        if let Some((target, raw)) = identities.get(&app.target.identity()) {
            app.target = target.clone();
            app.preference = Preference::parse(raw);
        }
    }
    let known: BTreeSet<_> = apps.iter().map(|a| a.target.identity()).collect();
    for (identity, (target, raw)) in identities {
        ctx.check()?;
        if known.contains(&identity) {
            continue;
        }
        let mut app = AppEntry::new(target_name(&target), target);
        app.source = match sources.classify(&app.target) {
            PathAccess::ApplicationId => AppSource::Store,
            PathAccess::Present => AppSource::GraphicsPreference,
            PathAccess::MissingOnAccessibleVolume => AppSource::Other("已失效".into()),
            _ => AppSource::Other("不可访问".into()),
        };
        app.preference = Preference::parse(&raw);
        apps.push(app);
    }
    let (mut apps, duplicates_removed) = deduplicate_apps(apps);
    ctx.check()?;
    let running = match sources.running(&mut ctx) {
        Ok(paths) => paths,
        Err(ScanError::Cancelled) => return Err(ScanError::Cancelled),
        Err(error) => {
            ctx.warn("Processes", error.to_string());
            BTreeSet::new()
        }
    };
    for app in &mut apps {
        ctx.check()?;
        app.is_running = running.contains(&app.target.identity());
    }
    ctx.check()?;
    Ok(ScanResult {
        apps,
        warnings: ctx.warnings,
        omitted_warnings: ctx.omitted,
        duplicates_removed,
    })
}
pub fn target_name(target: &AppTarget) -> String {
    match target {
        AppTarget::ApplicationId(id) => id.split(['_', '!']).next().unwrap_or(id).into(),
        AppTarget::FilePath(path) => {
            let name = exe_stem_display(path);
            if name.is_empty() {
                path.clone()
            } else {
                name
            }
        }
    }
}

/// Own this on the UI. Drop requests cancellation but never blocks the event loop.
/// Call join after receiving completion (or from shutdown/background teardown).
/// Both channels are bounded; terminal delivery is separate so progress cannot
/// displace it. UI must check job_id before committing any event/result.
pub struct ScanJob {
    pub job_id: u64,
    pub cancel: CancelToken,
    pub progress: mpsc::Receiver<Tagged<Progress>>,
    pub completion: mpsc::Receiver<Tagged<Result<ScanResult, ScanError>>>,
    thread: Option<thread::JoinHandle<()>>,
}
impl ScanJob {
    pub fn spawn(
        job_id: u64,
        sources: Box<dyn DiscoverySources>,
        store: Box<dyn PreferenceStore>,
    ) -> io::Result<Self> {
        Self::spawn_with_cancel(job_id, CancelToken::default(), sources, store)
    }
    pub fn spawn_with_cancel(
        job_id: u64,
        cancel: CancelToken,
        mut sources: Box<dyn DiscoverySources>,
        store: Box<dyn PreferenceStore>,
    ) -> io::Result<Self> {
        let token = cancel.clone();
        let (ptx, progress) = mpsc::sync_channel(32);
        let (tx, completion) = mpsc::sync_channel(1);
        let handle = thread::Builder::new()
            .name(format!("gpuroute-scan-{job_id}"))
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let mut ctx = ScanContext::new(token);
                    ctx.events = Some((job_id, ptx));
                    scan(sources.as_mut(), store.as_ref(), ctx)
                }))
                .unwrap_or(Err(ScanError::Panic));
                let _ = tx.send(Tagged {
                    job_id,
                    value: result,
                });
            })?;
        Ok(Self {
            job_id,
            cancel,
            progress,
            completion,
            thread: Some(handle),
        })
    }
    pub fn join(mut self) -> thread::Result<()> {
        self.thread.take().unwrap().join()
    }
}
impl Drop for ScanJob {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// No missing classification without an independently accessible rooted volume/share.
pub fn classify_observation(
    file: Result<bool, io::ErrorKind>,
    anchor: Option<Result<bool, io::ErrorKind>>,
) -> PathAccess {
    match file {
        Ok(true) => PathAccess::Present,
        Err(io::ErrorKind::PermissionDenied) => PathAccess::PermissionDenied,
        Err(io::ErrorKind::NotFound) => match anchor {
            Some(Ok(true)) => PathAccess::MissingOnAccessibleVolume,
            Some(Err(io::ErrorKind::PermissionDenied)) => PathAccess::PermissionDenied,
            Some(Ok(false)) | Some(Err(io::ErrorKind::NotFound)) => PathAccess::Offline,
            _ => PathAccess::Unknown,
        },
        _ => PathAccess::Unknown,
    }
}
pub fn classify_target(target: &AppTarget) -> PathAccess {
    let AppTarget::FilePath(path) = target else {
        return PathAccess::ApplicationId;
    };
    let file = fs::metadata(path)
        .map(|m| m.is_file())
        .map_err(|e| e.kind());
    let normalized = normalize_windows_path(path);
    let anchor = if normalized.anchor.ends_with(":\\")
        || (normalized.anchor.starts_with("\\\\")
            && normalized
                .anchor
                .split('\\')
                .filter(|s| !s.is_empty())
                .count()
                == 2)
    {
        Some(
            fs::metadata(format!("{}\\", normalized.anchor))
                .map(|m| m.is_dir())
                .map_err(|e| e.kind()),
        )
    } else {
        None
    };
    classify_observation(file, anchor)
}

fn reparse(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}
/// Never descend a reparse point, including an explicit root. Each directory is
/// rechecked using symlink_metadata; lexical containment is not a security check.
/// Concurrent privileged filesystem replacement remains outside snapshot guarantees.
pub fn walk_files(
    root: &Path,
    max_depth: usize,
    ctx: &mut ScanContext,
    source: &str,
) -> Result<Vec<(usize, PathBuf)>, ScanError> {
    let mut result = Vec::new();
    walk_file_layers(root, max_depth, ctx, source, |depth, files, ctx| {
        for path in files {
            ctx.check()?;
            result.push((depth, path));
        }
        Ok(true)
    })?;
    Ok(result)
}

/// Visit all files at one depth before deciding whether to open any directories
/// at the next depth. Steam's candidate cutoff must stop I/O, not just scoring.
fn walk_file_layers(
    root: &Path,
    max_depth: usize,
    ctx: &mut ScanContext,
    source: &str,
    mut layer: impl FnMut(usize, Vec<PathBuf>, &mut ScanContext) -> Result<bool, ScanError>,
) -> Result<(), ScanError> {
    let mut pending = vec![root.to_path_buf()];
    for depth in 0..=max_depth {
        let mut files = Vec::new();
        let mut children = Vec::new();
        for path in pending {
            ctx.check()?;
            let metadata = match fs::symlink_metadata(&path) {
                Ok(m) => m,
                Err(e) => {
                    ctx.warn(source, format!("{}: {e}", path.display()));
                    continue;
                }
            };
            if reparse(&metadata) {
                ctx.warn(source, format!("Skipped reparse point: {}", path.display()));
                continue;
            }
            #[cfg(test)]
            ctx.visited_directories.push(path.clone());
            let entries = match fs::read_dir(&path) {
                Ok(e) => e,
                Err(e) => {
                    ctx.warn(source, format!("{}: {e}", path.display()));
                    continue;
                }
            };
            for entry in entries {
                ctx.check()?;
                let entry = match entry {
                    Ok(e) => e,
                    Err(e) => {
                        ctx.warn(source, e.to_string());
                        continue;
                    }
                };
                let path = entry.path();
                let metadata = match fs::symlink_metadata(&path) {
                    Ok(m) => m,
                    Err(e) => {
                        ctx.warn(source, e.to_string());
                        continue;
                    }
                };
                if reparse(&metadata) {
                    continue;
                }
                if metadata.is_dir()
                    && depth < max_depth
                    && (source == "Start Menu"
                        || !(skip_directory_exact(&entry.file_name().to_string_lossy())
                            || (source == "Folders"
                                && entry
                                    .file_name()
                                    .to_string_lossy()
                                    .to_lowercase()
                                    .starts_with("crash"))))
                {
                    children.push(path);
                } else if metadata.is_file() {
                    files.push(path);
                }
            }
        }
        ctx.check()?;
        files.sort();
        if !layer(depth, files, ctx)? || children.is_empty() {
            break;
        }
        children.sort();
        pending = children;
    }
    Ok(())
}
pub fn scan_folders(
    folders: &[PathBuf],
    ctx: &mut ScanContext,
) -> Result<Vec<AppEntry>, ScanError> {
    let mut apps = Vec::new();
    for root in folders {
        ctx.check()?;
        for (_, path) in walk_files(root, 2, ctx, "Folders")? {
            ctx.check()?;
            let text = path.to_string_lossy();
            if !is_exe(&text) || is_junk_exe(&text) {
                continue;
            }
            let mut app = AppEntry::new(
                exe_stem_display(&text),
                AppTarget::FilePath(text.into_owned()),
            );
            app.source = AppSource::Folder;
            app.publisher = path
                .parent()
                .and_then(Path::file_name)
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            app.size_mb = path.metadata().map(|m| round_mb(m.len())).unwrap_or(0.0);
            apps.push(app);
        }
    }
    Ok(deduplicate_apps(apps).0)
}
fn round_mb(bytes: u64) -> f64 {
    round_size_mb(bytes, 1048576)
}

/// Python round(units / 2**n, 1): nearest decimal tenth, ties to even.
/// Round the exact binary value after Python's initial integer-to-f64 conversion,
/// without introducing a second rounding from multiplying an f64 by ten.
fn round_size_mb(units: u64, units_per_mb: u64) -> f64 {
    debug_assert!(matches!(units_per_mb, 1024 | 1048576));
    let units = units as f64;
    let mb = units / units_per_mb as f64;
    // At this magnitude an ulp is >=0.125 MiB: rounding to a decimal
    // tenth cannot move the result to a different representable f64.
    if mb >= (1u64 << 49) as f64 {
        return mb;
    }
    let numerator = (units as u128) * 10;
    let denominator = units_per_mb as u128;
    let (tenths, remainder) = (numerator / denominator, numerator % denominator);
    let rounded = tenths
        + u128::from(
            remainder * 2 > denominator || (remainder * 2 == denominator && tenths % 2 == 1),
        );
    rounded as f64 / 10.0
}

pub(crate) fn registry_size_mb(raw: &str) -> f64 {
    raw.parse::<u64>()
        .map(|n| round_size_mb(n, 1024))
        .unwrap_or(0.0)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VdfValue {
    Text(String),
    Object(Vec<(String, VdfValue)>),
}
/// Bounded KeyValues parser; quotes, escaped backslashes/quotes, braces and //
/// comments supported. Malformed input is isolated by its caller per manifest.
pub fn parse_vdf(text: &str, cancel: &CancelToken) -> Result<Vec<(String, VdfValue)>, ScanError> {
    if text.len() > 4 * 1024 * 1024 {
        return Err(ScanError::Source("VDF exceeds 4 MiB".into()));
    }
    #[derive(PartialEq)]
    enum Token {
        Text(String),
        Open,
        Close,
    }
    let mut tokens = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        cancel.check()?;
        match c {
            '\u{feff}' => {}
            c if c.is_whitespace() => {}
            '{' => tokens.push(Token::Open),
            '}' => tokens.push(Token::Close),
            '/' if chars.peek() == Some(&'/') => {
                for c in chars.by_ref() {
                    cancel.check()?;
                    if c == '\n' {
                        break;
                    }
                }
            }
            '"' => {
                let mut value = String::new();
                let mut closed = false;
                while let Some(c) = chars.next() {
                    cancel.check()?;
                    if c == '"' {
                        closed = true;
                        break;
                    }
                    if c == '\\' {
                        match chars.next() {
                            Some('\\') => value.push('\\'),
                            Some('"') => value.push('"'),
                            Some(other) => {
                                value.push('\\');
                                value.push(other)
                            }
                            None => break,
                        }
                    } else {
                        value.push(c)
                    }
                }
                if !closed {
                    return Err(ScanError::Source("unterminated VDF string".into()));
                }
                tokens.push(Token::Text(value));
            }
            _ => return Err(ScanError::Source("unexpected VDF token".into())),
        }
    }
    fn object(
        tokens: &mut std::vec::IntoIter<Token>,
        nested: bool,
        depth: usize,
        cancel: &CancelToken,
    ) -> Result<Vec<(String, VdfValue)>, ScanError> {
        if depth > 64 {
            return Err(ScanError::Source("VDF nesting limit".into()));
        }
        let mut result = Vec::new();
        while let Some(token) = tokens.next() {
            cancel.check()?;
            let key = match token {
                Token::Text(s) => s,
                Token::Close if nested => return Ok(result),
                _ => return Err(ScanError::Source("invalid VDF key".into())),
            };
            let value = match tokens.next() {
                Some(Token::Text(s)) => VdfValue::Text(s),
                Some(Token::Open) => VdfValue::Object(object(tokens, true, depth + 1, cancel)?),
                _ => return Err(ScanError::Source("missing VDF value".into())),
            };
            result.push((key, value));
        }
        if nested {
            Err(ScanError::Source("unclosed VDF object".into()))
        } else {
            Ok(result)
        }
    }
    object(&mut tokens.into_iter(), false, 0, cancel)
}

/// Bound allocation and check cancellation between reads, even if a local
/// untrusted file grows after metadata was inspected.
pub fn read_vdf_file(path: &Path, ctx: &ScanContext) -> Result<String, ScanError> {
    use std::io::Read;
    ctx.check()?;
    let mut file = fs::File::open(path).map_err(|e| ScanError::Source(e.to_string()))?;
    let mut bytes = Vec::new();
    let mut buffer = [0; 8192];
    loop {
        ctx.check()?;
        let n = file
            .read(&mut buffer)
            .map_err(|e| ScanError::Source(e.to_string()))?;
        if n == 0 {
            break;
        }
        if bytes.len() + n > 4 * 1024 * 1024 {
            return Err(ScanError::Source("VDF exceeds 4 MiB".into()));
        }
        bytes.extend_from_slice(&buffer[..n]);
    }
    String::from_utf8(bytes).map_err(|e| ScanError::Source(e.to_string()))
}
fn vdf_text<'a>(items: &'a [(String, VdfValue)], field: &str) -> Option<&'a str> {
    items.iter().rev().find_map(|(k, v)| {
        if k.eq_ignore_ascii_case(field) {
            if let VdfValue::Text(s) = v {
                Some(s.as_str())
            } else {
                None
            }
        } else {
            None
        }
    })
}
pub fn steam_library_paths(text: &str, cancel: &CancelToken) -> Result<Vec<PathBuf>, ScanError> {
    fn collect(
        items: &[(String, VdfValue)],
        paths: &mut Vec<PathBuf>,
        cancel: &CancelToken,
    ) -> Result<(), ScanError> {
        for (key, value) in items {
            cancel.check()?;
            match value {
                VdfValue::Text(s) if key.eq_ignore_ascii_case("path") => {
                    paths.push(PathBuf::from(s))
                }
                VdfValue::Object(items) => collect(items, paths, cancel)?,
                _ => {}
            }
        }
        Ok(())
    }
    let mut paths = Vec::new();
    collect(&parse_vdf(text, cancel)?, &mut paths, cancel)?;
    Ok(paths)
}
/// Windows validation on every host; reject ADS, rooted, parent, device and
/// trailing-dot/space aliases. Then validate real path components, not slugs.
pub fn safe_steam_install_dir(relative: &str) -> Result<PathBuf, ScanError> {
    let bad = || ScanError::Source("unsafe Steam installdir".into());
    if relative.is_empty() || relative.starts_with(['\\', '/']) || relative.contains([':', '\0']) {
        return Err(bad());
    }
    let mut path = PathBuf::new();
    for part in relative.split(['\\', '/']) {
        let device = part.split('.').next().unwrap_or("").to_uppercase();
        if part.is_empty()
            || part == "."
            || part == ".."
            || part.ends_with(['.', ' '])
            || part.chars().any(|c| c < ' ' || "<>\"|?*".contains(c))
            || ["CON", "PRN", "AUX", "NUL"].contains(&device.as_str())
            || ((device.starts_with("COM") || device.starts_with("LPT"))
                && device.len() == 4
                && device.as_bytes()[3].is_ascii_digit())
        {
            return Err(bad());
        }
        path.push(part);
    }
    Ok(path)
}
fn safe_game_path(common: &Path, relative: &Path) -> Result<PathBuf, ScanError> {
    let mut path = common.to_path_buf();
    // Check common itself and every component so a manifest cannot use an
    // existing junction to escape the library before walking starts.
    for ancestor in common.ancestors() {
        if reparse(&fs::symlink_metadata(ancestor).map_err(|e| ScanError::Source(e.to_string()))?) {
            return Err(ScanError::Source(
                "Steam library contains a reparse point".into(),
            ));
        }
    }
    for part in relative.components() {
        path.push(part);
        let meta = fs::symlink_metadata(&path).map_err(|e| ScanError::Source(e.to_string()))?;
        if reparse(&meta) || !meta.is_dir() {
            return Err(ScanError::Source(
                "Steam installdir is not an ordinary directory".into(),
            ));
        }
    }
    Ok(path)
}
pub fn steam_exe_score(path: &str, name: &str, size: u64) -> u64 {
    let stem = slug(&exe_stem_display(path));
    let name = slug(name);
    u64::from(stem.contains("shipping")) * 60
        + u64::from(!name.is_empty() && (name.contains(&stem) || stem.contains(&name))) * 70
        + (size / 1048576).min(40)
}
pub fn scan_steam(
    libraries: &[PathBuf],
    ctx: &mut ScanContext,
) -> Result<Vec<AppEntry>, ScanError> {
    let mut apps = Vec::new();
    let mut seen = BTreeSet::new();
    for lib in libraries {
        ctx.check()?;
        if !lib.is_absolute() {
            ctx.warn("Steam", "library root is not absolute");
            continue;
        }
        if !seen.insert(normalize_windows_path(&lib.to_string_lossy())) {
            continue;
        }
        let dir = lib.join("steamapps");
        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            Err(e) => {
                ctx.warn("Steam", format!("{}: {e}", dir.display()));
                continue;
            }
        };
        for entry in entries {
            ctx.check()?;
            let entry = match entry {
                Ok(e) => e,
                Err(e) => {
                    ctx.warn("Steam", e.to_string());
                    continue;
                }
            };
            let file = entry.path();
            let filename = entry.file_name().to_string_lossy().to_lowercase();
            if !filename.starts_with("appmanifest_") || !filename.ends_with(".acf") {
                continue;
            }
            let parsed = (|| {
                let meta =
                    fs::symlink_metadata(&file).map_err(|e| ScanError::Source(e.to_string()))?;
                if reparse(&meta) || meta.len() > 4 * 1024 * 1024 {
                    return Err(ScanError::Source("unsafe/oversize manifest".into()));
                }
                let text = read_vdf_file(&file, ctx)?;
                ctx.check()?;
                let parsed = parse_vdf(&text, &ctx.cancel)?;
                let items = match parsed
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("AppState"))
                {
                    Some((_, VdfValue::Object(items))) => items.as_slice(),
                    _ => parsed.as_slice(),
                };
                let name = vdf_text(items, "name")
                    .ok_or_else(|| ScanError::Source("missing name".into()))?;
                let lower = name.to_lowercase();
                if ["steamworks", "proton", "redistributable"]
                    .iter()
                    .any(|s| lower.contains(s))
                {
                    return Ok(None);
                }
                let relative = safe_steam_install_dir(
                    vdf_text(items, "installdir")
                        .ok_or_else(|| ScanError::Source("missing installdir".into()))?,
                )?;
                let root = safe_game_path(&dir.join("common"), &relative)?;
                let mut candidates = Vec::new();
                walk_file_layers(&root, 3, ctx, "Steam", |_depth, files, ctx| {
                    for path in files {
                        ctx.check()?;
                        let text = path.to_string_lossy();
                        if !is_exe(&text) || is_junk_exe(&text) {
                            continue;
                        }
                        let size = path.metadata().map(|m| m.len()).unwrap_or(0);
                        candidates.push((steam_exe_score(&text, name, size), path));
                    }
                    Ok(candidates.len() < 8)
                })?;
                candidates.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
                let Some((_, path)) = candidates.first() else {
                    return Ok(None);
                };
                let mut app = AppEntry::new(
                    name,
                    AppTarget::FilePath(path.to_string_lossy().into_owned()),
                );
                app.source = AppSource::Steam;
                app.publisher = "Steam".into();
                app.size_mb = vdf_text(items, "SizeOnDisk")
                    .and_then(|s| s.parse().ok())
                    .map(round_mb)
                    .unwrap_or(0.0);
                Ok(Some(app))
            })();
            match parsed {
                Ok(Some(app)) => apps.push(app),
                Ok(None) => {}
                Err(ScanError::Cancelled) => return Err(ScanError::Cancelled),
                Err(e) => ctx.warn("Steam", format!("{}: {e}", file.display())),
            }
        }
    }
    Ok(deduplicate_apps(apps).0)
}
