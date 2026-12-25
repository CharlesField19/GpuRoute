# GpuRoute 1.1.0 execution ledger

Approved plan: docs/superpowers/plans/2026-12-25-rust-1.1.0.md
Baseline: dd1f921 / v1.0.3. Branch: rewrite/1.1.0.

## Isolation

- Native worktree: `C:/Users/hc/.local/share/opencode/worktree/ee93cce76ac2fd72878ea5fa6544627d9668965d/GpuRoute-1.1.0`.
- Requested sibling entry: `C:/Users/hc/Downloads/GpuRoute-GitHub/GpuRoute-1.1.0` (junction to native worktree).
- Original checkout remains on main and untouched.

## Environment

- Rust exists in `%USERPROFILE%/.cargo/bin` but is not on the harness PATH. Use explicit paths or process-local PATH only.
- rustc 1.101.0, x86_64-pc-windows-msvc; Visual Studio Community 2026 MSVC compiler present.
- Implementation starts with the rendering/size gate; no real preference writes authorized for automated checks.

## Rulings

- Use the native managed worktree plus a sibling junction rather than manually create an untracked worktree.
- Evaluate actual Windows CPU/WARP rendering before committing to a GPU-only backend. No fake compatibility toggle.
- Missing Windows 10/clean-machine/multi-GPU resources remain acceptance blockers. Local work is currently limited to memory investigation and validation/evidence fixes; this is not authorization to expand migration.

## Phase 0 evidence (2026-12-25; baseline)

- Reference machine: Windows 11 Pro 10.0.26200 x64; Core i5-12400F; NVIDIA Quadro P1000, driver 32.0.15.8299. Oray indirect display driver is installed. This is not a clean machine or multi-GPU routing test.
- D3D12 + WARP candidate is a real native EXE: 7,542,784 bytes in the first validated build. CPU mode reports `Microsoft Basic Render Driver / Cpu`, not a hardware adapter with a cosmetic checkbox.
- 10 hardware and 10 CPU screenshot/worker/exit probes passed. Chinese system msyh.ttc is legible in both screenshots. Font stays on Windows, not redistributed or downloaded.
- Hardware first UI CPU submission: first observed 593.6 ms, other samples 255.3–262.7 ms. CPU mode 215.8–234.9 ms. Initial 5000-row visible-region CPU submission 0.28–0.87 ms. These are NOT input-to-present benchmarks and do not yet prove the final startup/search requirements.
- Initial wgpu defaults used 766.8 MiB hardware / 511.8 MiB CPU private commit. Resource allocation hints, limiting D3D12's descriptor heap to 4096 entries, and sharing one read-only memory-mapped CJK font materially reduced this.
- Baseline single-backend D3D12: 127.9 MiB private / 102.5 MiB working set hardware (`idle-dx12-mapped-font.json`); 103.6 MiB private / 88.5 MiB working set CPU (`idle-software-latency1.json`). These were separate observation windows. Idle CPU <0.02% of total machine in those 10-second observations. These memory results DO NOT meet the provisional <100 MiB target. File-backed font pages and GPU resources are not hidden in a private-commit claim; report working set separately. GPU allocation metrics still require measurement.
- glow was actually built and measured (about 159.6 MiB private), Vulkan about 186.6 MiB; neither improves this reference machine. Those experimental backends were removed again rather than unnecessarily distributed.
- All loaded modules observed were from Windows/driver directories apart from GpuRoute.exe; no Python, Qt, WebView or app-local DLL loaded. This does not establish clean-machine runtime compatibility.
- Final optimized probe revalidated: 7,552,512 bytes (7.203 MiB), SHA256 `22669B233054DCF8C344880597ED1B4155AA9D39C65E8E045B190FC61B896CDD`. Hardware 10/10 and CPU 10/10 genuine screenshot/worker/exit probes pass again; both latest Chinese screenshots visually inspected. First UI CPU-submission median / nearest-rank P95: hardware 226.0 / 252.5 ms, CPU 208.5 / 210.5 ms; final first visible-region CPU submission 0.29–0.34 ms. Disk/driver caches were warm: not a clean boot/cold-start test.
- `cargo fmt`, strict Release Clippy (`-D warnings`), optimized build and two native read-only-font mapping/lifecycle tests pass. No production preferences were touched.
- Raw local evidence: `artifacts/phase0-final/summary.json`, hardware/software `chinese.png`, `artifacts/idle-*.json`. Repro scripts are checked in; full artifacts remain ignored; a compact evidence archive is checked into docs.

