# GpuRoute 1.1.0 candidate acceptance

**Release status: BLOCKED / NOT ACCEPTED. Do not merge, tag, publish or create a
draft release.** This ledger supersedes the earlier Task4 paragraph describing
a tag-triggered draft workflow. v1.0.3/main history and releases remain unchanged.

Binding requirements: [approved proposal](rust-1.1.0-approved-proposal.md) and
the user's [<150 MiB memory amendment](rust-1.1.0-memory-amendment.md).
Full sanitized measurements and hashes: [evidence JSON](rust-1.1.0-evidence.json).

## Local candidate

Final static-CRT candidate: **EXE 13,542,400 bytes**, complete runtime
**18,621,980 bytes** (both size gates PASS). EXE SHA256:
`DC1C67DDB766359015BB1BE1D0F8AD8758E06C25C066CDADE82AC9B31459ED26`.
ZIP: 4,207,064 bytes; installer: 5,020,693 bytes (real compile, 2.875 seconds,
exit 0; never executed). Full artifact hashes are in the evidence JSON.
No earlier probe, Task3 or intermediate dynamic-CRT hash is final evidence.
Artifacts stay ignored, not in Git.

| Gate | Result |
| --- | --- |
| Pinned Rust / format / tests / strict all-target Clippy / Release | PASS; 58 library +19 binary tests, one separately ignored manual diagnostic |
| Real x64 PE identity | PASS; FileVersion `1.1.0.0`, ProductVersion `1.1.0`, all seven original icon images embedded |
| Single EXE carries notices | PASS; pre-UI create-new-only `--export-notices NEW_FILE`, byte-for-byte export check |
| License inventory | PASS locally; 218 conservative resolved dependency packages, original font/root/std/installer notices, no Windows font redistribution |
| Branch workflow | PASS static validation; no tag requirement/trigger, contents read-only, no release action or write path; NOT remotely dispatched |
| Bounded process / negative contracts | PASS; 19 negative script cases, checked exits and owned-child timeout cleanup; installer guard rejects host execution |
| Final hardware + WARP samples | PASS; ten real-window mock-controller runs each, plus 100/1000/10000-row matrix and explicit native read-only settings scan |
| Idle private commit <150 MiB | PASS locally; hardware mean/max 148.27734375 MiB, WARP 122.19921875 MiB; narrow hardware margin, not a cross-host guarantee |
| Idle CPU <1% total-machine | PASS locally; hardware 0%, WARP 0.025708% over approximately 10.1 seconds each; observed deltas, not absolute-zero claims |
| GPU allocation evidence | MEASURED; PID-correlated dedicated/shared/committed values and separate adapter instances in evidence; not peaks |
| Production preferences/config preservation | PASS before/after hashes; no automated live writes or app actions |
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

Working-set maxima: hardware 116.03125 MiB, WARP 108.3203125 MiB. Four final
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
| High-DPI/UI-scale boundary, manual scrolling/input matrix | NOT PASSED; own-window capture attempt refused nonforeground desktop, no unrelated screen captured or input injected |
| Driver/render-init failure on unsupported systems | NOT PASSED natively; parser/controller/diagnostic unit contracts do not simulate a real failing driver |
| Independent Task4 and whole-branch review | PENDING controller review |

Read-only discovery found Hyper-V services and an existing running VM, **not an
approved disposable clean target**. No VM was created, booted, accessed or
modified. Windows Sandbox/WPA/PresentMon were not found; WPR exists, but no trace
session or privilege change was made. Existing elevated context is not evidence
of a valid input-to-present measurement protocol or permission to touch that VM.

The production installer retains its stable AppId. Its shortcuts explicitly use
`--live`; optional postinstall launch is unchecked and skipped silently. Bare
EXE remains mock preview; ZIP includes an explicit live launcher and README.
No production AppId installation or shortcut/postinstall action ran on this host.

## Reproduction and distribution notes

- [Packaging / isolated installer runbook](rust-1.1.0-installer-validation.md)
- [Third-party/runtime inventory and static CRT rationale](rust-1.1.0-third-party.md)
- [Unpublished candidate notes](release-notes-1.1.0-candidate.md)
- Local evidence: `artifacts/task-4-static-*`; earlier `task-4-complete-*`,
  `task-4-final-*` and Task3 outputs are superseded intermediate builds.

No push, dispatch, tag, merge, release/draft, system installation, GPU preference
write, production configuration write or real application action was performed.
Local success does not waive any row above.
