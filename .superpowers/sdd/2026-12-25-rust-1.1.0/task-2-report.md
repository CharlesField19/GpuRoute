# Task 2 — native Windows adapters and scanner

## Scope / status

- Base: `db7099d2a307be1636f97fb7d786b2b1e3ef56e0`, existing isolated `rewrite/1.1.0` worktree.
- Implemented the native library adapters and scanner only. `src/main.rs`, font implementation, renderer/probe behavior, settings/domain/preference-service implementations, Python baseline, approved docs, packaging, releases and scripts are unchanged.
- Owned additions: `src/platform/windows/{mod,registry,discovery,system,icons,diagnostics}.rs`, `src/scanner.rs`, `src/scanner/{filtering,tests}.rs`. Integration touches `src/lib.rs`, the small `src/platform/mod.rs` bridge, and the necessary `Win32_UI_Shell_Common` Cargo feature. No new dependency/version or Cargo.lock change.
- `lib.rs` exports `windows` through a path attribute; the existing binary platform module re-exports that implementation without replacing its font adapter or compiling a second native implementation. Existing atomic-file path loading is unchanged.
- No production registry/configuration writes, real application launches, settings URI opening, folder-picker opening, Explorer actions, subagents, push, tag, merge, or publication were performed. Original checkout remains unchanged.
- The approved **<150 MiB private commit** amendment is retained. No other performance, size, platform, installer, routing or full-product gate is waived or claimed passed by this task.

## Public integration API

### Native preferences / safe registry reads

```rust
windows::registry::USER_GPU_PREFERENCES // Software\\Microsoft\\DirectX\\UserGpuPreferences
enum Hive { CurrentUser, LocalMachine }
enum RegistryCapability { ReadOnly, LiveWritable }

NativePreferenceStore::read_only() -> NativePreferenceStore
NativePreferenceStore::live_writable() -> NativePreferenceStore
NativePreferenceStore::at(hive: Hive, path: impl Into<String>, capability: RegistryCapability)
    -> NativePreferenceStore
NativePreferenceStore::with_cancel(self, cancel: CancelToken) -> NativePreferenceStore
// Implements the existing preferences::PreferenceStore trait unchanged.

RegistryKey::open(hive: Hive, path: &str, view: REG_SAM_FLAGS)
    -> Result<Option<RegistryKey>, StoreError>
RegistryKey::child(&self, name: &str) -> Result<Option<RegistryKey>, StoreError>
RegistryKey::read(&self, name: &str) -> Result<Option<RegistryValue>, StoreError>
RegistryKey::subkeys(&self) -> Result<Vec<String>, StoreError>
RegistryKey::values(&self) -> Result<Vec<(String, RegistryValue)>, StoreError>
RegistryValue::string(&self) -> Result<String, StoreError>
RegistryValue::integer(&self) -> Result<u64, StoreError>
```

Constructors do no I/O. Reads never create keys. Missing preferences key enumerates empty; missing value reads `None`; denied/unsupported/malformed/changing-enumeration failures are errors, never false unassigned results. Enumeration terminates only on `ERROR_NO_MORE_ITEMS`, dynamically retries `ERROR_MORE_DATA`, and compares counts/last-write stamps before/after. Per-buffer growth is bounded at 16 MiB and repeated read resizing has a retry bound. These are diagnosable resource/race limits, not truncation.

Preference values must be `REG_SZ`; unsupported types cannot be silently overwritten even by direct store callers. String decoding checks even byte length, valid UTF-16, and embedded NUL. A single terminal NUL is removed; a missing terminal NUL is accepted as allowed by the registry query API. NUL input names/values are rejected before native calls. Original registry value spelling is returned unchanged. `!` without either slash identifies an application ID. The scanner replaces discovered aliases with the original authoritative target; distinct registry names sharing a lexical identity abort rather than selecting a destructive alias.

Read-only capability rejects both write and delete; only an explicit live writable constructor/capability can create/write/delete. Preview must keep using `MemoryStore`. UI live writes should go through the existing `PreferenceService`, whose authoritative read-before-write flag preservation is also tested against the native sandbox. Native deletion is idempotent for a missing value/key. No filesystem application deletion is implemented.

`RegistryKey` owns and closes each HKEY locally. `NativePreferenceStore` retains only hive/key/capability/cancel data, not a raw handle, and satisfies `PreferenceStore: Send` without an unsafe Send implementation.

