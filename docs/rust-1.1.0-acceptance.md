# GpuRoute 1.1.0 candidate acceptance

**Release decision: user-authorized publication with unverified external gates.**
After reviewing the outstanding gates and estimated validation time, the user
explicitly instructed “直接发布”. This supersedes the earlier all-gates-before-
publication condition, but does not turn unperformed tests into passes. See
[release authorization](rust-1.1.0-release-authorization.md). v1.0.3/main history
and existing releases remain unchanged; v1.1.0 is tagged from the rewrite branch.

Binding requirements: [approved proposal](rust-1.1.0-approved-proposal.md) and
the user's [<150 MiB memory amendment](rust-1.1.0-memory-amendment.md).
Full sanitized measurements and hashes: [evidence JSON](rust-1.1.0-evidence.json).

## Local candidate

Final scoped re-review static-CRT candidate: **EXE 13,557,760 bytes**, complete runtime
**18,637,340 bytes** (both size gates PASS). EXE SHA256:
`D6655189590DF52BF85255A7719D1C92CB3401501701C6A1925CBCEFE6E7222A`.
ZIP: 4,211,530 bytes; installer: 5,024,023 bytes (real compile, 3.035 seconds,
exit 0; never executed). Full artifact hashes are in the evidence JSON.
No earlier probe, Task3, Task4 `DC1C67DD…` or intermediate build is final evidence.
Artifacts stay ignored, not in Git.

| Gate | Result |
| --- | --- |
| Pinned Rust / format / tests / strict all-target Clippy / Release | PASS; 58 library +32 binary tests, one pre-existing manual native discovery test ignored |
| Scoped re-review fixes | All six reopened items passed independent scoped review of `b4f2a13..32f2a8c`; controller rerun: 58 library + 32 binary tests passed, one manual diagnostic ignored |
| Actual egui input/layout coverage | Production-frame regressions for modal dismissal on High, Tab/Enter, both clipped edges with an unrelated combo open, and Cancel/close with one record left; existing frozen-target/layout tests retained. Not native manual acceptance. |
| Renderer persistence and recovery | Save and startup share the surface-aware DX12 selector. Two supported exact-ID restarts; missing-ID startup refuses fallback; explicit WARP recovery succeeds without changing isolated settings. Duplicate IDs require known topology; no multi-GPU acceptance claim. |
| Real x64 PE identity | PASS; FileVersion `1.1.0.0`, ProductVersion `1.1.0`, all seven original icon images embedded |
| Single EXE carries notices | PASS; pre-UI create-new-only `--export-notices NEW_FILE`, byte-for-byte export check |
| License inventory | PASS locally; 218 conservative resolved dependency packages, original font/root/std/installer notices, no Windows font redistribution |
| Branch workflow | PASS static validation; no tag requirement/trigger, contents read-only, no release action or write path; NOT remotely dispatched |
| Bounded process / negative contracts | PASS; 21 process/safety +24 same-build/ZIP/installer negatives, including jointly swapped invocation roots, wrong script and wrong compiler provenance |
| Distribution/build correlation | PASS; standalone=stage/UI hash, complete ZIP/runtime inventories match; before sanitizing, the export checks the exact compile paths, current script bytes, pinned compiler provenance and installer result |
| Final hardware + WARP samples | PASS; ten real-window mock-controller runs each, plus 100/1000/10000-row matrix and explicit native read-only settings scan (79 rows, 177.092 ms) |
| Idle private commit <150 MiB | PASS locally; hardware max 146.0859375 MiB, WARP 125.84765625 MiB; not a cross-host guarantee |
| Idle CPU <1% total-machine | PASS locally; both 0% observed over approximately 10.1 seconds each; observed deltas, not absolute-zero claims |
| GPU allocation evidence | MEASURED; PID-correlated dedicated/shared/committed values and separate adapter instances in evidence; not peaks |
| Production data safety | No production write/action path invoked; no new preservation-hash claim. Isolated tests and explicit native read-only matrix only |
| Installer native lifecycle | **NOT PASSED**; compilation/static contracts are not installation acceptance |

The final verifier holds a read-sharing-only EXE lock throughout, verifies its
SHA256 before each sample and at completion, requires at least ten runs **per** hardware
and CPU/WARP backend, checks exact rows/scenario/version/renderer/screenshot/clean
exit, and accounts for every supplied runtime file including embedded and loose
notices. Statistics use arithmetic median and nearest-rank P95 (`ceil(.95*n)`).

Timing markers are **CPU callback/list/controller measurements only**, not first
interactive, scan-to-visible completion, real keyboard debounce/search latency
or input-to-present. Samples use warm OS/driver/file caches; first observed is
not a cold boot. Private commit and working set are distinct; no overhead or
GPU allocation is subtracted. WDDM PID-correlated GPU dedicated/shared/committed
counters are separate overlapping observations, not peak or additive RAM.

