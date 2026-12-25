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

## Phase 0 evidence (2026-12-25)

- Reference machine: Windows 11 Pro 10.0.26200 x64; Core i5-12400F; NVIDIA Quadro P1000, driver 32.0.15.8299. Oray indirect display driver is installed. This is not a clean machine or multi-GPU routing test.
- D3D12 + WARP candidate is a real native EXE: 7,542,784 bytes in the first validated build. CPU mode reports `Microsoft Basic Render Driver / Cpu`, not a hardware adapter with a cosmetic checkbox.
- 10 hardware and 10 CPU screenshot/worker/exit probes passed. Chinese system msyh.ttc is legible in both screenshots. Font stays on Windows, not redistributed or downloaded.
- Hardware first UI CPU submission: first observed 593.6 ms, other samples 255.3–262.7 ms. CPU mode 215.8–234.9 ms. Initial 5000-row visible-region CPU submission 0.28–0.87 ms. These are NOT input-to-present benchmarks and do not yet prove the final startup/search requirements.
- Initial wgpu defaults used 766.8 MiB hardware / 511.8 MiB CPU private commit. Resource allocation hints, limiting D3D12's descriptor heap to 4096 entries, and sharing one read-only memory-mapped CJK font materially reduced this.
- Latest measured single-backend D3D12: 127.9 MiB private / 102.5 MiB working set hardware, 103.6 MiB private / 88.5 MiB working set CPU. Idle CPU <0.02% of total machine in the 10-second observations. These memory results DO NOT meet the provisional <100 MiB target. File-backed font pages and GPU resources are not hidden in a private-commit claim; report working set separately. GPU allocation metrics still require measurement.
- glow was actually built and measured (about 159.6 MiB private), Vulkan about 186.6 MiB; neither improves this reference machine. Those experimental backends were removed again rather than unnecessarily distributed.
- All loaded modules observed were from Windows/driver directories apart from GpuRoute.exe; no Python, Qt, WebView or app-local DLL loaded. This does not establish clean-machine runtime compatibility.
- Final optimized probe revalidated: 7,552,512 bytes (7.203 MiB), SHA256 `22669B233054DCF8C344880597ED1B4155AA9D39C65E8E045B190FC61B896CDD`. Hardware 10/10 and CPU 10/10 genuine screenshot/worker/exit probes pass again; both latest Chinese screenshots visually inspected. First UI CPU-submission median / nearest-rank P95: hardware 226.0 / 252.5 ms, CPU 208.5 / 210.5 ms; final first visible-region CPU submission 0.29–0.34 ms. Disk/driver caches were warm: not a clean boot/cold-start test.
- `cargo fmt`, strict Release Clippy (`-D warnings`), optimized build and two native read-only-font mapping/lifecycle tests pass. No production preferences were touched.
- Raw local evidence: `artifacts/phase0-final/summary.json`, hardware/software `chinese.png`, `artifacts/idle-*.json`. Repro scripts are checked in; full artifacts remain ignored; a compact evidence archive is checked into docs.

Corrected ruling (Task 0 review, 2026-12-25): local size, Chinese and true CPU-rendering feasibility passed, but **Phase 0 is not complete for expansion**. The binding approved proposal §1 requires stopping expansion and reporting when size/time/memory targets cannot be met; §8's specific stop conditions do not override that earlier requirement. Private commit of 127.9/103.6 MiB remains above the <100 MiB target. No domain/persistence migration, scanner or full product UI may start until this block is resolved with evidence or the user explicitly authorizes a revised direction. Only memory investigation and validation/evidence fixes may continue. Startup/search end-to-end timing and external-platform acceptance also remain unproven; no gate is silently waived and no merge/release is authorized.
