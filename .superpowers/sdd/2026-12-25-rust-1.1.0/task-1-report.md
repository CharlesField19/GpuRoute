# Task 1 — domain and persistence

## Scope and integration

- Base: `7504e5649bb045deb1c2d38ec277614e4e2eb745`, isolated `rewrite/1.1.0`.
- Implemented `src/lib.rs`, `src/domain.rs`, `src/preferences.rs`, `src/settings.rs`, and `src/platform/atomic_file.rs` only, plus this report. Existing Cargo dependencies suffice; no manifest/lock changes.
- `src/main.rs`, `src/platform/mod.rs`, font/renderer/probe code, Python baseline, packaging, releases, and migration plan are unchanged. The existing binary remains a renderer probe; it does not implicitly load this service or touch real preferences/configuration.
- The approved `<150 MiB` amendment remains in force. This task makes no new memory/performance/full-product acceptance claim.

## Public API for later native/UI tasks

All three core modules forbid unsafe code and have no GUI imports. `lib.rs` loads the small private atomic adapter directly with a path attribute, so the existing binary's platform module does not need changing.

### Domain

```rust
enum PreferenceMode { Default, PowerSaving, HighPerformance, Specific(String) }
struct Preference { mode: PreferenceMode, extra_flags: BTreeMap<String, String>, raw: String }
Preference::parse(raw: &str) -> Preference
Preference::build(mode: &PreferenceMode, flags: &BTreeMap<String, String>) -> Result<String, String>
is_full_adapter_id(id: &str) -> bool

enum AppTarget { FilePath(String), ApplicationId(String) }
AppTarget::storage_name(&self) -> &str
AppTarget::identity(&self) -> AppIdentity
normalize_windows_path(path: &str) -> NormalizedPath
is_directory_prefix(directory: &str, path: &str) -> bool
deduplicate_apps(apps: Vec<AppEntry>) -> (Vec<AppEntry>, usize)
```

`AppEntry` retains name, typed target, publisher, version, discovery source, approximate MiB size, complete preference, and running state. `GpuAdapter` retains name, full adapter ID, vendor/role, VRAM, driver and PNP identifiers. The scanner should use **the same** `AppTarget::identity` / `normalize_windows_path` helpers, not its own basename/string-prefix logic.

Path identities handle lexical slash/case/dot/parent aliases, drive-relative versus drive-rooted anchors, UNC server/share anchors, and extended drive/UNC prefixes without filesystem access. Store application IDs occupy a separate identity namespace. Unicode names/paths remain intact apart from lowercase path comparison. Source priorities mirror the baseline: graphics/store 3, registry/Steam 2, shortcut/other 1, folder 0. Assignment wins first, then source and finite nonnegative size; display ordering is assigned-first and name/path deterministic.

Parsing retains unknown key/value flags and unavailable/legacy specific IDs. As in Python, power/high preference values take precedence over a stale legacy SpecificAdapter; the modern specific sentinel selects it. New specific assignments require exactly 4/4/8 hex groups, normalize the ID to uppercase, and strip old GPU fields. Duplicate keys remain last-wins, matching the baseline; non-key/value tokens are not invented as flags.

### Preference storage/service

```rust
trait PreferenceStore: Send {
    fn enumerate(&self) -> Result<Vec<(AppTarget, String)>, StoreError>;
    fn read(&self, target: &AppTarget) -> Result<Option<String>, StoreError>;
    fn write(&mut self, target: &AppTarget, value: &str) -> Result<(), StoreError>;
    fn delete(&mut self, target: &AppTarget) -> Result<(), StoreError>;
}
PreferenceService::new(store: S) -> PreferenceService<S>
PreferenceService::assign(&mut self, entry: &mut AppEntry, mode: PreferenceMode) -> Result<(), StoreError>
PreferenceService::delete_entry(&mut self, entry: &mut AppEntry) -> Result<(), StoreError>
PreferenceService::cleanup_missing(&mut self, entries: &mut Vec<AppEntry>, classify: impl FnMut(&AppTarget) -> PathAccess) -> CleanupReport
```

`StoreError` exposes operation/message, implements Error/Display. The native adapter must distinguish absent values from read errors, surface incomplete enumeration as an error, and make missing-value deletion idempotent. `MemoryStore::default()` is a Send-capable demo/test implementation with full normalized path identity. The service exposes its owned `store` for adapter integration/injection.

