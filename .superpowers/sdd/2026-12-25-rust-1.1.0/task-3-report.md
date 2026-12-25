# Task 3 — Complete UI and jobs

**Status: DONE_WITH_CONCERNS.** Implementation, required local checks and measured size/memory gates pass. External acceptance gates listed below remain unverified. Work resumed in the retained `rewrite/1.1.0` worktree after a transport interruption; existing files and brief were read and reconciled, not restarted. Base: `9eb8f06`.

Final source commit: recorded by the repository commit containing this report (no other paths staged).

## Scope and implementation

Kept the pinned upstream eframe/wgpu D3D12 path and explicit CPU/WARP adapter selection. Preserved the original technical probe at `src/ui/probe.rs` behind its legacy explicit CLI. Existing domain, native adapters, `PreferenceService`, `ConfigService` and Task2 `ScanJob` remain the behavior authority; UI work calls those APIs.

| Area | Delivered behavior |
|---|---|
| Capabilities | Default demo uses `MemoryStore` and isolated preview settings. `--read-only` scans native inventory with writes disabled. `--live` is explicit. Automated controller smoke is preview-only; separate `--readonly-output` requires explicit read-only and performs no writes or shell actions. Banners distinguish all three. |
| Application table | Virtualized, fixed row height, responsive columns, icons, GPU preference, source/running state, size and clipped full path; hover details include publisher/version/source/raw preference. Identity is the full target, not basename or row index. Full-path copy is available. |
| Preferences | Default/high/power/specific GPU, all valid full IDs, unavailable existing adapter shown explicitly, quick and context actions, multi-select, reset versus full-record delete confirmation, confirmed-missing cleanup with per-record failure retention. Writes go through PreferenceService; failures preserve prior model and remain visible. Preview assignments survive refresh in memory. |
| Navigation | Unicode case-insensitive search over name/publisher/path, all/assigned/unassigned filters, Ctrl+F/Ctrl+K, F5, arrows, shift range, Ctrl+A, context selection. Input and scan/icon completion request repaint; no normal permanent 50 ms repaint loop. |
| Jobs/icons | Task2 scan runs behind a tagged bounded relay; progress, GPU warnings and completion are bounded/tagged. Stale/cancel/error does not replace the list. The owner joins Task2 before completion; UI nonblocking-joins owner. One icon worker, bounded channels, negative caching and 96-entry LRU; texture eviction frees texture IDs; close drains/cancels/joins cooperatively. |
| Settings | Chinese/English, system language default, system/light/dark, 80–150% scale, 11–20 px, actual enumerated installed UI/mono faces, hardware acceleration, actual renderer GPU, animation system/on/off. Appearance applies only after successful persistence; failed persistence rolls back. Font/renderer changes are saved and marked restart-required. Config diagnostics and recovery backup path are displayed. Existing arbitrary CJK system fallback is retained. |
| Smoke/diagnostics | Deterministic 100/1000/5000/10000 demo sizes; malformed and unknown adapter options; in-memory assign/reset/full-delete/failure/settings rollback/actual runtime animation scenario; real window capture and clean close. Separate actual read-only native scan/settings screenshot. Persistent startup failure diagnostics. |

Module map: `src/main.rs` startup diagnostics; `src/ui/startup.rs` CLI/capabilities/renderer; `src/ui/controller.rs` transactional state; `src/ui/jobs.rs` Task2 owner; `src/ui/icons.rs` worker/LRU; `src/ui/app.rs` UI/settings/lifecycle; `src/ui/probe.rs` technical probe; `src/platform/font.rs` bounded actual font mappings. UI module forbids unsafe; font mapping is the contained platform unsafe boundary. `ttf-parser = 0.25.1` was already transitively present and is now a direct pinned dependency.

## Verification

Final commands (Windows, stable toolchain):

```powershell
cargo fmt
cargo test --all-targets
cargo clippy --all-targets -- -D warnings
cargo build --release --bin GpuRoute
```

Results: 58 library tests passed, 1 existing manual native-discovery test ignored; 16 binary/UI/platform tests passed; strict Clippy passed; optimized build passed. Coverage includes transactional failures, stale/cancelled scan preservation, read-only/busy rejection, filter/selection/navigation, unknown adapter, mixed cleanup, actual egui theme/scale/font-size/animation runtime, actual font-face parsing and process lifetime, icon request/cache/late generation/texture release, and Task2 worker cancellation/join.

The final exact-build driver is ignored at `artifacts/task-3-verify.ps1`; full machine-specific evidence is ignored at `artifacts/task-3-final3/summary.json`. SHA-256: `8407D11AB8E96FE5EBE6DC388E0B8F118D86AE37AB8441C6EAFE1F5A658B2314`.

