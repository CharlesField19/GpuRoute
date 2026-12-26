# Coordinated final-review fix wave

Base `795fc4d`, isolated `rewrite/1.1.0`. No delegation.
**DONE_WITH_CONCERNS; release remains BLOCKED / NOT ACCEPTED.** All nine
confirmed findings addressed and locally regression-tested. The local owned
commit `b4f2a13` is the re-review target; no controller ledger
or SDD progress file was staged.

## Finding map

| Finding | Fix and regression coverage |
| --- | --- |
| F1 HIGH: menu changes write targets | `src/ui/app.rs`: context-owned target/selection snapshot at secondary click; menu rendered independently of virtual rows; global context-menu, secondary-click, busy and confirmation-dialog input ownership. RawInput tests send secondary-click, Ctrl+A/arrows, scroll/filter, actual GPU-menu click and clipboard click. Launch/location tests emit intercepted intents only, never external actions. |
| F2: persisted synthetic renderer | Actual native renderer inventory is separate from mock routing adapters. Persist rejects newly selected IDs absent from real inventory. Isolated ConfigService save/reload resolves through the startup helper; synthetic ID rejected without creating a file. Real persisted-preview restart exposed two DX12 entries with the same full PCI identity and distinct LUIDs. `src/platform/renderer.rs` now matches the full PCI identity, coalesces identical LUIDs and resolves duplicate IDs only to a sole desktop-attached match. It refuses unresolved ambiguity or mismatched PCI identity; no persisted LUID or silent fallback. Pin/native tests cover duplicate/no/unique-desktop outcomes. |
| F3: virtual stride | Parent allocates exactly once per row. Cell widgets live in a non-parent-advancing child. Actual egui row rectangles tested at five offsets, 11/20 fonts. |
| F4: virtual identity migration | Name hit targets use explicit AppIdentity IDs; GPU IDs are scoped to identity. Retained menu owns targets even if origin scrolls/filters out. Tests compare IDs across filtering and actual menu actions after virtualization. |
| F5: inherited clipping | Cell clip intersects the inherited scroll clip. Opening pointer events outside the scroll clip cannot use egui proximity hit-testing to open clipped combos. Actual boundary clip/hit tests cover 11/20 fonts. |
| F6: quadratic bulk work | Controller snapshots target indexes in one identity-membership pass, incrementally processes bounded chunks (native one record/frame, mock 32), reports progress/cancel, preserves failed records and filters once at completion/cancel. Filter/search controls are disabled during the batch so UI clicks cannot force intermediate refilters; cancellation retains completed writes. Single actions avoid building a full identity map. 5000-row assignment/deletion mixed-denial tests plus actual header Ctrl+A/High/filter click/Cancel input test. No preemption claim for a synchronous OS call. |
| F7: header overflow | Search/filter bar wraps and search width is bounded by available width. Actual header rectangles checked at min viewport, 80/150% scale and 11/20 font extrema in English. |
| Task4 identity | Inno raw production declaration unchanged. Literal expansion contract preserves TWO effective closing braces; disposable verifier uses exact effective `_is1` key for fresh/install/uninstall checks. No installation. |
| Task4 evidence correlation | New common identity checks enforce complete stage/UI/ZIP path/hash/size sets and standalone equality. Compile wrapper binds runtime manifest, compiler/script hashes, invocation, checked success and result installer hash/size. Export validates all correlation before writing. Synthetic positives and mixed-build/unsafe-ZIP/stale-installer negatives. |

## Safety and authority

Read binding proposal/amendment, both reviews, task3/task4 briefs/reports and
actual code first. Context7 egui docs explicitly served 0.31.1; inspected the
pinned registry source (`Ui::new_child`, `ScrollArea::show_rows`, context-menu
state/Response). Consulted Context7 wgpu 24.0.5 and Microsoft DXGI docs, then
read the pinned HAL callback/COM descriptor code before adding a narrow,
read-only platform bridge. Consulted Context7 .NET ZIP docs and Inno primary constants
documentation (opening `{{` only is escaped; closing braces are literal).
No renderer/font/license/CRT/resource features removed. No production settings
or GPU preference writes, real app actions, installation, VM access, remote
operations or publishing. Sandbox unit tests and isolated temporary config only.

## Verification and outputs

