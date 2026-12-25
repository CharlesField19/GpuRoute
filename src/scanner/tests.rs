use super::*;
use crate::preferences::MemoryStore;
use std::sync::atomic::AtomicU64;
static NEXT: AtomicU64 = AtomicU64::new(0);
pub(crate) struct Temp(pub PathBuf);
impl Temp {
    pub(crate) fn new() -> Self {
        let path = std::env::temp_dir().join("opencode").join(format!(
            "gpuroute-scanner-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    pub(crate) fn file(&self, relative: &str) -> PathBuf {
        let path = self.0.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, []).unwrap();
        path
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
#[derive(Default)]
struct Fixture {
    fail: bool,
    panic: bool,
    cancel: bool,
    calls: usize,
}
impl DiscoverySources for Fixture {
    fn discover(
        &mut self,
        source: Source,
        ctx: &mut ScanContext,
    ) -> Result<Vec<AppEntry>, ScanError> {
        self.calls += 1;
        if self.panic {
            panic!("fixture worker panic");
        }
        if self.cancel {
            ctx.cancel.cancel();
            ctx.check()?;
        }
        if self.fail && source == Source::StartMenu {
            return Err(ScanError::Source("denied fixture source".into()));
        }
        if source == Source::Steam {
            ctx.warn("Steam", "one malformed sibling");
            return Ok(vec![AppEntry::new(
                "Game",
                AppTarget::FilePath(r"C:\Games\game.exe".into()),
            )]);
        }
        Ok(Vec::new())
    }
    fn running(&mut self, _: &mut ScanContext) -> Result<BTreeSet<AppIdentity>, ScanError> {
        Ok(BTreeSet::from([AppTarget::FilePath(
            "c:/games/GAME.exe".into(),
        )
        .identity()]))
    }
    fn classify(&self, target: &AppTarget) -> PathAccess {
        if matches!(target, AppTarget::ApplicationId(_)) {
            PathAccess::ApplicationId
        } else {
            PathAccess::Present
        }
    }
}
#[test]
fn baseline_filters_and_component_matching() {
    assert_eq!(exe_stem_display(r"C:\Apps\.exe"), ".exe");
    assert_eq!(exe_stem_display(r"C:\Apps\app."), "app.");
    let shortcuts = vec![("Launcher".into(), r"C:\Apps\AlphaBeta\Beta.exe".into())];
    assert_eq!(
        match_shortcut_target("Alpha", r"C:\Apps\Alpha", &shortcuts),
        None
    );
    assert_eq!(
        match_shortcut_target("Alpha", r"C:\Apps\AlphaBeta\", &shortcuts),
        Some(shortcuts[0].1.clone())
    );
    for (text, expected) in [
        (".NET\t\nRuntime 8", true),
        (".NETRuntime", false),
        ("Microsoft Visual C++", true),
        ("Paint.NET", false),
        ("Vulkan Runtime", true),
    ] {
        assert_eq!(is_runtime_package(text), expected, "{text}");
    }
    for text in [
        "unins001.exe",
        "subprocess.exe",
        "vc_redist.x64.exe",
        "MyUpdater.exe",
    ] {
        assert!(is_junk_exe(text));
    }
    assert!(!is_junk_exe("update.exe"));
    assert!(skip_shortcut("帮助"));
    assert!(skip_directory("Crashes"));
    assert!(!skip_directory_exact("Crashes"));
    let base = BTreeMap::from([
        ("DisplayName".into(), "Editor".into()),
        ("UninstallString".into(), "remove".into()),
    ]);
    assert!(uninstall_allowed("{guid}", &base));
    assert!(!uninstall_allowed("KB123456", &base));
    assert!(uninstall_allowed("KB12345", &base));
    for (key, value) in [
        ("DisplayName", ""),
        ("UninstallString", ""),
        ("SystemComponent", "1"),
        ("ParentKeyName", "parent"),
        ("ReleaseType", "HotFix"),
        ("DisplayName", ".NET Runtime"),
    ] {
        let mut fields = base.clone();
        fields.insert(key.into(), value.into());
        assert!(!uninstall_allowed("app", &fields));
    }
}

#[test]
fn unicode_regex_semantics_match_python_baseline() {
    assert!(is_runtime_package(".NET\u{1c}\u{1f}Runtime"));
    assert!(skip_shortcut("lıcenſe"));
    assert!(is_junk_exe("ınstall.exe"));
    // _exe_stem lowercases before the original regex: dotted capital I
    // expands to i + combining dot, which is not the literal word install.
    assert!(!is_junk_exe("İNSTALL.exe"));
    let fields = BTreeMap::from([
        ("DisplayName".into(), "Editor".into()),
        ("UninstallString".into(), "remove".into()),
    ]);
    for key in ["KB١٢٣٤٥٦", "KB𝟘𝟙𝟚𝟛𝟜𝟝", "KB123456", "KB123456\n"] {
        assert!(!uninstall_allowed(key, &fields), "{key}");
    }
    for key in ["KBⅣⅣⅣⅣⅣⅣ", "KB123456\n\n", "KB123456\r\n"] {
        assert!(uninstall_allowed(key, &fields), "{key}");
    }
}

#[test]
fn windows_environment_expansion_is_literal_and_nonrecursive() {
    let lookup = |key: &str| match key.to_lowercase().as_str() {
        "root" => Some(r"C:\应用".into()),
        "nested" => Some("%root%".into()),
        _ => None,
    };
    for (text, expected) in [
        (r"%ROOT%\app.exe", r"C:\应用\app.exe"),
        (r"${root}\app.exe", r"C:\应用\app.exe"),
        (r"$root\app.exe", r"C:\应用\app.exe"),
        ("%%root%%", "%root%"),
        ("$$root", "$root"),
        ("'%root%' $root", "'%root%' C:\\应用"),
        ("%nested%", "%root%"),
        (
            "%missing% ${missing} $missing",
            "%missing% ${missing} $missing",
        ),
        ("${root", "${root"),
        ("%root", "%root"),
    ] {
        assert_eq!(expand_windows_environment(text, lookup), expected, "{text}");
    }
}

struct Collision;
impl DiscoverySources for Collision {
    fn discover(
        &mut self,
        source: Source,
        _: &mut ScanContext,
    ) -> Result<Vec<AppEntry>, ScanError> {
        let mut app = AppEntry::new(
            format!("{source:?}"),
            AppTarget::FilePath(r"C:\same.exe".into()),
        );
        app.source = match source {
            Source::StartMenu => AppSource::Shortcut,
            Source::Registry => AppSource::Registry,
            Source::Steam => AppSource::Steam,
            Source::Folders => AppSource::Folder,
        };
        app.size_mb = if source == Source::Steam {
            99999.0
        } else {
            0.0
        };
        Ok(vec![app])
    }
    fn running(&mut self, _: &mut ScanContext) -> Result<BTreeSet<AppIdentity>, ScanError> {
        Ok(BTreeSet::new())
    }
    fn classify(&self, _: &AppTarget) -> PathAccess {
        PathAccess::Present
    }
}
#[test]
fn prior_registry_or_shortcut_wins_over_steam_and_folder_duplicate() {
    let result = scan(
        &mut Collision,
        &MemoryStore::default(),
        ScanContext::new(CancelToken::default()),
    )
    .unwrap();
    assert_eq!(result.apps.len(), 1);
    assert_eq!(result.apps[0].name, "Registry");
}
#[test]
fn source_failure_warnings_authoritative_overlay_and_running() {
    let mut store = MemoryStore::default();
    let target = AppTarget::FilePath("C:/GAMES/game.exe".into());
    store
        .write(&target, "Unknown=keep;GpuPreference=2;")
        .unwrap();
    store
        .write(
            &AppTarget::ApplicationId("Family_pkg!App".into()),
            "GpuPreference=1;",
        )
        .unwrap();
    let result = scan(
        &mut Fixture {
            fail: true,
            ..Default::default()
        },
        &store,
        ScanContext::new(CancelToken::default()),
    )
    .unwrap();
    assert_eq!(result.apps.len(), 2);
    let game = result.apps.iter().find(|a| a.name == "Game").unwrap();
    assert_eq!(game.target, target);
    assert!(game.is_running);
    assert_eq!(game.preference.extra_flags["Unknown"], "keep");
    assert_eq!(result.warnings.len(), 2);
    assert!(result.apps.iter().any(|a| a.source == AppSource::Store));
}
struct BrokenStore;
impl PreferenceStore for BrokenStore {
    fn enumerate(&self) -> Result<Vec<(AppTarget, String)>, StoreError> {
        Err(StoreError::new("enumerate", "denied"))
    }
    fn read(&self, _: &AppTarget) -> Result<Option<String>, StoreError> {
        unreachable!()
    }
    fn write(&mut self, _: &AppTarget, _: &str) -> Result<(), StoreError> {
        unreachable!()
    }
    fn delete(&mut self, _: &AppTarget) -> Result<(), StoreError> {
        unreachable!()
    }
}
#[test]
fn authoritative_failure_never_commits_partial_rows() {
    let result = scan(
        &mut Fixture::default(),
        &BrokenStore,
        ScanContext::new(CancelToken::default()),
    );
    assert!(matches!(result, Err(ScanError::Authoritative(_))));
}
struct AliasStore;
impl PreferenceStore for AliasStore {
    fn enumerate(&self) -> Result<Vec<(AppTarget, String)>, StoreError> {
        Ok(vec![
            (
                AppTarget::FilePath(r"C:\app.exe".into()),
                "GpuPreference=1;".into(),
            ),
            (
                AppTarget::FilePath("c:/app.exe".into()),
                "GpuPreference=2;".into(),
            ),
        ])
    }
    fn read(&self, _: &AppTarget) -> Result<Option<String>, StoreError> {
        unreachable!()
    }
    fn write(&mut self, _: &AppTarget, _: &str) -> Result<(), StoreError> {
        unreachable!()
    }
    fn delete(&mut self, _: &AppTarget) -> Result<(), StoreError> {
        unreachable!()
    }
}
#[test]
fn conflicting_authoritative_aliases_abort() {
    assert!(matches!(
        scan(
            &mut Fixture::default(),
            &AliasStore,
            ScanContext::new(CancelToken::default())
        ),
        Err(ScanError::Authoritative(_))
    ));
}
#[test]
fn cancellation_before_and_inside_sources_is_not_warning() {
    let token = CancelToken::default();
    token.cancel();
    let mut sources = Fixture::default();
    assert!(matches!(
        scan(
            &mut sources,
            &MemoryStore::default(),
            ScanContext::new(token)
        ),
        Err(ScanError::Cancelled)
    ));
    assert_eq!(sources.calls, 0);
    assert!(matches!(
        scan(
            &mut Fixture {
                cancel: true,
                ..Default::default()
            },
            &MemoryStore::default(),
            ScanContext::new(CancelToken::default())
        ),
        Err(ScanError::Cancelled)
    ));
}
#[test]
fn warning_memory_and_stale_events_are_bounded() {
    let mut ctx = ScanContext::new(CancelToken::default());
    for _ in 0..1000 {
        ctx.warn("fixture", "warning");
    }
    assert_eq!(ctx.warnings.len(), 256);
    assert_eq!(ctx.omitted, 744);
    assert_eq!(
        Tagged {
            job_id: 2,
            value: 4
        }
        .for_job(3),
        None
    );
    assert_eq!(
        Tagged {
            job_id: 3,
            value: 4
        }
        .for_job(3),
        Some(4)
    );
}
#[test]
fn worker_completion_panic_and_bounded_progress() {
    for (panic, id) in [(false, 21), (true, 22)] {
        let job = ScanJob::spawn(
            id,
            Box::new(Fixture {
                panic,
                ..Default::default()
            }),
            Box::new(MemoryStore::default()),
        )
        .unwrap();
        let result = job
            .completion
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        assert_eq!(result.job_id, id);
        if panic {
            assert!(matches!(result.value, Err(ScanError::Panic)));
        } else {
            assert_eq!(result.value.unwrap().apps.len(), 1);
        }
        for event in job.progress.try_iter() {
            assert_eq!(event.job_id, id);
        }
        job.join().unwrap();
    }
}
#[test]
fn missing_permission_offline_classification() {
    use io::ErrorKind::*;
    assert_eq!(
        classify_observation(Err(NotFound), Some(Ok(true))),
        PathAccess::MissingOnAccessibleVolume
    );
    assert_eq!(
        classify_observation(Err(NotFound), Some(Ok(false))),
        PathAccess::Offline
    );
    assert_eq!(
        classify_observation(Err(PermissionDenied), Some(Ok(true))),
        PathAccess::PermissionDenied
    );
    assert_eq!(
        classify_observation(Err(NotFound), Some(Err(PermissionDenied))),
        PathAccess::PermissionDenied
    );
    assert_eq!(
        classify_observation(Err(NotFound), None),
        PathAccess::Unknown
    );
    assert_eq!(
        classify_observation(Ok(false), Some(Ok(true))),
        PathAccess::Unknown
    );
    assert_eq!(
        classify_target(&AppTarget::ApplicationId("Family!App".into())),
        PathAccess::ApplicationId
    );
}
#[test]
fn portable_depth_filters_same_names_and_walk_cancellation() {
    let dir = Temp::new();
    dir.file("First/app.exe");
    dir.file("Second/app.exe");
    dir.file("First/deep/deeper/too-deep.exe");
    dir.file("plugins/plugin.exe");
    dir.file("setup.exe");
    let mut ctx = ScanContext::new(CancelToken::default());
    let apps = scan_folders(std::slice::from_ref(&dir.0), &mut ctx).unwrap();
    assert_eq!(apps.len(), 2);
    assert_ne!(apps[0].target.identity(), apps[1].target.identity());
    ctx.cancel.cancel();
    assert!(matches!(
        walk_files(&dir.0, 2, &mut ctx, "Folders"),
        Err(ScanError::Cancelled)
    ));
}
#[test]
fn escaped_vdf_malformed_and_windows_traversal() {
    let token = CancelToken::default();
    let paths = steam_library_paths(
        r#""libraryfolders" { "0" { "path" "D:\\Games\"quoted\"" } } // comment"#,
        &token,
    )
    .unwrap();
    assert_eq!(paths, vec![PathBuf::from("D:\\Games\"quoted\"")]);
    for text in [
        r#""key""#,
        r#""key" { "x" "y""#,
        r#""key" "unterminated"#,
        r#"} "x" "y""#,
    ] {
        assert!(parse_vdf(text, &token).is_err(), "{text}");
    }
    for relative in [
        "..",
        "../escape",
        r"..\escape",
        r"C:\escape",
        r"C:escape",
        r"\\server\share",
        r"\root",
        "/root",
        "Game/../escape",
        "Game//child",
        "Game.",
        "Game ",
        "NUL.exe",
        "Game:stream",
        "Game\0evil",
    ] {
        assert!(safe_steam_install_dir(relative).is_err(), "{relative}");
    }
    assert_eq!(
        safe_steam_install_dir(r"游戏\bin").unwrap(),
        PathBuf::from("游戏").join("bin")
    );
    assert!(
        steam_exe_score("Game-Win64-Shipping.exe", "Game", 0)
            > steam_exe_score("other.exe", "Game", 40 * 1048576)
    );
}
#[test]
fn malformed_manifest_does_not_hide_game_and_shipping_wins() {
    let dir = Temp::new();
    dir.file("steamapps/common/Game/other.exe");
    let chosen = dir.file("steamapps/common/Game/bin/Game-Win64-Shipping.exe");
    dir.file("steamapps/common/Game/redist/helper.exe");
    let good = dir.file("steamapps/appmanifest_2.acf");
    fs::write(
        good,
        r#""AppState" { "name" "Game" "installdir" "Game" "SizeOnDisk" "104857600" }"#,
    )
    .unwrap();
    let bad = dir.file("steamapps/appmanifest_1.acf");
    fs::write(bad, r#""name" {"#).unwrap();
    let traversal = dir.file("steamapps/appmanifest_3.acf");
    fs::write(traversal, r#""name" "Evil" "installdir" "..\\escape""#).unwrap();
    let mut ctx = ScanContext::new(CancelToken::default());
    let apps = scan_steam(std::slice::from_ref(&dir.0), &mut ctx).unwrap();
    assert_eq!(apps.len(), 1);
    assert_eq!(
        apps[0].target.identity(),
        AppTarget::FilePath(chosen.to_string_lossy().into_owned()).identity()
    );
    assert_eq!(apps[0].size_mb, 100.0);
    assert_eq!(ctx.warnings.len(), 2);
}
#[test]
fn no_reparse_recursion_on_windows() {
    #[cfg(windows)]
    {
        use std::os::windows::fs::symlink_dir;
        let dir = Temp::new();
        dir.file("outside/app.exe");
        let link = dir.0.join("root/link");
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        match symlink_dir(dir.0.join("outside"), &link) {
            Ok(()) => {
                let mut ctx = ScanContext::new(CancelToken::default());
                assert!(walk_files(&dir.0.join("root"), 2, &mut ctx, "Folders")
                    .unwrap()
                    .is_empty());
                assert!(safe_game_path(&dir.0.join("root"), Path::new("link")).is_err());
                fs::remove_dir(&link).unwrap();
            }
            Err(e) => {
                assert_eq!(
                    e.raw_os_error(),
                    Some(1314),
                    "unexpected symlink fixture error: {e}"
                );
                eprintln!("SKIP symlink creation: Windows privilege 1314; no native reparse fixture exercised");
            }
        }
    }
}
#[test]
fn cancellation_during_walk_is_fatal_and_not_a_warning() {
    let dir = Temp::new();
    for i in 0..20 {
        dir.file(&format!("dir{i}/app.exe"));
    }
    let mut ctx = ScanContext::new(CancelToken::default());
    ctx.cancel_after.set(5);
    assert!(matches!(
        walk_files(&dir.0, 2, &mut ctx, "Folders"),
        Err(ScanError::Cancelled)
    ));
    assert!(ctx.warnings().is_empty());
}

fn steam_fixture(dir: &Temp, size: u64) -> PathBuf {
    let root = dir.0.join("steamapps/common/Game");
    fs::create_dir_all(&root).unwrap();
    let manifest = dir.file("steamapps/appmanifest_1.acf");
    fs::write(
        manifest,
        format!(r#""AppState" {{ "name" "Game" "installdir" "Game" "SizeOnDisk" "{size}" }}"#),
    )
    .unwrap();
    root
}

#[test]
fn steam_eight_root_candidates_never_visit_deeper_directories() {
    let dir = Temp::new();
    let root = steam_fixture(&dir, 0);
    for i in 0..7 {
        dir.file(&format!("steamapps/common/Game/root{i}.exe"));
    }
    // Must inspect the entire current layer, including the eighth entry:
    // this alphabetically last root binary has the highest score.
    let winner = dir.file("steamapps/common/Game/z-Game-Win64-Shipping.exe");
    dir.file("steamapps/common/Game/deeper/Game-Win64-Shipping.exe");
    dir.file("steamapps/common/Game/deeper/deepest/ignored.exe");
    let mut ctx = ScanContext::new(CancelToken::default());
    let apps = scan_steam(std::slice::from_ref(&dir.0), &mut ctx).unwrap();
    assert_eq!(apps.len(), 1);
    assert_eq!(
        apps[0].target.identity(),
        AppTarget::FilePath(winner.to_string_lossy().into_owned()).identity()
    );
    // Instrumentation records actual directory-open attempts, not just selected
    // files. The old eager walk would record both deeper directories here.
    assert_eq!(ctx.visited_directories, vec![root]);
    assert!(ctx.warnings().is_empty());
}

#[test]
fn steam_cutoff_counts_valid_exes_and_finishes_each_layer() {
    let dir = Temp::new();
    let root = steam_fixture(&dir, 0);
    for i in 0..7 {
        dir.file(&format!("steamapps/common/Game/root{i}.exe"));
    }
    dir.file("steamapps/common/Game/setup.exe");
    dir.file("steamapps/common/Game/notes.txt");
    dir.file("steamapps/common/Game/a/a.exe");
    let winner = dir.file("steamapps/common/Game/b/Game-Win64-Shipping.exe");
    dir.file("steamapps/common/Game/b/deep/unvisited.exe");
    dir.file("steamapps/common/Game/redist/filtered.exe");
    let mut ctx = ScanContext::new(CancelToken::default());
    let apps = scan_steam(std::slice::from_ref(&dir.0), &mut ctx).unwrap();
    assert_eq!(
        apps[0].target.identity(),
        AppTarget::FilePath(winner.to_string_lossy().into_owned()).identity()
    );
    assert_eq!(
        ctx.visited_directories,
        vec![root.clone(), root.join("a"), root.join("b")]
    );
}

#[test]
fn steam_layer_walk_keeps_cancellation_and_sibling_warnings() {
    let dir = Temp::new();
    let root = steam_fixture(&dir, 0);
    dir.file("steamapps/common/Game/bin/Game.exe");
    let mut ctx = ScanContext::new(CancelToken::default());
    ctx.cancel_after.set(5);
    assert!(matches!(
        scan_steam(std::slice::from_ref(&dir.0), &mut ctx),
        Err(ScanError::Cancelled)
    ));
    // Remove a queued, empty sibling after layer zero; its subsequent metadata
    // failure must warn without hiding the other sibling's valid executable.
    let removed = root.join("a-removed");
    fs::create_dir(&removed).unwrap();
    let mut ctx = ScanContext::new(CancelToken::default());
    let mut files = Vec::new();
    walk_file_layers(&root, 3, &mut ctx, "Steam", |depth, layer, _| {
        if depth == 0 {
            fs::remove_dir(&removed).unwrap();
        }
        files.extend(layer);
        Ok(true)
    })
    .unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(ctx.warnings().len(), 1);
    assert!(ctx.warnings()[0].message.contains("a-removed"));

    let mut ctx = ScanContext::new(CancelToken::default());
    assert!(matches!(
        walk_file_layers(&root, 3, &mut ctx, "Steam", |_, _, ctx| {
            ctx.cancel.cancel();
            Ok(true)
        }),
        Err(ScanError::Cancelled)
    ));
    assert_eq!(ctx.visited_directories, vec![root]);
}

#[test]
fn steam_equal_scores_keep_existing_lexical_path_tie_break() {
    let dir = Temp::new();
    steam_fixture(&dir, 0);
    dir.file("steamapps/common/Game/zxx.exe");
    let winner = dir.file("steamapps/common/Game/a/qxx.exe");
    assert_eq!(
        steam_exe_score("zxx.exe", "Game", 0),
        steam_exe_score("qxx.exe", "Game", 0)
    );
    let mut ctx = ScanContext::new(CancelToken::default());
    let apps = scan_steam(std::slice::from_ref(&dir.0), &mut ctx).unwrap();
    assert_eq!(
        apps[0].target.identity(),
        AppTarget::FilePath(winner.to_string_lossy().into_owned()).identity()
    );
}

#[test]
fn size_rounding_matches_python_halfway_portable_steam_and_registry() {
    // Both even-down and odd-up, plus neighboring binary fractions. These
    // direct fixtures also guard against double-rounding through value * 10.
    for (bytes, kib, expected) in [
        (1_310_720, 1280, 1.2),
        (1_835_008, 1792, 1.8),
        (2_359_296, 2304, 2.2),
        (2_883_584, 2816, 2.8),
    ] {
        assert_eq!(round_mb(bytes), expected);
        assert_eq!(registry_size_mb(&kib.to_string()), expected);
        let dir = Temp::new();
        let exe = dir.file("portable/app.exe");
        fs::OpenOptions::new()
            .write(true)
            .open(exe)
            .unwrap()
            .set_len(bytes)
            .unwrap();
        let mut ctx = ScanContext::new(CancelToken::default());
        let portable = scan_folders(&[dir.0.join("portable")], &mut ctx).unwrap();
        assert_eq!(portable[0].size_mb, expected);
        steam_fixture(&dir, bytes);
        dir.file("steamapps/common/Game/Game.exe");
        let steam = scan_steam(std::slice::from_ref(&dir.0), &mut ctx).unwrap();
        assert_eq!(steam[0].size_mb, expected);
    }
    assert_eq!(round_mb(1_310_719), 1.2);
    assert_eq!(round_mb(1_310_721), 1.3);
    for bad in ["", "not a number", "-1", "NaN", "18446744073709551616"] {
        assert_eq!(registry_size_mb(bad), 0.0);
    }
    for size in [0, 1, u64::MAX, (1 << 53) + 1] {
        assert!(round_mb(size).is_finite());
        let registry = registry_size_mb(&size.to_string());
        assert!(registry.is_finite() && registry >= 0.0);
    }
}