| Gate/evidence | Final result |
|---|---|
| EXE/runtime inventory | One file, `GpuRoute.exe`, 8,538,624 bytes; under 15 MiB EXE and 20 MiB full-runtime limits. No non-OS bundled runtime dependency was found. |
| 5,000-row real UI | 10 hardware and 10 CPU/WARP runs. Each exercises actual window, mock scan, search, assignments, reset, full-delete, injected write failure, settings rollback and runtime animation; captures screenshot and closes cleanly. Correct device type verified. |
| Hardware | NVIDIA Quadro P1000, `DiscreteGpu`. First-list-after-scan CPU submission median 4.75 ms (4.59–5.03); scan/commit median 60.88 ms (59.53–65.54); controller search median 4.66 ms (4.55–4.80); search-to-next-UI CPU interval median 6.51 ms (5.92–7.71). These are CPU/controller intervals, **not input-to-present latency**. |
| CPU/WARP | Microsoft Basic Render Driver, `Cpu`. First-list-after-scan CPU submission median 4.99 ms (4.75–6.14); scan/commit median 65.19 ms (62.59–79.78); controller search median 5.67 ms (4.66–7.58); search-to-next-UI CPU interval median 11.58 ms (6.04–12.49). Not input-to-present latency. |
| Idle resources | Actual hold-open 5,000-row UI, 10 one-second observations after scenario/screenshot. Hardware private committed max 145.29 MiB, working set 114.73 MiB; CPU/WARP private committed max 123.00 MiB, working set 107.18 MiB. Observed idle CPU: 0% hardware; 0.0257% total-machine / 0.3089% one-core CPU/WARP. 75 modules enumerated per process; paths and renderer identities are in ignored summary. No GPU allocation claim: it is not included in private commit and was not measured. |
| Other real screenshots | `hardware-0` Chinese/dark, `hardware-1` English/light, and corresponding `software-*` screenshots. `settings-readonly/application.png` is the actual settings page after a separate native read-only scan (79 rows, 114.06 ms scan/commit); no setting was saved. |
| Technical probe | Original explicit `--probe-output`/`--technical-probe` mode retained. The integrated EXE smoke does not touch production configuration/preferences. |

## Safety and remaining acceptance

No live preference writes, production configuration writes, real app launches, Explorer/graphics-settings opening or production cleanup were performed by automated smoke. Preview config and preference state are in memory. The only native discovery beyond the existing platform tests was explicitly invoked read-only inventory/preferences scanning; it does not persist changes. Nothing was pushed, merged, tagged or published.

Still needs external resources/manual acceptance: Windows 10, clean-machine runtime/prerequisite compatibility, multi-GPU adapter selection and full-ID routing on another topology, installer behavior, real interactive user actions in explicit live mode, and actual GPU memory allocation. The host is Windows 11 Pro 10.0.26200 x64, Intel i5-12400F/12 logical processors, NVIDIA Quadro P1000 plus Microsoft Basic Render Driver. Results are not generalized to other systems. The configured default `Segoe UI Variable Text` is not installed on this host; the app correctly reports that and loads actual `Segoe UI` plus `Cascadia Mono`. External acceptance and font availability remain concerns, not waived gates.

No user preference/configuration files or personal-path evidence are included in this report. The controller review and its preview-state correction are recorded below.

## Controller review and preview-state fix

Controller review found that the first mock scan seeded a temporary `MemoryStore` owned by the scan worker, while UI assignments use a separate controller-owned `MemoryStore`. Thus a first assignment after initial preview scan could discard unknown preference flags. On successful preview completion, non-empty scanned preference records are now copied into the controller's isolated memory store before the list is committed. The sync path explicitly refuses a non-memory store, so a Preview/Native capability mismatch cannot reach native writes. Added regressions verify first-assignment preservation of `AutoHDR` and another unknown flag, and fail-closed behavior with a native read-only store. This issue was limited to preview state; production live-mode service already reads authoritative storage.

Final source validation after this fix:

- `cargo fmt`; `cargo test --all-targets`: 58 library passed, 1 manual native-discovery test ignored, 18 UI/platform passed; strict all-target Clippy passed.
- Release EXE re-built and exact-build `artifacts/task-3-verify.ps1` rerun to ignored `artifacts/task-3-final5/`. 10/10 hardware (NVIDIA Quadro P1000 / DiscreteGpu) and 10/10 CPU/WARP (Microsoft Basic Render Driver / Cpu) actual-window scenarios passed; 100/1000/5000/10000 demo sizes, read-only native settings view, screenshot capture and safe close passed. Chinese/dark and English/light screenshots inspected.
- Exact final EXE: 8,540,160 bytes, runtime total 8,540,160 bytes, SHA-256 `64D37E72F04CD8C9DC42B115973EA68DAB07BD86B04EDD68AAB23683993C74EA`; size gates pass. Exact-build 10-second idle observation maximum private commit: 147.93 MiB hardware and 125.10 MiB CPU/WARP. Hardware passes the approved <150 MiB target with narrow headroom; this single host/sample set is not a cross-machine guarantee. GPU memory remains unmeasured.
- Final CPU/controller measurements are in `artifacts/task-3-final5/summary.json`; they remain explicitly not input-to-present latency. Windows 10, clean machine, other GPU topology, installer, and interactive live actions still need external acceptance. The configured default UI font remains unavailable on this host and correctly falls back to installed Segoe UI/Cascadia Mono.

The earlier Task3 commit `f066c2f` contains the initial UI integration. Preview-state correction and tracked progress updates are in local commit `072f0a4`; this detailed SDD report remains an ignored local artifact. No push/merge/tag/release was performed.