### Discovery / native system helpers

```rust
windows::discovery::NativeSources::new(folders: Vec<PathBuf>) -> NativeSources
windows::discovery::spawn_native_scan(job_id: u64, folders: Vec<PathBuf>)
    -> io::Result<ScanJob>
windows::discovery::shortcut_target(path: &str) -> Result<String, StoreError>
windows::system::enumerate_gpus(ctx: &mut ScanContext)
    -> Result<Vec<GpuAdapter>, ScanError>
windows::system::running_processes(ctx: &mut ScanContext)
    -> Result<BTreeSet<AppIdentity>, ScanError>
scanner::classify_target(target: &AppTarget) -> PathAccess
windows::icons::extract_icon(path: &str, size: u32) -> Option<IconRgba>
// IconRgba { width: u32, height: u32, pixels: Vec<u8> } -- straight RGBA.

// Explicit user actions ONLY; never called by scanning or automated tests:
windows::system::launch(target: &AppTarget) -> Result<(), String>
windows::system::open_location(target: &AppTarget) -> Result<(), String>
windows::system::open_graphics_settings() -> Result<(), String>
windows::system::pick_folder() -> Result<Option<PathBuf>, String>
```

- DXGI supplies exact vendor/device/subsystem IDs and dedicated VRAM, excluding software/Microsoft/basic/virtual/indirect routing candidates. Direct display-class registry data supplies fallback discovery and driver/PNP enrichment when IDs match. No production PowerShell/WMI subprocess scan exists. Partial fallback IDs remain metadata but cannot pass the unchanged full-ID validation for a new specific assignment. AMD low/zero/unknown memory alone is **not** integrated evidence; named integrated families are. Unknown-role hardware is not invented as a second GPU.
- ToolHelp snapshots and limited-information process handles use `OwnedHandle`; paths use dynamically growing Unicode buffers and shared full-path identities. Protected/exited/unqueryable processes are skipped with an aggregate diagnostic, not silently counted as complete process visibility.
- COM Shell links use `IShellLinkW`/`IPersistFile`, never `Resolve` or activation. A 32768-unit caller buffer is used because GetPath has no required-length query; empty/non-filesystem and potentially truncated targets warn. COM initialization, interface creation/use/drop, and uninitialization all happen on the same calling worker. The apartment guard is deliberately non-Send/non-Sync.
- Missing files are cleanable only after an independently accessible rooted volume/share observation; denied/offline/unknown/non-file/store-ID cases remain non-cleanable. Supply `classify_target` directly to the existing `PreferenceService::cleanup_missing` callback to recheck immediately before each registry deletion. Scanner itself never runs cleanup automatically.
- Icon extraction is real, bounded to 16–256 square pixels and exercised with original ICO fixtures. Native DrawIconEx handles modern alpha and legacy AND/XOR masks; black/white DIB renders recover ordinary compositing alpha, converted to straight RGBA. Nonrepresentable inversion effects fail to no-icon rather than a black rectangle. HICON, DC, selected bitmap restoration and HBITMAP destruction are RAII; GDI is flushed before CPU reads. UI must schedule asynchronously and impose a bounded cache; no UI cache is added here.
- File launch accepts an existing absolute executable and uses `Command::new(path)` with no shell/command string. Store IDs are validated before the fixed AppsFolder namespace is used. Location selection uses parsed PIDLs and `SHOpenFolderAndSelectItems` rather than Explorer argument quoting; PIDLs/COM task strings are freed. Graphics URI is fixed. Folder picker is filesystem-only and returns `None` for user cancellation. These interactive actions intentionally have **not** been run by automation.

### Scanner, cancellation and ownership

