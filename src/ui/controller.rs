//! UI-independent transactional state. Native writes are reachable only in explicit LIVE mode.
use gpuroute::{
    domain::*,
    preferences::*,
    scanner::{ScanError, ScanResult, Tagged},
    settings::*,
};
use std::{
    collections::{BTreeSet, VecDeque},
    path::PathBuf,
};

/// Specific routing is useful only with multiple distinct, addressable physical GPUs.
/// Do not normalize existing saved preferences when choices become unavailable.
pub fn specific_gpus(gpus: &[GpuAdapter]) -> Vec<&GpuAdapter> {
    let mut seen = BTreeSet::new();
    let choices: Vec<_> = gpus
        .iter()
        .filter(|gpu| {
            let name = gpu.name.to_ascii_lowercase();
            is_full_adapter_id(&gpu.adapter_id)
                && !["software", "virtual", "remote"].contains(&gpu.role.as_str())
                && ![
                    "basic display",
                    "basic render",
                    "indirect",
                    "virtual",
                    "software",
                    "remote display",
                ]
                .iter()
                .any(|kind| name.contains(kind))
                && seen.insert(gpu.adapter_id.to_ascii_uppercase())
        })
        .collect();
    if choices.len() > 1 {
        choices
    } else {
        Vec::new()
    }
}

#[derive(Clone)]
pub enum BatchAction {
    Assign(PreferenceMode),
    Delete,
}
pub struct Batch {
    pending: VecDeque<usize>,
    action: BatchAction,
    removed: BTreeSet<usize>,
    pub total: usize,
    pub completed: usize,
    pub failed: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Preview,
    ReadOnly,
    Live,
}
impl Mode {
    pub fn writable(self) -> bool {
        self != Self::ReadOnly
    }
}