Assignment reads storage immediately before constructing a new value; cached flags never override externally changed/deleted flags. Default deletes the entire value only when current extra flags are empty. Explicit full deletion clears all preference state. Models commit only after successful storage operations. Cleanup invokes classification immediately before each eligible filesystem record's deletion, removes successful records only, and reports failed/skipped records. Present/permission/offline/unknown/store IDs cannot be auto-removed. Later native code owns the actual access/volume checks.

### Configuration

```rust
AppSettings::default() -> AppSettings
AppSettings::from_json(value: serde_json::Value) -> (AppSettings, Vec<String>)
AppSettings::to_json(&self) -> serde_json::Value
config_path(appdata: &Path, override_dir: Option<&Path>, mode: ConfigMode) -> PathBuf
resolve_config_path(mode: ConfigMode) -> io::Result<PathBuf>
ConfigService::load(path: impl Into<PathBuf>) -> io::Result<ConfigService>
ConfigService::load_with_replacer(path: impl Into<PathBuf>, replacer: Box<dyn AtomicReplace>) -> io::Result<ConfigService>
ConfigService::settings(&self) -> &AppSettings
ConfigService::diagnostics(&self) -> &[String]
ConfigService::backup_path(&self) -> Option<&Path>
ConfigService::path(&self) -> &Path
ConfigService::save(&mut self, candidate: &AppSettings) -> io::Result<()>
```

`ConfigMode::default()` is Preview: `%APPDATA%/GpuRoute-preview/1.1.0/settings.json`. Live is explicit and selects `%APPDATA%/GpuRoute/settings.json`; `GPUROUTE_CONFIG_DIR` overrides either. Tests use pure location selection, never environment mutation or production-path resolution. Loading requires an explicit path and never writes.

Field-wise normalization preserves valid neighbors and unknown JSON fields. Scale 80–150/default100, font11–20/default13; language system/zh_CN/en_US; theme system/light/dark; UI/mono font defaults Segoe UI Variable Text/Cascadia Mono; animation system/on/off; hardware acceleration defaults true and requires a real bool. Scale/font accept signed decimal integer strings; finite numeric values truncate then clamp. Fractional/exponent strings are rejected rather than broadening Python int conversion. Historical navigation/window-animation/sparkline fields remain data; sparkline accepts only numeric 0/15/30/60, not a string or truncated fraction. Nonempty render-GPU strings are retained, including unavailable IDs, matching baseline normalization; native adapter availability belongs to later renderer integration. Numeric booleans/nonfinite values are rejected. Save merges retained unknown fields even when an editor submits a newly constructed candidate.

Schema version is `schema_version: 1`; future schemas are read with diagnostics but cannot be downgraded by saving. Older, corrupt, invalid-structure, or normalized-invalid documents retain their exact original bytes until an actual save; that save first creates a unique synced `settings.pre-v1.*.bak`. Corrupt-load diagnostics make the original/backup-pending state explicit. Subsequent current-version loads do not repeat legacy migration. Completed backups survive failed replacements; partial backups and owned temporary files are cleaned up. Backup errors stop saving before replacement.

`AtomicReplace: Send + Sync` exposes `replace(source, destination) -> io::Result<()>`, plus default `persist_backup(&mut File, &[u8]) -> io::Result<()>` for backup-failure injection. Implementations must preserve destination on error. Production `NativeAtomicReplace` delegates to the single unsafe boundary in `src/platform/atomic_file.rs`: windows-rs `MoveFileExW(REPLACE_EXISTING | WRITE_THROUGH)`, same-directory/same-volume, UTF-16/NUL validated, no remove-then-rename or copy fallback. New destination creation uses the same path. Temporary contents are written, flushed, synced, and closed before replacement. Core model/settings commit follows successful replacement only; UI should apply runtime settings only after successful save.

## Behavioral grounding / documentation

Inspected `core/models.py`, `core/gpu_manager.py`, `core/settings.py`, scanner deduplication and corresponding Python tests, plus `docs/rust-behavior-parity.md` and the approved memory amendment. Context7 was consulted for serde_json Value/map/serialization and windows-rs MoveFileExW. Context7 did not guarantee the Windows result matched 0.58.0; actual compilation/tests use the existing pinned 0.58.0 dependency.

## Validation evidence

Verified on Windows x64 with the existing pinned dependencies and `RUSTUP_TOOLCHAIN=stable` / process-local `%USERPROFILE%/.cargo/bin` PATH:

| Check | Result |
| --- | --- |
| `cargo fmt` and final `cargo fmt --check` | Pass |
| `cargo test --lib` | **20 passed, 0 failed**; final warm compile 1.07s, tests 0.02s |
| `cargo clippy --lib -- -D warnings` | Pass, no warnings; final warm check 0.38s |

The initial cold test build completed in 40.26s and the cold Clippy dependency check in 21.00s; long-capable runs were launched in tool background with explicit 360000ms budgets and automatic completion notifications, no polling. The final warm validation used an explicit 90000ms budget.

Regression coverage includes all four preference modes/unknown flags/legacy and unavailable adapters, strict specific validation, stale-token removal, authoritative current flags and external deletion, read/write/reset/delete rollback, full deletion versus GPU reset, normalized memory-store identities and enumeration errors, per-record failed cleanup with current classification, same-basename path preservation, aliases/UNC/Unicode/anchor/prefix boundaries, assignment/source/size dedup precedence, field-wise settings recovery/ranges/invalid numeric types, preview/live/override isolation, Unicode/unknown-field roundtrip and editor preservation, one-time versioned migration, malformed/invalid UTF-8/invalid-structure recovery, backup-sync failure, injected replacement failure, stale-writer/read failure, and future-schema protection.

Both **actual Windows native replacement success** and **actual Windows sharing-denial failure** were exercised against isolated temp files. The denial test permits reads but denies FILE_SHARE_DELETE, verifies the old file/model and cleaned temp, then unlocks and retries successfully with a single recovery backup. Every preference test uses MemoryStore/FaultStore only; every configuration I/O test uses a newly allocated `%TEMP%/opencode/gpuroute-core-test.*.dir` directory. No test resolves production config paths or reads/writes UserGpuPreferences; no process environment is mutated by tests.

## Limits and follow-up obligations

- No production registry adapter, scanner, UI, renderer application, or native GPU enumeration is implemented by this task. There is deliberately no real UserGpuPreferences operation anywhere in the tests.
- Lexical normalization does not resolve reparse points, 8.3 aliases, NT device paths, per-directory case-sensitive filesystem behavior, or every Win32 Unicode collation corner. Later scanner code must not recurse through reparse points or treat lexical identity as a security containment proof.
- Read-before-write preferences are not atomic cross-process read/modify/write transactions. Another process can race the read; native/UI tasks must not claim otherwise.
- Configuration rejects a detected stale on-disk snapshot, but another writer can still race after comparison. Same-volume atomic namespace replacement plus synced contents/backups is not a universal crash/power-loss/network-filesystem durability guarantee; no cross-process lock/journal is claimed.
- Filesystem permission failures during owned-temp cleanup are best-effort; complete recovery backups are intentionally retained. Unknown settings keys are preserved, not silently deleted by an older editor.
- No full-application memory, size, performance, Windows10/11 clean-machine, screenshot, installer, or release acceptance claim follows. Nothing was pushed, tagged, merged or published.

## Fix round 1 — lossless unknown numbers and focused regression gaps

Base: `845316326811719f698a8312a73ca04357208b0a`. Reviewer-confirmed unknown-number preservation issue reproduced and fixed; no UI/registry/scanner expansion.

### Changes