```rust
CancelToken::default(); CancelToken::cancel(&self); CancelToken::check(&self)
ScanContext::new(cancel: CancelToken) -> ScanContext
ScanContext::{check, warn, warnings}
trait DiscoverySources: Send {
    fn discover(&mut self, Source, &mut ScanContext) -> Result<Vec<AppEntry>, ScanError>;
    fn running(&mut self, &mut ScanContext) -> Result<BTreeSet<AppIdentity>, ScanError>;
    fn classify(&self, &AppTarget) -> PathAccess;
}
scanner::scan(&mut dyn DiscoverySources, &dyn PreferenceStore, ScanContext)
    -> Result<ScanResult, ScanError>
ScanResult { apps, warnings, omitted_warnings, duplicates_removed }
enum ScanError { Cancelled, Authoritative(StoreError), Source(String), Panic }
enum Source { StartMenu, Registry, Steam, Folders }
enum Progress { Source(Source), Warning(ScanWarning) }
Tagged<T> { job_id: u64, value: T }
Tagged::for_job(self, current: u64) -> Option<T>
ScanJob::spawn(job_id, Box<dyn DiscoverySources>, Box<dyn PreferenceStore>)
    -> io::Result<ScanJob>
ScanJob::spawn_with_cancel(job_id, CancelToken, sources, store) -> io::Result<ScanJob>
ScanJob::join(self) -> thread::Result<()>
// public job fields: job_id, cancel, progress receiver, completion receiver.
```

`spawn_native_scan` is the preferred native UI entry: authoritative storage is read-only and shares the same cancellation token with native registry enumeration. For direct calls, bind `store.with_cancel(token.clone())` and `ScanContext::new(token)` similarly. Generic third-party `PreferenceStore` implementations may not be interruptible internally; cancellation is still checked immediately before/after enumeration.

One worker thread owns each job and its sources/store. Progress/warnings use a 32-entry nonblocking bounded channel; terminal completion/error uses a separate capacity-one channel and cannot be displaced by progress. Successful terminal results retain up to 256 warnings and an omitted count. Every worker message is tagged, including warning and error completion. UI must apply `for_job(current_id)` before using **either** channel, commit apps only for successful current-job completion, and retain its old visible model on cancellation/error/panic. UI integration is later work, not claimed implemented here.

Drop requests cooperative cancellation and detaches rather than blocking the UI. Retain the job until completion and call `join`, or cancel and join from a shutdown/background teardown path. There is no thread per application, periodic refresh, or unsafe thread termination. Panics are caught and delivered as `ScanError::Panic`. Cancellation is checked between sources, inside source/key/file/walk/parser loops, during bounded file reads and preference overlays; it is not converted into a source warning fallback. Native OS/COM/filesystem calls themselves are synchronous and not forcibly interruptible.

## Source/behavior parity

| Source | Native implementation / retained behavior |
| --- | --- |
| Start Menu | Common/user Programs folders, recursive native COM link targets, shortcut-name skip rules and runtime/helper filters. No directory-name exclusions accidentally applied to the Start Menu. |
| Uninstall | HKLM/HKCU native and explicit WOW6432Node paths, same strict name/uninstall/system-component/parent/release/runtime rules. Explicit physical paths also cover HKCU trees that are shared across WOW64 views. Sibling failures warn and preserve other entries/hives; first valid full-path record wins. |
| Target lookup | Exact shortcut slug, component-aware install-directory child, fuzzy name fallback; then cleaned DisplayIcon, then HKLM/HKCU App Paths. Environment expansion handles baseline `%var%`, `$var`, `${var}`, escaping, unknowns, single-quote inhibition and nonrecursive values without running a shell. |
| Steam | HKLM 32/64 Steam root, escaped VDF libraries/manifests, per-manifest isolation, shipping/name/size score, candidate cutoff and depth 0–3. Existing registry/shortcut identities win before Steam. Rooted/drive/parent/ADS/reserved/trailing-dot-or-space installdirs are rejected on every host; ordinary components/common ancestors are checked for reparse points before walking. |
| Portable folders | Explicitly supplied folders only, environment expansion, depth 0–2, same-name binaries at distinct full paths retained, exact skip-directory set plus crash-prefix rule. Prior source identities are not replaced. |
| Existing preferences | Original target spelling, application IDs, unknown flag/raw fields, accessible/missing/inaccessible labels, authoritative error abort. No new Epic/store-wide inventory. |
| Running | Native ToolHelp/full-path identity overlay; expected access limitations diagnosed. |

The single filtering module preserves the baseline regex semantics rather than replacing `.net\s+` with a broad substring. Literal alternatives are equivalent unanchored searches; the numeric suffix on `unins\d*` is optional, so literal `unins` is sufficient. Explicit handling preserves Python whitespace controls, Unicode ignore-case edge characters, Unicode-15.0 decimal-digit ranges (the actual baseline Python UCD), and the terminal-newline behavior of `^KB\d{6,}$`. Fixtures cover these distinctions. Directory and slug normalization intentionally remain their separate baseline rules. No regex dependency was added.