Corrected ruling (Task 0 review, 2026-12-25): local size, Chinese and true CPU-rendering feasibility passed, but **Phase 0 is not complete for expansion**. The binding approved proposal §1 requires stopping expansion and reporting when size/time/memory targets cannot be met; §8's specific stop conditions do not override that earlier requirement. Private commit of 127.9/103.6 MiB remains above the <100 MiB target. No domain/persistence migration, scanner or full product UI may start until this block is resolved with evidence or the user explicitly authorizes a revised direction. Only memory investigation and validation/evidence fixes may continue. Startup/search end-to-end timing and external-platform acceptance also remain unproven; no gate is silently waived and no merge/release is authorized.

## Bounded memory investigation outcome

- Identity-enhanced baseline remeasurement: hardware 135,000,064 private bytes; CPU 107,311,104 private bytes. Separate working sets and same-build adapter correlation are preserved in `artifacts/idle-fix1-{hardware,software}.json`; no overhead was subtracted.
- A worktree-local experimental egui-wgpu patch released unselected adapters (each retained a native D3D12 device). Genuine CPU rendering remained intact; format/Clippy/build, two mapping tests and 20 native probes passed. Hardware private average/max still **109.23/113.11 MiB**, CPU **28.34/53.99 MiB**. Both Chinese screenshots were checked. This improves memory substantially but does not pass the joint <100 MiB gate.
- Delayed one-shot GPU completion/cleanup did not help: hardware average/max **110.08/113.96 MiB**, compared with same-build unpolled **108.27/112.15 MiB**. Hardware remained **108.05 MiB** at 31–40 seconds of natural settling. Early samples were not discarded to manufacture a pass. CPU polled average/max **29.08/55.13 MiB**.
- These are probe results, not final product memory guarantees. GPU memory and broader platform acceptance are still unverified.
- Failed experimental code/vendor/Cargo changes were removed by their owner; baseline source is restored. Complete candidate source, staged binaries, hashes, screenshots and measurements remain under `artifacts/memory-adapter-retention-20261225/` and `artifacts/memory-poll-20261225/`. No global Cargo cache source or stable checkout was modified.
- **Expansion remains blocked.** A user decision is required before changing the approved memory target or switching to the proposal's alternative UI path. Full Rust product migration has not started; v1.0.3 remains unchanged and usable.

## Explicit user decision (supersedes expansion hold)

The user selected **<150MiB private commit and continue egui migration**, after being shown the unresolved100MiB gate. See `rust-1.1.0-memory-amendment.md`. Only this target changes; every other requirement remains. The local technical gate is now sufficient to continue implementation, NOT to merge/release or declare full product acceptance. Independent code/script review is clean after fix1; full-application memory and unavailable-platform checks stay on the final acceptance checklist.

## Task1 core and persistence complete

- Typed application/path identities, GPU preference parser/build/service and mock storage implemented. Latest unknown flags are reread before assignment; model commits follow successful persistence; reset/full-delete and partial cleanup remain distinct.
- Preview-isolated field-normalized settings retain unknown JSON fields, precise numbers and literal private-marker objects. Versioned original-byte backup, synced atomic replacement, stale snapshot detection and native Unicode/long destination support implemented. Configuration byte parsing uses `settings::parse_json_preserving_objects`.
- 28 library tests, formatting and strict library Clippy pass. Native atomic success/sharing-denial tests use isolated temp directories; no production preferences/config paths touched. Independent review passed after two confirmed preservation issues were repaired and regression tested.
- Implementation commits8453163,99ed9c4,f566841. Binary remains the renderer probe until UI integration; no full product/function/platform acceptance claimed. Added parser dependency footprint must be measured in the integrated final binary.