- Consulted Context7 `/serde-rs/json` **before** enabling `serde_json`'s `arbitrary_precision` Cargo feature. Documentation confirms that it stores numeric text and supports JSON→Number→JSON without precision loss; ordinary float roundtrip is not sufficient. Enabled the feature on the existing dependency, without a new dependency/version or Cargo.lock change.
- Unknown numeric values now survive recursive Value parsing, merging, and serialization without conversion through f64. Added both current-schema (no migration backup/warning needed) and legacy nested-object/array regressions with exact literal assertions, not f64-derived comparisons: `18446744073709551617`, a negative oversized integer, two high-precision decimals, and a high-precision exponent. Reloaded nested values must serialize to the exact original literals; legacy backup must match exact original bytes.
- Known bounded scale/font numbers now truncate/clamp directly from validated decimal text, not via `Number::as_f64()`. This prevents a just-below-integer high-precision decimal rounding upward and prevents newly representable large finite JSON numbers from becoming defaults because of f64 overflow. Added numeric regressions for `119.999…`, `11.999…`, oversized integers, positive/negative/tiny/huge exponents, leading zero fractional forms, zero with huge exponent, and 400-digit signed integer strings. Existing bool/nonfinite-string/fractional-string/exponent-string rejection and ordinary normalization tests remain passing. Unknown fields never pass through this bounded conversion.
- Reproduced actual native Windows long-destination failure (error 3) with ordinary Unicode absolute paths exceeding 300 UTF-16 units. The small platform wrapper now canonicalizes each existing **parent directory**, joins the unchanged filename, and supplies extended absolute UTF-16 paths to the existing MoveFileExW call. It does not resolve/follow the destination file itself, require an existing destination, remove the original, add a copy fallback, or change the unsafe boundary. Tests verify native initial creation and actual replacement, reload, Unicode font roundtrip, and no leftover temporary files in both short Unicode and >300-unit Unicode directories, without caller-provided `\\?\` prefixes.
- Added one mixed cleanup batch with successful deletion before **and after** a record-specific storage denial. Exact failed model/preference flags and stored record remain; successful records disappear; the report identifies both successes and the failure, demonstrating continued processing.
- Added current-schema normalization recovery: invalid numeric bool normalizes with diagnostics without touching the original at load, an unrelated theme edit creates an exact-byte backup, the unknown oversized integer remains exact, and temporary files are cleaned.

### Commands and observed results

All commands used process-local `%USERPROFILE%/.cargo/bin` PATH and `RUSTUP_TOOLCHAIN=stable` on this Windows worktree.

1. Before fixes, `cargo test --lib` with new regressions: **21 passed, 3 failed**, reproducing unknown-number loss in current/legacy edits, current-schema recovery's in-memory number loss, and native Unicode long-directory replacement failure. The mixed cleanup test already passed. Explicit timeout: 90000ms.
2. After fixes and the added known-number precision regression: `cargo fmt`, `cargo test --lib`, `cargo clippy --lib -- -D warnings`, `cargo fmt --check`: **all pass; 25 tests passed, 0 failed**. Test compile 2.21s, execution 0.03s; Clippy 0.81s, no warnings. Explicit background timeout: 360000ms; automatic completion notification, no polling.
3. `git diff --check`: pass before staging; final staged whitespace/ownership check performed before commit.

Every added I/O test remains confined to newly-created test directories under `%TEMP%/opencode`; cleanup tests use in-memory injected stores only. No real preferences/config paths were read/written and no tests mutated environment variables. Only `Cargo.toml`, owned settings/preferences/platform-adapter files, and this report change in this fix. Existing cross-process/concurrency, reparse-point/lexical identity, cleanup best-effort, and complete-product acceptance limitations above remain; no new publication or release claim.

## Fix round 2 — literal JSON objects versus private serde markers

Base: `99ed9c46be1dfab4654bcec82679e9ec68d8cbdd`. The round-1 precise-number fix remains; this round fixes the additional object-shape collision at the byte-parsing boundary.

### Representation and boundary

- Confirmed the reviewer's reproduction: generic `serde_json::from_slice::<Value>` with arbitrary_precision converts a literal `{"$serde_json::private::Number":"123"}` object into the number `123`. Invalid marker strings can instead cause configuration recovery/defaults. Neither behavior satisfies unknown-field retention.
- Consulted Context7 for serde_json RawValue/raw_value APIs and json-syntax before adding/using new features/APIs. Tried a borrowed RawValue container boundary, but tests additionally exposed serde_json 1.0.157's explicit rejection of first-key `$serde_json::private::RawValue` objects (`unsupported nesting of RawValue`, installed `src/de.rs:1395–1397`). That implementation was **removed**, not accepted as a warning-only recovery or marker-key rejection. Final serde_json features remain arbitrary_precision only; raw_value is not enabled.
- Added pinned `json-syntax = "=0.13.1"`, default features disabled. Context7 supplied the parser/lexical-number model; version-specific docs.rs documentation confirmed the renamed `JsonValue`/`JsonParse` APIs, and actual compiler feedback confirmed object iteration yields `(key, value)` tuples. This maintained strict JSON parser distinguishes literal objects from lexical numbers without Serde's private tagged-map convention. No custom full JSON parser, private-token key escaping, dependency fork, or post-corruption heuristic was introduced.
- New public boundary: `settings::parse_json_preserving_objects(bytes: &[u8]) -> io::Result<serde_json::Value>`. It parses the complete document with json-syntax, constructs explicit serde_json Object/Array/String/Bool/Null nodes, and passes **only numeric literal text** to serde_json's precise numeric parser. The editable public tree remains `serde_json::Value`; all object keys, including both marker names, are ordinary user keys. ConfigService loads exclusively through this boundary. Save serializes the constructed tree directly without generic Value deserialization.
- A small pre-parse **resource guard**, not a grammar parser, counts containers outside quoted strings and caps nesting at 128 before constructing/dropping a recursive tree. JSON grammar, UTF-8, matching delimiters, string escape validation, and numeric validation are delegated to json-syntax. Tests exercise escaped quotes/backslashes and hundreds of literal brackets inside strings, the accepted 128 boundary, rejected 129 boundary, and 10000 nested arrays rejected before tree construction. Duplicate keys remain last-wins, matching the original editable-model behavior.

### Public AppSettings contract

`AppSettings::from_json(Value)` and `to_json() -> Value` keep their signatures. They operate directly on an already constructed tree without deserializing unknown objects again. Their rustdoc now explicitly says that unknown numeric/object preservation at the **byte input** boundary requires `parse_json_preserving_objects`; neither function can infer or repair corruption that another caller has already introduced by deserializing bytes through a generic Value visitor. Safe flow:

```rust
let value = settings::parse_json_preserving_objects(bytes)?;
let (settings, warnings) = settings::AppSettings::from_json(value);
let bytes = serde_json::to_vec_pretty(&settings.to_json())?;
```

Reparse such bytes through the same safe boundary, not generic `from_slice::<Value>`. Direct Value-tree use remains supported and is tested with literal marker keys. Formatting/object-key ordering are not promised; precise number literals and unknown object structure are retained. The parser bound is explicit; excessive nesting follows existing diagnostic/original-preserving recovery rules, not marker-specific rejection.

### Added regression evidence

1. `unrelated_edits_preserve_marker_objects_current_and_legacy`: ten payload shapes across **both** current and legacy documents, at direct unknown fields, nested arrays, and nested objects. Includes numeric-string marker, invalid/empty strings, numeric/null/object marker values, multiple keys with marker first and last, and RawValue-marker strings containing JSON text or invalid JSON. Each unrelated theme edit/reload must retain exact object/value structure and a neighboring oversized integer; current schema has no warning/unnecessary backup, while legacy backup matches exact original bytes.
2. `public_json_boundary_and_value_contract_preserve_literal_shapes`: escaped marker-key spelling, root marker objects, RawValue marker with invalid-JSON string, nested strings/arrays/null/bool, high-precision decimal, manual Value-tree normalization, and direct serialization/safe-boundary roundtrip.
3. `json_boundary_validates_syntax_and_bounds_nesting`: malformed/trailing JSON, invalid numbers and UTF-8, primitive values including oversized integer, bounded nesting, brackets/escapes within strings, and duplicate-key semantics.

The earlier **25 tests remain passing**, including exact current/legacy numeric literals, bounded known numeric normalization, mixed cleanup, Unicode/>300-unit native Windows destinations, actual sharing-denial replacement/retry, exact recovery backups, and storage/model rollback.

### Commands/results and scope

All commands used process-local `%USERPROFILE%/.cargo/bin` PATH and `RUSTUP_TOOLCHAIN=stable` on this Windows worktree; test I/O remains isolated under `%TEMP%/opencode`, without production preferences/config paths or test environment mutation.

- Red reproduction: `cargo test --lib unrelated_edits_preserve_marker_objects_current_and_legacy` — **failed as expected**, observed Number(123) versus the literal Object; explicit 90000ms timeout.
- Intermediate RawValue implementation: full library run — 26 passed / 2 failed on RawValue-marker literal cases, so the approach was discarded. Initial json-syntax integration also exposed an object-iterator API mismatch at compile time, corrected using the installed API. Neither intermediate implementation is claimed as passing.
- Final `cargo fmt`, `cargo test --lib`, `cargo clippy --lib -- -D warnings`, `cargo fmt --check` — **PASS, 28 tests passed / 0 failed**, no Clippy warnings. Test compile 1.47s, execution 0.15s; Clippy 1.56s. Background run had explicit 360000ms timeout and automatic completion, no polling.
- `git diff --check` — pass; lockfile inspected: 20 added packages for the syntax-parser graph, no existing pinned dependency version upgrades. Only Cargo.toml, Cargo.lock, owned src/settings.rs, and this report change in round 2.

Tradeoff: a dedicated maintained syntax parser and transient syntax tree/code map add dependency/build and load-allocation cost. Default serde integration is disabled; the public settings model is unchanged. Full-product size/memory/performance gates still require measurement when integrated; none are raised or claimed satisfied here. Existing concurrency and native integration limits above remain unchanged. Ready for the controller's fresh scoped rereview; no reviewer/subagents were spawned and nothing was pushed, merged, tagged, or published.