All path identity/dedup/parent matching calls the Task1 helpers; basename is never an identity. Filesystem walkers use symlink metadata, skip reparse points, and do not recurse cycles. Steam has cross-host Windows lexical validation **plus** ordinary-directory checks, not lexical security containment alone. VDF text is bounded at 4 MiB, nesting at 64; bounded reads check cancellation even if a file grows after metadata inspection. Malformed strings, braces, escapes, manifests and siblings produce explicit isolated failures/warnings.

## Actual local comparison evidence (ignored, not committed)

The opt-in test `windows::diagnostics::native_readonly_snapshot` uses only `NativePreferenceStore::read_only`, real native sources/processes and DXGI/class-registry reads. It writes local path-containing evidence to ignored `artifacts/task-2-native.json`, never production settings. Automatic `cargo test --lib` deliberately ignores this diagnostic; it was explicitly run for this task.

The untouched original checkout's existing `.venv` Python interpreter ran the baseline scanner through an intentionally read-only manager facade (only `demo_mode=False` and delegation to the actual `read_all_preferences`). Discovery functions were not replaced with fixtures: wrappers recorded their real return values. The baseline's existing read-only PowerShell Start Menu implementation was used for comparison only; the Rust implementation does not use it. Python ran with `-B`/bytecode disabled, no original-source/config changes. Local runner scripts live only under ignored artifacts.

Evidence files:

- `artifacts/task-2-python-snapshot.py`, `artifacts/task-2-python.json` — actual baseline rows/source returns/GPU descriptors.
- `artifacts/task-2-native.json` — actual native rows/source returns/GPU descriptors/warnings.
- `artifacts/task-2-compare.py`, `artifacts/task-2-comparison.json` — individual normalized target set differences and per-target comparisons of name/publisher/version/source/size/raw/running, not counts alone. Application IDs retain their separate namespace. Personal paths/preferences are intentionally not copied into this report or Git.

Initial comparison: **79 shared final identities, zero native-only, zero Python-only**; all 76 unique shortcut targets shared; all 32 unique registry targets shared; both had zero Steam game rows. One registry metadata tie (two Uninstall records resolving to one executable) exposed missing first-wins handling and was corrected. A remaining final shortcut label tie is intentional Task1 deterministic dedup behavior: the same Windows command interpreter has ordinary and developer-shell shortcut names; the Python scanner retains traversal-first, while the domain core chooses its deterministic name tie-break. Its exact row is retained in `/final/changes/1` in the final local comparison artifact; target/raw preference/running/publisher/version/size/source are not changed by that label tie.

Both implementations report **one real physical GPU**, with identical name, full routing ID, vendor/role and dedicated VRAM. Native also retains available registry driver/PNP metadata. This is not a fabricated dual-GPU acceptance result. The host has a stale Steam install root and no live installed-game evidence; Steam discovery/scoring/safety is fixture evidence only here. Native diagnostics additionally explain non-filesystem Shell links, stale Steam locations and protected/exited processes rather than hiding these limitations.

Final post-fix comparison again found **79/79 final identities, zero path-set differences**. All 76 shortcut and 32 registry identities also match **all compared metadata fields**, with the registry tie now resolved. There are exactly two final per-target field differences: the explained command-interpreter label and the Python runtime's running flag (`/final/changes/0`). The baseline scanner observed its own Python interpreter process; that process had exited before the final native snapshot. This is snapshot timing, not a path identity difference. All other compared final fields agree. Seven native warnings are retained locally: four non-filesystem links, missing library metadata and stale Steam root, and one aggregate process-access limitation.

## Verification commands / results

Context7 was consulted before introducing Windows SDK calls (registry, DXGI, ToolHelp/limited process query, COM Shell links, GDI/icons and user actions), then for link fixture creation/GDI details and native PIDL selection. Its documentation explicitly did not guarantee the requested 0.58.0 match. Actual parameter/feature/types were checked in the installed **pinned windows 0.58.0 generated sources** and validated by Windows compilation/native tests. Official Microsoft SHOpenFolderAndSelectItems documentation additionally confirmed zero-selection-array single-item behavior. No provider/version substitution was made.

All Rust commands use process-local `%USERPROFILE%/.cargo/bin` PATH and `RUSTUP_TOOLCHAIN=stable`; no test mutates the environment. Long-capable runs used tool background execution, explicit 360000 or 600000 ms budgets and automatic completion notifications, no polling. Quick Git/Python inspection commands used explicit 20000 ms timeouts.