| Command (from the rewrite worktree) | Final result |
| --- | --- |
| `cargo fmt --check` | Exit 0 |
| `cargo test --locked --all-targets` | Exit 0; 58 library + 32 binary tests passed, one pre-existing manual native discovery test ignored; `artifacts/scoped-final-tests.log` |
| `cargo clippy --locked --all-targets -- -D warnings` | Exit 0; `artifacts/scoped-final-clippy.log` |
| `cargo build --locked --release --bin GpuRoute` | Exit 0; final SHA below; `artifacts/scoped-final-release.log` |
| `./artifacts/task-4-tools-verified/actionlint/actionlint.exe -shellcheck= -pyflakes= .github/workflows/release.yml` | Exit 0; all PowerShell scripts also parsed successfully. Rechecked pinned Inno package/compiler and actionlint archive hashes; extracted actionlint bytes matched its pinned archive entry. No tool redownload. |
| `./scripts/test-candidate-contracts.ps1 -Output artifacts/scoped-final2-contracts` | 21 general negative cases + 24 same-build negatives, positive complete identity and literal Inno expansion contracts; `artifacts/scoped-final2-contracts/contracts.json` |
| `./scripts/update-embedded-notices.ps1 -WorkDirectory artifacts/final-fix-notices-check -Check` | 218 resolved packages; embedded license payload exact; `artifacts/final-fix-notices-check.log` |
| `./scripts/test-renderer-restart.ps1 -Exe <staged EXE> -ExpectedHash <final SHA below> -NativeAdapterId '10DE&1CB1&11BC10DE' -Output artifacts/scoped-final2-restart` | Two supported exact-ID starts, missing exact-ID refusal, explicit temporary WARP recovery; own windows closed; all isolated settings hashes unchanged. |
| `./scripts/package-candidate.ps1 -Output artifacts/scoped-final2-candidate` | Passed PE/resource/imports, full notice export and size gates, complete ZIP stream hashes plus extracted manifest comparison, staged/ZIP hardware smoke. Exact stage and ZIP WARP smokes also passed. |
| `./scripts/compile-candidate-installer.ps1 -Compiler ./artifacts/task-4-tools-verified/inno-portable/ISCC.exe -ExpectedCompilerHash F02FA0E5F237B47D7ED1EDAE9B991866EC94FE02AF61EB6A73E94F92FE8E0604 -PackageDirectory artifacts/scoped-final2-candidate` | Passed actual Inno 6.7.4 compile, exit 0, 3035.4227 ms; record binds exact resolved paths, current script and pinned compiler. No install. |
| `./scripts/verify-final-ui.ps1 -Exe <staged GpuRoute.exe> -ExpectedHash <final SHA below> -RuntimeDirectory <staged GpuRoute> -Output artifacts/scoped-final2-ui -Samples 10` | 10/10 hardware, 10/10 WARP, 5000 mock rows; both idle observations and no failed local gates. |
| `./scripts/verify-candidate-matrix.ps1 -Exe <same staged EXE> -ExpectedHash <same SHA> -Output artifacts/scoped-final2-matrix -IncludeReadOnly` | 100/1000/10000 on both backends, explicit native read-only scan (79 rows, 177.092 ms, no settings saved). |
| `./scripts/export-acceptance-evidence.ps1 -UiSummary artifacts/scoped-final2-ui/summary.json -PackageDirectory artifacts/scoped-final2-candidate -Contracts artifacts/scoped-final2-contracts/contracts.json -ToolProvenance artifacts/task-4-tools-verified/provenance.json -Output artifacts/scoped-final2-evidence-current.json` | Passed exact-path/script/compiler/result correlation before sanitizing. Tracked copy: `docs/rust-1.1.0-evidence.json`. |

Intermediate diagnostics were not used as acceptance evidence. Initial raw
input tests exposed proximity hit testing and test-frame timing issues; fixed
and reran. The first compile produced an installer file but failed closed on a
null redirected child exit code, leaving no compile record. Keeping the owned
process handle fixed that issue; explicit redirected success/nonzero tests and
the new immutable output directory prove the final wrapper run.