## Task2 native adapters and scanner complete

- Windows registry capability boundaries, DXGI/direct-registry GPU discovery, ToolHelp process lookup, COM shortcut reading, native icons and explicit user-action wrappers implemented. Automated tests never invoke real application actions or write production preferences/configuration.
- Tagged cancellable scanner preserves all baseline sources, authoritative preference failures, original registry target spelling, partial-source warnings and conservative missing/offline/access-denied handling. Steam depth-layer cutoff and ties-to-even size reporting corrected after independent review.
- 58 library tests, formatting, strict library Clippy and release-probe compilation pass. Registry tests use exact nonce-owned sandbox leaves with no residual leaf keys.
- Actual read-only Python/native comparison: 79/79 final application identities, no discovery gaps; one deterministic shortcut-label tie and one process-observation timing difference explained per target. One physical GPU and no live Steam games on this host: fixtures do not substitute for external acceptance.
- Commits1b81d33,d03eb07; independent review clean after fixes. UI integration, asynchronous icon scheduling, integrated performance/size/memory and platform/installer acceptance remain subsequent work.

## Task3 UI and background jobs complete locally

- Backend-connected Chinese/English interface, explicit preview/read-only/live capability boundaries, virtual app table, filters/selection/preference actions, settings, actual GPU/WARP rendering, async bounded icons, tagged cancellable scanner ownership and safe shutdown implemented.
- Controller review found and fixed a preview-only split-memory bug that could drop unknown flags on the first assignment. Preview scan results now seed only the controller's matching isolated memory store; an unexpected native store fails closed. Regressions cover flag preservation and the mismatch guard.
- Final-source verification: 58 library +18 UI/platform tests pass (1 manual diagnostic ignored), `cargo fmt`, strict all-target Clippy, optimized build pass. Exact final binary 8,540,160 bytes (SHA-256 `64D37E72F04CD8C9DC42B115973EA68DAB07BD86B04EDD68AAB23683993C74EA`); complete runtime 8,540,160 bytes. 10 real-window smoke runs per NVIDIA hardware and Microsoft Basic Render Driver CPU/WARP pass, including controller actions and bilingual theme screenshots; read-only scan/settings smoke and demo sizes100/1000/5000/10000 also pass.
- Exact final-build 10-second idle private-commit maxima: hardware147.93MiB and CPU/WARP125.10MiB. Hardware passes the user-authorized<150MiB target on this machine with narrow headroom; no cross-system guarantee. GPU memory is not measured. Actual CPU/controller metrics are not input-to-present latency. Evidence is ignored at `artifacts/task-3-final5/summary.json`.
- External acceptance remains open: Windows10, clean prerequisites, multiple physical-GPU routing, installer behavior, interactive live-mode actions and GPU memory. Configured default Segoe UI Variable Text is unavailable on this machine; actual fallback to Segoe UI and Cascadia Mono was shown. No merge/tag/release/publication.

## Task4 local candidate and release pipeline

- Built ignored candidate EXE and portable ZIP at `dist/GpuRoute-1.1.0-candidate/`, preserving LICENSE. Both direct EXE and ZIP-extracted EXE passed real-window 100-row mock smoke with screenshot and safe close. Same final hash as Task3 final5.
- Replaced the legacy Python/PyInstaller release workflow with pinned Rust format/test/Clippy/release build, EXE/runtime size enforcement, EXE/portable ZIP/Inno Setup artifacts retaining existing names, and isolated Windows-runner fresh install/uninstall checks. Tag-triggered release is draft-only with plain-text acceptance reminder; no tag has been created.
- Local Inno Setup compiler is unavailable; workflow YAML/hosted execution and installer compilation have not been independently run here. Installer upgrade behavior is not established. Whole-branch final review and all external acceptance remain blockers. Candidate artifacts are not a released or merged product.