Earlier observed runs:

1. First native adapter build: **32 library tests passed** (including the original 28).
2. Expanded fixtures: **46 passed / 2 failed**. A Windows fixture assertion incorrectly compared mixed slash spellings instead of shared identity; corrected. Windows COM accepted an empty link file but returned no filesystem target; adapter now rejects/warns on empty targets instead of claiming usable link data.
3. **48 passed / 1 manual diagnostic ignored**; strict Clippy exposed four new constant-chunk/checked-division lints, corrected without suppressions.
4. Native read-only snapshot and actual Python scan explicitly passed; per-path comparison drove first-wins/source-order refinements described above.
5. Initial full post-feature build caught ambiguous DXGI/Shell `Common` imports for the new PIDL type; corrected to the fully qualified pinned binding type, not a cast/workaround.
6. Subsequent full run: **52 passed / 1 manual diagnostic ignored**, `cargo clippy --lib -- -D warnings`, release binary build and `cargo fmt --check` all passed. Release rebuild with the necessary Windows feature took 44.18 s; strict library check 17.20 s.

Final comprehensive run:

- `cargo fmt`; `cargo test --lib`: **53 passed, 0 failed, 1 opt-in diagnostic ignored**; compile 2.54 s, tests 0.11 s.
- `cargo clippy --lib -- -D warnings`: **pass**, no suppressions for new findings, 0.67 s.
- `cargo build --release --bin GpuRoute`: **pass**, 17.07 s; `cargo fmt --check`: **pass**. This preserves probe compilation, not a product-release acceptance.
- `cargo test --lib no_reparse_recursion_on_windows -- --nocapture`: **1 passed** with **no privilege-skip diagnostic**. Actual native symlink creation, walker exclusion and Steam reparse rejection executed; owned link removed before temp-directory cleanup.
- `cargo test --lib native_readonly_snapshot -- --ignored --nocapture`: **1 passed**, 79 apps, one physical GPU, seven warnings, 0.39 s.
- Baseline interpreter `-B artifacts/task-2-compare.py`: **pass**, final/source results and two explained fields above.
- Original checkout `git status --short`: empty. Read-only inspection of the sandbox namespace: **zero leaf keys left**.
- Final follow-up after display-stem/launch-working-directory refinements and expanded fractional-alpha fixture: `cargo fmt`, `cargo test --lib`, strict library Clippy, release build and `cargo fmt --check` again **all passed**: **53 passed / 1 opt-in diagnostic ignored**, compile 1.17 s / tests 0.11 s / Clippy 0.47 s / release 17.22 s. This known warm short run used an explicit 90000 ms foreground budget; earlier long/cold-capable runs remained backgrounded.
- The added fractional-alpha assertion initially exposed a **fixture assumption**, not an accepted failure: a one-pixel partial-alpha column in a 16px ICO changes when ExtractIconEx loads/scales the large icon. Replaced that fixture with original broad 32px opaque/partial/transparent regions and checked interior pixels; actual fractional alpha and legacy mask tests then passed. Production icon conversion was not weakened or special-cased for the fixture.
- `git diff --check` and staged whitespace/ownership review passed; only the 13 task-owned files listed by the staged review are included, never local artifacts or personal paths/preferences.

### Coverage / test safety

- Pure scanner fixtures: registry whitelist/regex semantics, real-child versus similar-prefix matching, source precedence, same-basename path preservation, aliases and authoritative alias conflicts, authoritative enumeration failure, source failure/sibling warnings, current authoritative target spelling/unknown flags, running identity, missing/offline/permission/unknown/store classification, pre-scan and intra-source/intra-walk cancellation, stale job IDs, bounded diagnostics, worker completion/panic, portable depth/filtering, VDF quoted escapes/library parsing/malformed input/unsafe Windows installdirs, shipping/name/size scoring and malformed-manifest sibling isolation.
- Native sandbox tests: Unicode/long value names, large Unicode data (dynamic buffers), original slash/case spelling, application IDs, latest unknown-flag preservation through PreferenceService, unsupported types/odd lengths/interior NUL/unpaired surrogate rejection, runtime read-only enforcement, missing key/value/idempotent deletion, query-denied handle distinguishable from missing, and cancellable enumeration.
- Every test registry key is a unique owned HKCU `Software\\GpuRoute-tests\\<pid-time-counter>` leaf. Creation requires `REG_CREATED_NEW_KEY`; teardown verifies its ownership nonce and no child keys, closes its handle and calls `RegDeleteKeyExW` on **that exact leaf only**. No recursive cleanup, no production key, no environment mutation.
- Filesystem fixtures are unique `gpuroute-scanner-*` directories under the approved temporary `opencode` directory. COM tests create/read their own Unicode shortcut and empty executable fixture without executing it. Icon tests create original opaque/fractional-alpha/transparent and legacy-mask ICO files and exercise actual native extraction/conversion. No real application action is automated.
- All original 28 domain/preferences/settings tests remain required, including safe JSON marker/object/large-number preservation and native atomic-file behavior. No generic configuration JSON parsing was introduced; config byte boundaries remain Task1's `parse_json_preserving_objects`.