The first real isolated renderer restart failed by name ambiguity; a follow-up
strict full-ID trial also failed closed before startup. Read-only native DXGI
diagnostic (`artifacts/final-fix-dxgi-diagnostic.log`) showed two same-ID
hardware entries, only one with an attached desktop output. This distinct
LUID case is not treated as duplicate handles or evidence of two physical GPUs.
The selectable full ID now has a deterministic, documented and tested rule;
auto/WARP and routing storage paths were not changed. A prior R4 close attempt
timed out while the preview was starting; the scoped driver allows three
seconds to render and a bounded owned-window close retry. The authoritative
`artifacts/scoped-final-restart/restart.json` records two supported exact-ID
starts, unavailable-ID refusal, explicit WARP recovery and unchanged isolated
settings bytes on the final release hash.

The final2 flow retained the `scoped-final-{tests,clippy,release}.log` filenames
for Rust validation; no `scoped-final2-` counterparts exist for those three logs.
The authoritative same-build package/UI run is `artifacts/scoped-final2-*`; the 10+10
sample was rerun after product-source changes and the UI evidence-path
sanitizer. The later export-only edit added an accurate driver-failure external
gate and does not alter package or UI measurements.

## Exact final build and local observations

| Asset | Bytes | SHA-256 |
| --- | ---: | --- |
| Staged/tested and standalone EXE | 13,557,760 | `D6655189590DF52BF85255A7719D1C92CB3401501701C6A1925CBCEFE6E7222A` |
| Portable ZIP | 4,211,530 | `835AE0B64527144F5A9FAD522D6ECFC4B3336A9673B52CE9886155DED1965E24` |
| Compiled installer (not executed) | 5,024,023 | `8B1B2C554D5CE525452BF6A6EEBE6D3C4266E7F1BBC4AEF8CFF55AE23644661E` |
| Package runtime manifest JSON | — | `C5A40C76ABD868A284AE1B59DD9C845DCCF37DC4C88BCC4DDF29FDA2F234121E` |

Complete runtime: **18,637,340 bytes**. EXE ≤15 MiB and runtime ≤20 MiB pass.
PE x64, FileVersion 1.1.0.0, ProductVersion 1.1.0, seven original icon images;
static CRT guard and PE checks unchanged. Full 4,754,943-byte notices payload
embedded and exported byte-for-byte, readable loose notice and provenance
files counted; no Windows fonts redistributed. Compile script SHA256
`B4A871DE11CD9EDDCB1D77E6937DDA1A59105C526DF213E99FDF5B73FBD15B24`.
Compile args bind the resolved staged runtime/output directories, version,
output basename and `installer/GpuRoute.iss`; sanitized argv in tracked JSON.
This is engineering correlation, not signing or installer lifecycle approval.

Reference host: Windows 11 Pro 10.0.26200 x64, i5-12400F (12 logical CPUs).
Hardware NVIDIA Quadro P1000 / DiscreteGpu; WARP Microsoft Basic Render Driver
/ Cpu. Each 5000-row idle run: 5s settle, ten 1s private/working-set samples,
no discarded observations or subtracted overhead. Private commit max
**146.0859375 MiB hardware / 125.84765625 MiB WARP**, both <150 MiB;
working-set maxima 115.58984375 / 108.83203125 MiB. Observed CPU deltas 0% of
machine and one core over 10104.7896 / 10113.6030 ms, respectively (not an
absolute-zero claim). Hardware private-commit margin about 3.91 MiB; not a
cross-machine guarantee.

| Warm-cache CPU/process metric (ms) | Hardware median / P95 | WARP median / P95 |
| --- | ---: | ---: |
| First UI callback | 230.3858 / 236.5519 | 212.60975 / 215.5987 |
| First list CPU from scan ready | 7.10325 / 7.3931 | 8.0427 / 8.906 |
| Scan commit | 61.4484 / 63.5395 | 68.14515 / 81.8625 |
| Search controller | 4.6325 / 4.6674 | 4.6412 / 4.7791 |
| Search through next UI CPU | 6.2663 / 7.0226 | 7.212 / 8.8426 |
| Process through scenario, screenshot and clean exit | 2461.6058 / 2474.1097 | 2617.0609 / 2649.4599 |

CPU callback/controller markers are **not** input-to-present, first-interactive
latency or native search SLO. Process duration includes scenario/screenshot/exit.
Separate PID-correlated WDDM observations (bytes and instance values) are retained
in `artifacts/scoped-final-evidence.json`. These are overlapping counters, not
additive with process private commit and not GPU peaks.