| Warm-cache CPU/controller metric (ms) | Hardware median / P95 | WARP median / P95 |
| --- | ---: | ---: |
| First UI callback | 230.386 / 236.552 | 212.610 / 215.599 |
| First list from ready | 7.103 / 7.393 | 8.043 / 8.906 |
| Scan commit | 61.448 / 63.540 | 68.145 / 81.863 |
| Search controller | 4.633 / 4.667 | 4.641 / 4.779 |
| Search through next UI CPU | 6.266 / 7.023 | 7.212 / 8.843 |
| Process through scenario/screenshot/clean exit | 2461.606 / 2474.110 | 2617.061 / 2649.460 |

These are warm-cache CPU/controller markers, **not** input-to-present or actual
first-interactive latency. Working-set maxima: hardware 115.58984375 MiB, WARP
108.83203125 MiB. Four final
hardware/WARP Chinese-dark/English-light screenshots were visually inspected:
Chinese glyphs, selected row, explicit missing-GPU labels and truncated long
paths render on both backends; list-bottom clipping is visible at the viewport
edge. Native read-only settings show the actual renderer and explicit font
fallback to Segoe UI/Cascadia Mono. These observations do not pass accessibility,
high-DPI, manual scrolling or native input latency acceptance.

## Mandatory gates still unpassed

| Gate | Status and required resource/action |
| --- | --- |
| Windows 10 22H2 x64 | UNAVAILABLE; run the exact candidate on an approved test system |
| Clean Windows 10/11 prerequisites | UNAVAILABLE; OS/driver directory origins and PE imports are not clean-machine proof |
| Fresh / actual v1.0.3 upgrade / uninstall | UNAVAILABLE; approved disposable VM/snapshot and verified actual old installer required |
| Old Python/Qt sidecar residuals | NOT ACCEPTED; v1.0.3 installer used onedir payload; exact owned-file inventory/cleanup review required, no broad directory deletion |
| Multiple physical-GPU routing / live actions | UNAVAILABLE; authorized hardware fixture and restoration plan required; WARP is not a second physical GPU |
| First interactive / input-to-present / 5000-row interactive / search SLO | NOT MEASURED; real input/presentation correlation required, not existing CPU markers |
| High-DPI/UI-scale boundary, manual scrolling/input matrix | NOT PASSED natively; new headless RawInput/layout regressions do not replace external high-DPI/manual scroll acceptance; no new desktop input injection |
| Driver/render-init failure on unsupported systems | NOT PASSED natively; parser/controller/diagnostic unit contracts do not simulate a real failing driver |
| Independent scoped re-review | PASS for all six reopened implementation items; report-log paths corrected. Component-frame coverage, Settings Save/restart, DXGI failure injection and independent rebuild limitations remain; external acceptance remains separate |

Read-only discovery found Hyper-V services and an existing running VM, **not an
approved disposable clean target**. No VM was created, booted, accessed or
modified. Windows Sandbox/WPA/PresentMon were not found; WPR exists, but no trace
session or privilege change was made. Existing elevated context is not evidence
of a valid input-to-present measurement protocol or permission to touch that VM.

The production installer retains its exact raw declaration and historical effective
AppId (two closing braces); see the runbook's escaping/uninstall-key contract.
Its shortcuts explicitly use
`--live`; optional postinstall launch is unchecked and skipped silently. Bare
EXE remains mock preview; ZIP includes an explicit live launcher and README.
No production AppId installation or shortcut/postinstall action ran on this host.

## Reproduction and distribution notes

If a saved exact GPU becomes unavailable, startup refuses to substitute another
GPU and explains recovery in `%TEMP%\opencode\gpuroute-preview\startup-error.txt`.
Run the same executable in the same mode with `--software` to use WARP for that
session without rewriting the saved choice. In Settings, explicitly save Auto
or another supported choice, then restart without `--software`. If the chosen
hardware is still unavailable, startup continues to fail closed.
To reproduce the isolated recovery test, run
  `scripts/test-renderer-restart.ps1` with the staged `-Exe`, its `-ExpectedHash`,
the full `-NativeAdapterId` of the test machine's supported GPU, and a new
`-Output` directory. The script runs preview only and closes only its own windows.

- [Packaging / isolated installer runbook](rust-1.1.0-installer-validation.md)
- [Third-party/runtime inventory and static CRT rationale](rust-1.1.0-third-party.md)
- [Unpublished candidate notes](release-notes-1.1.0-candidate.md)
- Local final evidence: `artifacts/scoped-final2-candidate/`,
  `artifacts/scoped-final2-ui/summary.json`, `artifacts/scoped-final2-matrix/matrix.json`,
  `artifacts/scoped-final2-restart/restart.json`,
  `artifacts/scoped-final2-contracts/contracts.json`, and
  `artifacts/scoped-final2-evidence.json`. Complete mapping is in
  `.superpowers/sdd/2026-12-25-rust-1.1.0/final-fix-report.md`.

No push, dispatch, tag, merge, release/draft, system installation, GPU preference
write, production configuration write or real application action was performed.
Local success does not waive any row above.