## Limits / handoff obligations

- Full integrated-product UI, cancellation-on-close behavior, screenshots, real icon scheduling/cache, release memory/private-commit/working-set/idle/performance/size/module gates, clean-machine Windows 10 22H2/11 coverage, installation/upgrade/uninstall and real multi-GPU routing acceptance remain later tasks. Successful library tests and probe release compilation are not those acceptances.
- Only one real GPU and no live Steam game inventory on this host. Fallback registry reads/metadata enrichment ran, but a real DXGI-unavailable machine was not available. Interactive action wrappers are compiled and input-validated but deliberately unexecuted; STA COM requirements and shell/long-path behavior need manual UI/platform testing.
- Access-denied/offline statuses have deterministic fixture coverage; actual offline UNC, network denial, Windows long-path policy variants and clean-OS source coverage were not manufactured on this host. Valid Unicode and long registry values/paths are tested; invalid UTF-16 registry data is refused rather than lossy-normalized.
- Registry stamps are diagnostics, not transactional snapshots. Service read/modify/write is not an atomic cross-process transaction; external changes can race after reads/type checks. No broader guarantee than the Task1 service is claimed.
- Reparse checks prevent ordinary junction/symlink recursion and pre-existing Steam escape paths; concurrent filesystem replacement between metadata and opening is not a handle-based race-proof sandbox. Discovery is read-only and never executes scanned material. Lexical normalization remains unsuitable as a security boundary.
- OS/COM calls can delay cooperative cancellation; no hard real-time cancellation bound is promised. Follow the join/drop and stale-tag commit contract above. A detached cancelled worker should not be mistaken for an already joined thread.
- Resource bounds intentionally diagnose oversize registry buffers/VDFs, excessive VDF nesting and warning overflow rather than hiding errors or allocating without limit. They do not prove the integrated <150 MiB gate; final measurement is mandatory.

Ready for controller review. No final platform/installer/GPU-routing acceptance claim is made.

## Fix round 1 — Steam traversal cutoff and Python size rounding

Fix base: `1b81d33` (Task2 controller review: medium traversal issue and low rounding discrepancy; no high/critical finding). Scope is limited to `src/scanner.rs`, `src/scanner/tests.rs`, the native discovery size-conversion call site, and this report. No UI/main/font/scripts/core/settings changes, dependency changes, subagents or production actions.

### Changes and regression evidence