Inspected Chinese-dark/English-light hardware/WARP screenshots plus read-only
settings screenshot. List controls are clipped at the footer boundary; CJK,
long-path truncation, current/unknown GPU labels and actual renderer identity
show. Default unavailable UI font explicitly falls back to Segoe UI / Cascadia
Mono. No native high-DPI screen/input injection or manual scroll claim.

## Remaining unpassed gates

Windows 10 22H2 and clean Windows 10/11 runtime/prerequisite compatibility;
fresh/actual v1.0.3 onedir upgrade/uninstall and Qt/Python sidecar ownership;
multiple physical GPUs with authorized live routing/restoration; manual/high-DPI
scroll/input; actual first-interactive/present/search latency and cold-cache
distribution; real driver failure. Independent scoped re-review of
`b4f2a13..32f2a8c` passed all six reopened items; see
`final-fix-rereview-32f2a8c.md` for evidence and remaining test gaps.
No new production-data snapshot claimed: only isolated
mock/temp-config and explicit native read-only runs were used. No production
preferences/configuration were written; no app actions, host product AppId
installation, system installation, VM access, remote operation, push, merge,
tag or release/draft. Existing unpassed gates are not waived.

## Scoped re-review follow-up — base `b4f2a13`

Only the five reopened findings and the scan-warning regression were changed.
F3, F4, F7 and the raw/effective production AppId were not reimplemented.

| Finding | Scoped fix and regression |
| --- | --- |
| F1 — full-frame input ownership | `Application::update_frame` is shared by eframe and the RawInput tests. The header, footer, settings and row controls cannot accept background input while the frozen context menu or a confirmation owns it. Dismissal remains owned across the matching release. Confirmations are egui Modals with focus cleared when opened. `production_menu_dismissal_and_dialog_keyboard_cannot_write_behind_overlay` drives real secondary click, outside High press/release, delete-dialog Tab/Enter, then explicit Confirm; it checks the in-memory store. |
| F2 — real selector and recovery | `platform/renderer.rs` shares the exact DX12 selector between startup and Save. Save checks a newly enumerated backend against a temporary, unconfigured surface for the actual app window. Exact identity resolves before surface support is tested. `DXGI_ERROR_NOT_FOUND` means exhaustion; descriptor/enumeration failures leave output status unknown, never headless. Duplicate exact IDs with unknown status cannot prove a unique desktop-attached choice. Tests cover ambiguity, unsupported exact match (no substitution by a compatible sibling), and refusal to save an unvalidated exact ID. `scripts/test-renderer-restart.ps1` checks supported restarts, refusal of an unavailable exact ID and explicitly requested, temporary WARP recovery, with isolated settings bytes unchanged. |
| F5 — clipped trigger edges | Every trigger rejects button events outside the inherited scroll viewport even when an unrelated popup is open. Popup content retains its separate input area; modal/busy state still blocks its mutations. `production_combo_clips_both_edges_when_another_combo_is_open` checks both clipped trigger responses and selects from an actual popup to verify the action still works. |
| F6 — cancel/close before queued mutation | The active batch is stepped only after the frame resolves UI input. A primary press on the Cancel button owns the release, including if cancel removes that button from layout. A close request marks cancellation before any chunk. `production_cancel_or_close_owns_last_queued_record_and_keeps_scan_warning` uses native one-record scheduling over an in-memory store: exactly one mutation completes, the last queued record is unchanged, and there is one terminal refilter. |
| Compile evidence | The wrapper and verifier use the same exact argv builder. Runtime/output roots and script location must match the resolved package under test and current repository script; script bytes must match the compile record. The accepted compiler pin must agree with the compile record and supplied retained Inno provenance before path sanitization. New negatives cover jointly substituted roots, the wrong script path/hash, and compiler/submitted provenance changed separately or together. No package relocation by editing the record. |
| Low — warnings | The controller preserves discovery warnings across mutations and reports per-record operation failures separately. The actual combo preference-change test verifies a scan warning survives a successful single change. |

The automated tests use mock storage and isolated preview or explicit native
read-only diagnostics. They do not establish manual DPI/input, native presentation
latency, real driver failure, clean-machine compatibility, native installer
lifecycle, or multiple-physical-GPU/live routing acceptance.