pub enum Store {
    Mock {
        memory: MemoryStore,
        fail: bool,
        denied: BTreeSet<AppIdentity>,
    },
    Native(gpuroute::windows::registry::NativePreferenceStore),
}
impl Store {
    pub fn new(mode: Mode) -> Self {
        use gpuroute::windows::registry::NativePreferenceStore;
        match mode {
            Mode::Preview => Self::Mock {
                memory: MemoryStore::default(),
                fail: false,
                denied: BTreeSet::new(),
            },
            Mode::ReadOnly => Self::Native(NativePreferenceStore::read_only()),
            Mode::Live => Self::Native(NativePreferenceStore::live_writable()),
        }
    }
    fn check(&self, t: &AppTarget) -> Result<(), StoreError> {
        if matches!(self, Self::Mock { fail: true, .. })
            || matches!(self,Self::Mock{denied,..} if denied.contains(&t.identity()))
        {
            Err(StoreError::new("mock I/O", "injected denial"))
        } else {
            Ok(())
        }
    }
}
impl PreferenceStore for Store {
    fn enumerate(&self) -> Result<Vec<(AppTarget, String)>, StoreError> {
        match self {
            Self::Mock { memory, .. } => memory.enumerate(),
            Self::Native(s) => s.enumerate(),
        }
    }
    fn read(&self, t: &AppTarget) -> Result<Option<String>, StoreError> {
        match self {
            Self::Mock { memory, .. } => memory.read(t),
            Self::Native(s) => s.read(t),
        }
    }
    fn write(&mut self, t: &AppTarget, v: &str) -> Result<(), StoreError> {
        self.check(t)?;
        match self {
            Self::Mock { memory, .. } => memory.write(t, v),
            Self::Native(s) => s.write(t, v),
        }
    }
    fn delete(&mut self, t: &AppTarget) -> Result<(), StoreError> {
        self.check(t)?;
        match self {
            Self::Mock { memory, .. } => memory.delete(t),
            Self::Native(s) => s.delete(t),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    All,
    Assigned,
    Unassigned,
}

pub struct Controller {
    pub mode: Mode,
    pub apps: Vec<AppEntry>,
    pub gpus: Vec<GpuAdapter>,
    pub visible: Vec<usize>,
    pub selected: BTreeSet<AppIdentity>,
    pub anchor: Option<AppIdentity>,
    pub focused: Option<AppIdentity>,
    pub search: String,
    pub filter: Filter,
    pub service: PreferenceService<Store>,
    pub settings: AppSettings,
    pub config: Option<ConfigService>,
    pub config_failure: bool,
    pub error: Option<String>,
    pub warnings: Vec<String>,
    pub operation_warnings: Vec<String>,
    pub job_id: u64,
    pub busy: bool,
    pub cancelled: bool,
    pub closing: bool,
    pub folders: Vec<PathBuf>,
    pub filter_ms: f64,
    pub batch: Option<Batch>,
    #[cfg(test)]
    pub filter_count: usize,
}
impl Controller {
    pub fn new(mode: Mode, settings: AppSettings, config: Option<ConfigService>) -> Self {
        Self {
            mode,
            apps: vec![],
            gpus: vec![],
            visible: vec![],
            selected: BTreeSet::new(),
            anchor: None,
            focused: None,
            search: String::new(),
            filter: Filter::All,
            service: PreferenceService::new(Store::new(mode)),
            settings,
            config,
            config_failure: false,
            error: None,
            warnings: vec![],
            operation_warnings: vec![],
            job_id: 0,
            busy: false,
            cancelled: false,
            closing: false,
            folders: vec![],
            filter_ms: 0.0,
            batch: None,
            #[cfg(test)]
            filter_count: 0,
        }
    }
    pub fn refilter(&mut self) {
        #[cfg(test)]
        {
            self.filter_count += 1;
        }
        let started = std::time::Instant::now();
        let query = normalize_search(&self.search);
        self.visible = self
            .apps
            .iter()
            .enumerate()
            .filter_map(|(i, a)| {
                let assigned = a.is_assigned();
                let filter = match self.filter {
                    Filter::All => true,
                    Filter::Assigned => assigned,
                    Filter::Unassigned => !assigned,
                };
                (filter
                    && (!self.settings.only_apps || !a.is_background_component())
                    && (query.is_empty()
                        || normalize_search(&a.name).contains(&query)
                        || normalize_search(&a.publisher).contains(&query)
                        || normalize_search(a.target.storage_name()).contains(&query)))
                .then_some(i)
            })
            .collect();
        self.filter_ms = started.elapsed().as_secs_f64() * 1000.0;
        // Also covers a rescan changing an entry's classification while the
        // switch stays enabled: hidden selections must not become bulk targets.
        if self.settings.only_apps {
            let hidden: BTreeSet<_> = self
                .apps
                .iter()
                .filter(|a| a.is_background_component())
                .map(|a| a.target.identity())
                .collect();
            self.selected.retain(|key| !hidden.contains(key));
            if self
                .focused
                .as_ref()
                .is_some_and(|key| hidden.contains(key))
            {
                self.focused = None;
            }
            if self.anchor.as_ref().is_some_and(|key| hidden.contains(key)) {
                self.anchor = None;
            }
        }
    }
    pub fn set_only_apps(&mut self, enabled: bool) -> bool {
        if self.busy || self.closing || self.settings.only_apps == enabled {
            return false;
        }
        let mut candidate = self.settings.clone();
        candidate.only_apps = enabled;
        if !self.save_settings(candidate) {
            return false;
        }
        self.refilter();
        true
    }
    pub fn display_counts(&self) -> [usize; 4] {
        let mut counts = [0; 4];
        for app in self
            .apps
            .iter()
            .filter(|a| !self.settings.only_apps || !a.is_background_component())
        {
            counts[0] += 1;
            match app.preference.mode {
                PreferenceMode::HighPerformance => counts[1] += 1,
                PreferenceMode::PowerSaving => counts[2] += 1,
                PreferenceMode::Specific(_) => counts[3] += 1,
                _ => {}
            }
        }
        counts
    }
    pub fn begin(&mut self) -> Option<u64> {
        if self.busy || self.closing {
            return None;
        }
        self.job_id += 1;
        self.busy = true;
        self.cancelled = false;
        self.error = None;
        self.warnings.clear();
        Some(self.job_id)
    }
    pub fn complete(&mut self, event: Tagged<Result<ScanResult, ScanError>>) {
        let Some(result) = event.for_job(self.job_id) else {
            return;
        };
        self.busy = false;
        if self.cancelled || self.closing {
            return;
        }
        match result {
            Ok(result) => {
                if self.mode == Mode::Preview {
                    let Store::Mock { memory, .. } = &mut self.service.store else {
                        self.error = Some("Preview mode requires isolated memory storage".into());
                        return;
                    };
                    for app in &result.apps {
                        if !app.preference.raw.is_empty() {
                            if let Err(error) = memory.write(&app.target, &app.preference.raw) {
                                self.error = Some(error.to_string());
                                return;
                            }
                        }
                    }
                }
                self.apps = result.apps;
                self.warnings = result
                    .warnings
                    .into_iter()
                    .map(|w| format!("{}: {}", w.source, w.message))
                    .collect();
                if result.omitted_warnings > 0 {
                    self.warnings.push(format!(
                        "{} additional warnings omitted",
                        result.omitted_warnings
                    ));
                }
                let identities: BTreeSet<_> =
                    self.apps.iter().map(|a| a.target.identity()).collect();
                self.selected.retain(|key| identities.contains(key));
                if self
                    .focused
                    .as_ref()
                    .is_some_and(|key| !identities.contains(key))
                {
                    self.focused = None;
                }
                self.refilter();
            }
            Err(ScanError::Cancelled) => {}
            Err(error) => {
                self.error = Some(format!("Scan failed / 扫描失败: {error}. F5 retries."))
            }
        }
    }
    pub fn preview_snapshot(&self) -> Vec<(AppTarget, String)> {
        self.apps
            .iter()
            .filter_map(|app| {
                self.service
                    .store
                    .read(&app.target)
                    .ok()
                    .flatten()
                    .map(|value| (app.target.clone(), value))
            })
            .collect()
    }
    fn can_write(&mut self) -> bool {
        if self.busy || self.closing {
            return false;
        }
        if !self.mode.writable() {
            self.error = Some("Read-only mode rejects writes / 只读模式禁止写入".into());
            return false;
        }
        true
    }
    pub fn assign(&mut self, key: &AppIdentity, mode: PreferenceMode) {
        if self.busy || self.closing {
            return;
        }
        self.start_batch(std::slice::from_ref(key), BatchAction::Assign(mode));
        self.step_batch(1);
    }
    pub fn delete(&mut self, key: &AppIdentity) {
        if self.busy || self.closing {
            return;
        }
        self.start_batch(std::slice::from_ref(key), BatchAction::Delete);
        self.step_batch(1);
    }
    pub fn start_batch(&mut self, keys: &[AppIdentity], action: BatchAction) {
        if !self.can_write() {
            return;
        }
        // Snapshot indexes once, in model order. A single action need not clone
        // a 5000-entry identity map (including long paths) just to find one row.
        let pending: VecDeque<_> = if let [key] = keys {
            self.apps
                .iter()
                .position(|a| a.target.identity() == *key)
                .into_iter()
                .collect()
        } else {
            let identities: BTreeSet<_> = keys.iter().collect();
            self.apps
                .iter()
                .enumerate()
                .filter_map(|(i, a)| identities.contains(&a.target.identity()).then_some(i))
                .collect()
        };
        let total = pending.len();
        self.busy = true;
        self.cancelled = false;
        self.error = None;
        self.operation_warnings.clear();
        self.batch = Some(Batch {
            pending,
            action,
            removed: BTreeSet::new(),
            total,
            completed: 0,
            failed: 0,
        });
    }
    /// Bounded scheduling, not preemption of a synchronous OS call. The native UI
    /// uses one record per frame; cancellation prevents all subsequent records.
    pub fn step_batch(&mut self, limit: usize) {
        let Some(mut batch) = self.batch.take() else {
            return;
        };
        for _ in 0..limit {
            if self.cancelled || self.closing {
                break;
            }
            let Some(i) = batch.pending.pop_front() else {
                break;
            };
            let app = &mut self.apps[i];
            let result = match &batch.action {
                BatchAction::Assign(mode) => self.service.assign(app, mode.clone()),
                BatchAction::Delete => self.service.delete_entry(app),
            };
            batch.completed += 1;
            match result {
                Err(error) => {
                    batch.failed += 1;
                    if self.operation_warnings.len() < 256 {
                        self.operation_warnings
                            .push(format!("{}: {error}", app.target.storage_name()));
                    }
                }
                Ok(())
                    if matches!(batch.action, BatchAction::Delete)
                        && matches!(
                            app.source,
                            AppSource::GraphicsPreference | AppSource::Store | AppSource::Other(_)
                        ) =>
                {
                    batch.removed.insert(i);
                    self.selected.remove(&app.target.identity());
                }
                Ok(()) => {}
            }
        }
        if batch.pending.is_empty() || self.cancelled || self.closing {
            let mut i = 0;
            self.apps.retain(|_| {
                let keep = !batch.removed.contains(&i);
                i += 1;
                keep
            });
            if batch.failed > 0 {
                self.error = Some(format!(
                    "Batch: {} completed, {} failed",
                    batch.completed, batch.failed
                ));
            }
            self.busy = false;
            self.refilter();
        } else {
            self.batch = Some(batch);
        }
    }
    pub fn cleanup(&mut self, classify: impl FnMut(&AppTarget) -> PathAccess) {
        if !self.can_write() {
            return;
        }
        // Never feed discovered executables to bulk record cleanup. Only the scanner's
        // confirmed-missing preference records are candidates, rechecked by the service.
        let mut candidates = Vec::new();
        let mut remaining = Vec::new();
        for app in std::mem::take(&mut self.apps) {
            if matches!(&app.source,AppSource::Other(s) if s=="已失效") {
                candidates.push(app)
            } else {
                remaining.push(app)
            }
        }
        let report = self.service.cleanup_missing(&mut candidates, classify);
        remaining.extend(candidates);
        self.apps = remaining;
        self.operation_warnings = report
            .failed
            .iter()
            .take(256)
            .map(|(t, e)| format!("{}: {e}", t.storage_name()))
            .collect();
        if !report.failed.is_empty() {
            self.error = Some(format!(
                "Cleanup: {} removed, {} failed / 清理部分失败",
                report.deleted.len(),
                report.failed.len()
            ))
        } else {
            self.error = None;
        }
        let keys: BTreeSet<_> = self.apps.iter().map(|a| a.target.identity()).collect();
        self.selected.retain(|k| keys.contains(k));
        self.refilter();
    }
    pub fn save_settings(&mut self, candidate: AppSettings) -> bool {
        let result = if self.config_failure {
            Err(std::io::Error::other("injected configuration denial"))
        } else if let Some(config) = &mut self.config {
            config.save(&candidate)
        } else {
            Ok(())
        };
        match result {
            Ok(()) => {
                self.settings = self
                    .config
                    .as_ref()
                    .map(|config| config.settings().clone())
                    .unwrap_or(candidate);
                true
            }
            Err(e) => {
                self.error = Some(format!("Settings unchanged / 设置未更改: {e}"));
                false
            }
        }
    }
    pub fn select(&mut self, row: usize, ctrl: bool, shift: bool) {
        let Some(&index) = self.visible.get(row) else {
            return;
        };
        let key = self.apps[index].target.identity();
        self.focused = Some(key.clone());
        if shift {
            let first = self
                .anchor
                .as_ref()
                .and_then(|a| {
                    self.visible
                        .iter()
                        .position(|&i| self.apps[i].target.identity() == *a)
                })
                .unwrap_or(row);
            if !ctrl {
                self.selected.clear()
            }
            for r in first.min(row)..=first.max(row) {
                self.selected
                    .insert(self.apps[self.visible[r]].target.identity());
            }
        } else if ctrl {
            if !self.selected.remove(&key) {
                self.selected.insert(key.clone());
            }
            self.anchor = Some(key)
        } else {
            self.selected.clear();
            self.selected.insert(key.clone());
            self.anchor = Some(key)
        }
    }
    pub fn navigate(&mut self, delta: isize, shift: bool) -> Option<usize> {
        if self.visible.is_empty() {
            return None;
        }
        let old = self.focused.as_ref().and_then(|a| {
            self.visible
                .iter()
                .position(|&i| self.apps[i].target.identity() == *a)
        });
        let next = old
            .map(|i| i.saturating_add_signed(delta).min(self.visible.len() - 1))
            .unwrap_or(0);
        self.select(next, false, shift);
        Some(next)
    }
    pub fn options(&self) -> Vec<(String, PreferenceMode)> {
        let mut options = vec![
            ("系统默认 / System default".into(), PreferenceMode::Default),
            ("节能 / Power saving".into(), PreferenceMode::PowerSaving),
            (
                "高性能 / High performance".into(),
                PreferenceMode::HighPerformance,
            ),
        ];
        options.extend(specific_gpus(&self.gpus).into_iter().map(|g| {
            (
                g.name.clone(),
                PreferenceMode::Specific(g.adapter_id.clone()),
            )
        }));
        options
    }
    pub fn mode_label(&self, mode: &PreferenceMode, zh: bool) -> String {
        match mode {
            PreferenceMode::Default => if zh { "系统默认" } else { "System default" }.into(),
            PreferenceMode::HighPerformance => {
                if zh { "高性能" } else { "High performance" }.into()
            }
            PreferenceMode::PowerSaving => if zh { "节能" } else { "Power saving" }.into(),
            PreferenceMode::Specific(id) => self
                .gpus
                .iter()
                .find(|g| g.adapter_id.eq_ignore_ascii_case(id))
                .map(|g| g.name.clone())
                .unwrap_or_else(|| {
                    format!(
                        "{}: {id}",
                        if zh {
                            "不可用显卡"
                        } else {
                            "Unavailable GPU"
                        }
                    )
                }),
        }
    }
}

fn normalize_search(value: &str) -> String {
    value.chars().flat_map(char::to_lowercase).collect()
}

pub fn demo_rows(count: usize, malformed: bool) -> Vec<AppEntry> {
    (0..count)
        .map(|i| {
            let name = match i % 4 {
                0 => "星际探索",
                1 => "视频剪辑工作室",
                2 => "设计工具",
                _ => "Application",
            };
            let path = if i % 17 == 0 {
                format!(
                    r"C:\Preview\{}\应用 {i}\program.exe",
                    "Long path segment ".repeat(18)
                )
            } else {
                format!(r"C:\Preview\应用 {i}\program.exe")
            };
            let mut app = AppEntry::new(format!("{i:05} · {name}"), AppTarget::FilePath(path));
            app.publisher = "Preview publisher".into();
            app.version = env!("CARGO_PKG_VERSION").into();
            app.size_mb = (i % 3000) as f64;
            app.is_running = i % 13 == 0;
            app.preference = Preference::parse(match i % 5 {
                1 => "GpuPreference=2;AutoHDR=1;",
                2 => "GpuPreference=1;",
                3 if malformed => {
                    "SpecificAdapter=legacy-missing;GpuPreference=1073741824;Future=preserved;"
                }
                3 => {
                    "SpecificAdapter=10DE&0002&00000002;GpuPreference=1073741824;Future=preserved;"
                }
                _ => "",
            });
            app
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_only_toggle_is_reversible_and_never_changes_preference_records() {
        let mut c = controller();
        let mut host = AppEntry::new(
            "Host",
            AppTarget::FilePath(r"C:\Windows\System32\svchost.exe".into()),
        );
        host.source = AppSource::GraphicsPreference;
        host.preference = Preference::parse("GpuPreference=2;Future=keep;");
        c.service
            .store
            .write(&host.target, &host.preference.raw)
            .unwrap();
        let key = host.target.identity();
        c.apps.push(host);
        c.selected.insert(key.clone());
        c.focused = Some(key.clone());
        c.anchor = Some(key.clone());
        c.refilter();
        let apps = c.apps.clone();
        let stored = c.service.store.enumerate().unwrap();
        assert!(c.set_only_apps(true));
        assert_eq!(c.visible.len(), apps.len() - 1);
        assert_eq!(c.display_counts()[0], apps.len() - 1);
        assert!(!c.selected.contains(&key));
        assert!(c.focused.is_none() && c.anchor.is_none());
        c.search = "svchost".into();
        c.refilter();
        assert!(c.visible.is_empty());
        assert!(c.set_only_apps(false));
        assert_eq!(c.visible.len(), 1);
        c.filter = Filter::Unassigned;
        c.refilter();
        assert!(c.visible.is_empty());
        c.filter = Filter::Assigned;
        c.refilter();
        assert_eq!(c.visible.len(), 1);
        assert_eq!(c.apps, apps);
        assert_eq!(c.service.store.enumerate().unwrap(), stored);
    }

    #[test]
    fn apps_only_failed_save_keeps_visibility_selection_and_setting() {
        let mut c = controller();
        c.select(0, false, false);
        let visible = c.visible.clone();
        let selected = c.selected.clone();
        c.config_failure = true;
        assert!(!c.set_only_apps(true));
        assert!(!c.settings.only_apps);
        assert_eq!(c.visible, visible);
        assert_eq!(c.selected, selected);
        assert!(c.error.is_some());
    }
    fn gpu(id: &str, role: &str) -> GpuAdapter {
        GpuAdapter {
            name: format!("GPU {id}"),
            adapter_id: id.into(),
            vendor: "Test".into(),
            role: role.into(),
            vram_mb: 4096,
            driver_version: String::new(),
            pnp_device_id: String::new(),
        }
    }
    #[test]
    fn refinement_single_gpu_offers_only_three_modes_without_rewriting_history() {
        let mut c = controller();
        let before = c.apps.clone();
        assert!(before
            .iter()
            .any(|app| matches!(app.preference.mode, PreferenceMode::Specific(_))));
        for gpus in [
            vec![],
            vec![gpu("10DE&0002&00000002", "discrete")],
            vec![
                gpu("10DE&0002&00000002", "discrete"),
                gpu("10de&0002&00000002", "discrete"),
            ],
            vec![
                gpu("10DE&0002&00000002", "discrete"),
                gpu("1414&008C&00000000", "software"),
            ],
            vec![
                gpu("10DE&0002&00000002", "discrete"),
                gpu("8086&1234", "integrated"),
            ],
        ] {
            c.gpus = gpus;
            let modes: Vec<_> = c.options().into_iter().map(|(_, mode)| mode).collect();
            assert_eq!(
                modes,
                vec![
                    PreferenceMode::Default,
                    PreferenceMode::PowerSaving,
                    PreferenceMode::HighPerformance
                ]
            );
            assert_eq!(
                c.apps, before,
                "drawing choices must not normalize saved preferences"
            );
        }
        c.gpus = vec![
            gpu("10DE&0002&00000002", "discrete"),
            gpu("8086&0001&00000001", "integrated"),
        ];
        assert_eq!(c.options().len(), 5);
    }
    #[test]
    fn refinement_software_names_and_duplicate_ids_cannot_enable_specific_routing() {
        let hardware = gpu("10DE&0002&00000002", "discrete");
        for name in [
            "Microsoft Basic Render Driver",
            "Virtual Adapter",
            "Indirect Display",
            "Remote Display Adapter",
            "Software Renderer",
        ] {
            let mut software = gpu("1414&008C&00000000", "unknown");
            software.name = name.into();
            assert!(specific_gpus(&[hardware.clone(), software]).is_empty());
        }
        let second = gpu("8086&0001&00000001", "integrated");
        let gpus = [hardware.clone(), hardware, second];
        assert_eq!(specific_gpus(&gpus).len(), 2);
    }
    fn controller() -> Controller {
        let mut c = Controller::new(Mode::Preview, AppSettings::default(), None);
        c.apps = demo_rows(100, true);
        for a in &c.apps {
            if !a.preference.raw.is_empty() {
                c.service.store.write(&a.target, &a.preference.raw).unwrap();
            }
        }
        c.refilter();
        c
    }
    #[test]
    fn five_thousand_mixed_batch_filters_once_preserves_denials_and_cancellation_owner() {
        let mut c = controller();
        c.apps = demo_rows(5000, true);
        c.refilter();
        let keys: Vec<_> = c.apps.iter().map(|a| a.target.identity()).collect();
        let denied = keys[400].clone();
        let before = c.apps[400].clone();
        if let Store::Mock { denied: set, .. } = &mut c.service.store {
            set.insert(denied);
        }
        let filters = c.filter_count;
        c.start_batch(&keys, BatchAction::Assign(PreferenceMode::PowerSaving));
        c.step_batch(32);
        assert!(c.busy);
        assert_eq!(c.batch.as_ref().unwrap().completed, 32);
        // A second owner cannot replace a running batch or start a scan.
        c.start_batch(&keys[100..200], BatchAction::Delete);
        assert!(c.begin().is_none());
        while c.batch.is_some() {
            c.step_batch(32);
        }
        assert_eq!(c.filter_count, filters + 1);
        assert_eq!(c.apps[400], before);
        assert_eq!(c.operation_warnings.len(), 1);
        assert!(c.error.is_some());
        assert_eq!(
            c.apps
                .iter()
                .filter(|a| a.preference.mode == PreferenceMode::PowerSaving)
                .count(),
            4999
        );
        let snapshot = c.apps.clone();
        let filters = c.filter_count;
        c.start_batch(&keys, BatchAction::Assign(PreferenceMode::HighPerformance));
        c.step_batch(1);
        c.cancelled = true;
        c.step_batch(1);
        assert!(!c.busy);
        assert!(c.batch.is_none());
        assert_eq!(c.filter_count, filters + 1);
        assert_eq!(&c.apps[1..], &snapshot[1..]);
    }
    #[test]
    fn five_thousand_delete_batch_preserves_failed_records_and_refilters_once() {
        let mut c = controller();
        c.apps = demo_rows(5000, true);
        for app in &mut c.apps {
            app.source = AppSource::GraphicsPreference;
        }
        let keys: Vec<_> = c.apps.iter().map(|a| a.target.identity()).collect();
        c.selected = keys.iter().cloned().collect();
        let failed = c.apps[100].clone();
        if let Store::Mock { denied, .. } = &mut c.service.store {
            denied.insert(keys[100].clone());
        }
        let filters = c.filter_count;
        c.start_batch(&keys, BatchAction::Delete);
        while c.batch.is_some() {
            c.step_batch(32);
        }
        assert_eq!(c.apps, vec![failed]);
        assert_eq!(c.filter_count, filters + 1);
        assert_eq!(c.selected, [keys[100].clone()].into_iter().collect());
        assert_eq!(c.operation_warnings.len(), 1);
    }
    #[test]
    fn stale_cancel_error_preserve_apps() {
        let mut c = controller();
        let old = c.apps.clone();
        c.begin();
        c.complete(Tagged {
            job_id: 0,
            value: Err(ScanError::Panic),
        });
        assert!(c.busy);
        c.complete(Tagged {
            job_id: 1,
            value: Err(ScanError::Panic),
        });
        assert_eq!(c.apps, old);
        assert!(c.error.is_some());
        c.begin();
        c.cancelled = true;
        c.complete(Tagged {
            job_id: 2,
            value: Ok(ScanResult {
                apps: vec![],
                warnings: vec![],
                omitted_warnings: 0,
                duplicates_removed: 0,
            }),
        });
        assert_eq!(c.apps, old);
    }
    #[test]
    fn write_and_setting_failure_rollback() {
        let mut c = controller();
        let key = c.apps[1].target.identity();
        let before = c.apps[1].clone();
        if let Store::Mock { fail, .. } = &mut c.service.store {
            *fail = true
        }
        c.assign(&key, PreferenceMode::PowerSaving);
        assert_eq!(c.apps[1], before);
        c.delete(&key);
        assert_eq!(c.apps[1], before);
        let old = c.settings.clone();
        let mut candidate = old.clone();
        candidate.theme = "light".into();
        c.config_failure = true;
        assert!(!c.save_settings(candidate));
        assert_eq!(c.settings, old);
    }
    #[test]
    fn filter_selection_unknown_and_no_flag_resurrection() {
        let mut c = controller();
        let key = c.apps[1].target.identity();
        c.selected.insert(key.clone());
        c.filter = Filter::Assigned;
        c.refilter();
        let before = c.visible.len();
        c.assign(&key, PreferenceMode::Default);
        assert_eq!(c.visible.len(), before - 1);
        assert!(c.selected.contains(&key));
        assert_eq!(c.apps[1].preference.extra_flags["AutoHDR"], "1");
        c.delete(&key);
        c.assign(&key, PreferenceMode::PowerSaving);
        assert!(c.apps[1].preference.extra_flags.is_empty());
        assert!(c
            .mode_label(&c.apps[3].preference.mode, false)
            .contains("Unavailable"));
    }
    #[test]
    fn keyboard_search_and_range_selection() {
        let mut c = controller();
        c.search = "设计工具".into();
        c.refilter();
        assert_eq!(c.visible.len(), 25);
        assert_eq!(c.navigate(1, false), Some(0));
        c.navigate(1, true);
        assert_eq!(c.selected.len(), 2);
        c.navigate(1, true);
        assert_eq!(c.selected.len(), 3);
        c.select(3, true, false);
        assert_eq!(c.selected.len(), 4);
        assert_eq!(c.apps.len(), 100);
    }
    #[test]
    fn readonly_rejects_before_service_and_busy_disables() {
        let mut c = controller();
        let before = c.apps.clone();
        c.mode = Mode::ReadOnly;
        c.assign(
            &before[0].target.identity(),
            PreferenceMode::HighPerformance,
        );
        assert_eq!(c.apps, before);
        c.mode = Mode::Preview;
        c.busy = true;
        c.delete(&before[1].target.identity());
        assert_eq!(c.apps, before);
    }
    #[test]
    fn cleanup_mixed_failures_rechecks_only_confirmed_missing_candidates() {
        let mut c = controller();
        let before = c.apps[1].clone();
        for i in [0, 1, 2] {
            c.apps[i].source = AppSource::Other("已失效".into());
        }
        if let Store::Mock { denied, .. } = &mut c.service.store {
            denied.insert(before.target.identity());
        }
        let mut checked = 0;
        c.cleanup(|_| {
            checked += 1;
            PathAccess::MissingOnAccessibleVolume
        });
        assert_eq!(checked, 3);
        assert_eq!(c.apps.len(), 98);
        let failed = c
            .apps
            .iter()
            .find(|a| a.target.identity() == before.target.identity())
            .unwrap();
        assert_eq!(failed.preference, before.preference);
        assert_eq!(c.operation_warnings.len(), 1);
        assert!(c.error.is_some());
    }
    #[test]
    fn successful_settings_keep_apps_selection_and_literal_unknown_objects() {
        let mut c = controller();
        let key = c.apps[1].target.identity();
        c.selected.insert(key.clone());
        let old = c.apps.clone();
        let bytes =
            br#"{"future":{"$serde_json::private::Number":"123"},"n":18446744073709551617}"#;
        let (mut candidate, _) =
            AppSettings::from_json(parse_json_preserving_objects(bytes).unwrap());
        candidate.ui_scale = 125;
        candidate.font_size = 18;
        candidate.theme = "light".into();
        candidate.ui_animation = "off".into();
        assert!(c.save_settings(candidate));
        assert_eq!(c.apps, old);
        assert!(c.selected.contains(&key));
        assert_eq!(c.settings.ui_scale, 125);
        assert!(c.settings.unknown_fields["future"].is_object());
        let roundtrip =
            parse_json_preserving_objects(&serde_json::to_vec(&c.settings.to_json()).unwrap())
                .unwrap();
        assert_eq!(roundtrip["n"].to_string(), "18446744073709551617");
    }

    #[test]
    fn first_preview_scan_seeds_controller_store_before_assignments() {
        let mut c = Controller::new(Mode::Preview, AppSettings::default(), None);
        let mut app = AppEntry::new(
            "Preview app",
            AppTarget::FilePath(r"C:\Preview\app.exe".into()),
        );
        app.preference = Preference::parse("GpuPreference=2;AutoHDR=1;FutureFlag=keep;");
        let key = app.target.identity();
        c.begin();
        c.complete(Tagged {
            job_id: c.job_id,
            value: Ok(ScanResult {
                apps: vec![app],
                warnings: vec![],
                omitted_warnings: 0,
                duplicates_removed: 0,
            }),
        });

        c.assign(&key, PreferenceMode::HighPerformance);

        assert_eq!(c.apps[0].preference.mode, PreferenceMode::HighPerformance);
        assert_eq!(c.apps[0].preference.extra_flags["AutoHDR"], "1");
        assert_eq!(c.apps[0].preference.extra_flags["FutureFlag"], "keep");
    }

    #[test]
    fn preview_sync_never_writes_through_a_native_store() {
        let mut c = Controller::new(Mode::Preview, AppSettings::default(), None);
        c.service.store =
            Store::Native(gpuroute::windows::registry::NativePreferenceStore::read_only());
        let id = c.begin().unwrap();
        let mut app = AppEntry::new(
            "Preview app",
            AppTarget::FilePath(r"C:\Preview\app.exe".into()),
        );
        app.preference = Preference::parse("FutureFlag=keep;");

        c.complete(Tagged {
            job_id: id,
            value: Ok(ScanResult {
                apps: vec![app],
                warnings: vec![],
                omitted_warnings: 0,
                duplicates_removed: 0,
            }),
        });

        assert!(c.apps.is_empty());
        assert!(c
            .error
            .as_deref()
            .is_some_and(|e| e.contains("isolated memory")));
    }
}