- Replaced the eager full-depth Steam walk followed by a scoring-only cutoff with a shared **depth-layer traversal**. Each layer's files are sorted and scored in full; when the accumulated valid executable count reaches eight, traversal returns **before opening any queued deeper directories**. Depth 0–3, executable/helper filters, exact directory exclusions, reparse-point checks, cancellation and sibling warnings are retained. The public `walk_files` signature/output ordering (depth then path) stays unchanged for portable/Start Menu callers; they simply request every layer. Steam retains the existing score-descending/path-ascending tie-break, not a new order dependent on filesystem enumeration.
- Added test-only directory-open-attempt recording to `ScanContext` (compiled out of production). `steam_eight_root_candidates_never_visit_deeper_directories` creates exactly eight valid root executables plus two deeper directories/files, executes the real `scan_steam`, and asserts the **only directory opened is the game root**. It tests avoided traversal, not merely the winner. `steam_cutoff_counts_valid_exes_and_finishes_each_layer` starts with seven root candidates plus junk/non-executables, verifies both next-layer siblings are opened/scored even after the first reaches eight, and asserts the subsequent deeper/filtered directories are not opened. No timing or permission assumptions.
- Added deterministic queued-sibling removal after layer zero: one metadata failure warns while another sibling's executable remains usable. Added cancellation before/inside the scan and between layers, asserting no next-depth directory open after cancellation. Existing malformed-manifest isolation and native reparse tests still run. Added a genuine equal-score fixture to guard the existing lexical path tie-break across depths.
- Centralized portable/Steam byte sizes and native registry KiB sizes on exact **ties-to-even decimal-tenth rounding** matching `round(units / 2**n, 1)`. It first preserves the original integer-to-f64 conversion, then rounds the resulting exact power-of-two rational using bounded u128 arithmetic; it does not introduce a second f64 rounding through multiplication by ten. Above 2^49 MiB, a decimal-tenth round cannot change the representable float and returns the original finite value. Unknown/malformed/negative/out-of-u64 registry inputs still yield zero; supported u64 sizes remain finite/nonnegative.
- `size_rounding_matches_python_halfway_portable_steam_and_registry` checks four exact halfway sizes through actual portable-file metadata scans, actual Steam manifests and the exact registry conversion called by native discovery: **1.25→1.2, 1.75→1.8, 2.25→2.2, 2.75→2.8**. Includes the requested **1,310,720 bytes / 1280 KiB**, adjacent-byte cases, malformed inputs and large-value safety. Existing baseline Python interpreter confirmed expected results with a read-only `-B -c` calculation. All added filesystem fixtures remain unique owned temporary directories; no registry write was needed for these conversion fixtures.

### Verification and source comparison

- Background command, explicit 600000 ms budget, process-local Rust PATH/`RUSTUP_TOOLCHAIN=stable`: `cargo fmt`; `cargo test --lib`; `cargo clippy --lib -- -D warnings`; `cargo build --release --bin GpuRoute`; `cargo fmt --check` — **all passed**, **58 tests passed / 0 failed / 1 opt-in diagnostic ignored**. Compile 1.80 s, tests 0.12 s, strict Clippy 0.53 s, release probe build 17.35 s. No polling, lint suppression or acceptance waiver.
- Because rounding/source traversal can affect output, explicitly reran `cargo test --lib native_readonly_snapshot -- --ignored --nocapture` (90000 ms budget): **1 passed**, actual read-only 79 apps, one physical GPU, seven warnings, 0.29 s. Reused the untouched actual Python baseline snapshot from Task2, not synthetic source fixtures, and ran its existing ignored `artifacts/task-2-compare.py` runner. Result: **79 shared final identities, no native-only/Python-only paths**; all **76 shortcut / 32 registry identities** and their compared source metadata match. Zero installed-game evidence remains zero on this host. Exactly the same two explained final field differences remain: deterministic command-interpreter shortcut label and baseline Python interpreter's own running flag versus later native snapshot timing. No new size/source differences on this machine. Local per-path data remains only in ignored artifacts, never committed.
- Final post-self-review rerun (explicit 90000 ms warm-command budget): same fmt/library-test/strict-Clippy/release-probe/fmt-check sequence **all passed**, **58 passed / 0 failed / 1 opt-in diagnostic ignored**; compile 1.19 s, tests 0.12 s, Clippy 0.26 s, warm release 0.26 s. The tie fixture explicitly asserts its two score inputs are equal, avoiding accidental score-versus-order coverage.
- Final diff/staged whitespace and ownership checks passed: only the three task implementation/test files and this appended report are committed. Original checkout status remains empty, and read-only sandbox inspection found zero residual test leaf keys. No production preference/config writes or automatic real-app actions occurred.

### Deferred coverage / unchanged limitations

The reviewer also noted missing native registry-enumeration mutation/error-after-partial-progress coverage, **not a confirmed implementation bug**. No registry adapter change was needed for either requested fix; that additional native fault-injection seam/coverage is deferred rather than expanding this round or claiming it exists. Existing denied-query, malformed/unsupported, large-buffer, latest-flag, cancellation and exact-owned-sandbox tests still pass. Registry enumeration stamp/error semantics and cross-process race limitations above remain unchanged.

This remains a native/scanner task: no live Steam-game host, multi-GPU routing acceptance, interactive real-app action, integrated memory/performance/size, clean-OS, installer or release acceptance claim. The approved <150 MiB private-commit amendment is unchanged; all other gates remain mandatory.
