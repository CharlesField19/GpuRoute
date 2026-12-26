# UI Refinement Implementation Plan

**Goal:** Apply approved single-GPU policy and restrained, diagnostic-free user UI.
**Architecture:** Keep Rust controller/store/renderer boundaries. Share valid distinct physical GPU eligibility across app and renderer menus; change presentation only otherwise.
**Tech Stack:** Existing Rust/egui, no new dependencies.
**Spec:** `docs/superpowers/specs/2026-12-26-ui-refinement-design.md`.
**Execution:** User selected direct refinement in this session, preserving their earlier direct implementation choice; no delegation.

## Global Constraints

- No live preference/config writes, installer execution, publication or overwriting earlier setup outputs.
- No plots, trees, fake utilization or new telemetry; preserve bilingual/light/scale support.
- Preserve historical explicit choices without silently rewriting them; only offer new specific choices on at least two distinct valid physical GPUs.
- EXE ≤15 MiB; runtime ≤20 MiB; observed idle private commit <150 MiB.

## Review Focus

- Duplicate/incomplete/software adapters must not create false multi-GPU eligibility.
- Hiding diagnostics must not hide actionable write/save failure or require user paths in routine logs.
- Old explicit choice on single GPU must remain preserved but not appear as a selectable new choice.
- Menus, selection and Cancel must preserve existing input ownership.
- Dark/light, CJK/English, font/scale extrema must retain reachable tools and readable controls.

### Task 1: Single-GPU policy

Files: `src/ui/controller.rs`, `src/ui/app.rs`; reuse `GpuAdapter` domain.
- [x] Add controller tests for zero/one/two distinct valid GPU IDs, duplicates, incomplete IDs, software roles/names, preservation of old explicit preference.
- [x] Run tests red; implement `specific_gpus(&[GpuAdapter]) -> Vec<&GpuAdapter>` shared eligibility and use it in controller options/settings renderer.
- [x] Keep unavailable historical selection readable without offering it as a new single-card selection; no store writes on rendering. Run input regressions.

### Task 2: Quiet refined UI

Files: `src/ui/app.rs`, `src/ui/presentation.rs`.
- [x] Add full-height production-frame assertions: no warning drawer, no settings inventory/font/config/footer diagnostics; failures and restart messages remain.
- [x] Run red; remove ordinary diagnostic text, retain warning state and sanitized count in existing smoke evidence. Route actionable config diagnostics to concise error cue rather than filesystem/path dump.
- [x] Refine existing palette hierarchy, secondary contrast, monochrome placeholder icons, control radii, cards, GPU tints and table row/hover/selection. Preserve settings save layout, fixed five-column layout and no charts.
- [x] Run full tests, format and strict Clippy. Inspect dark/light actual screenshots before accepting visual implementation.

### Task 3: Exact-build preview

Files: `docs/ui-refinement-validation.md`; existing scripts.
- [x] Build unique 1.1.1 candidate. Recheck package identity, staged smoke and hardware/WARP 10 samples + idle limits. Keep first WARP idle CPU failure and separate exact-build passing recheck; no blanket stable-performance claim.
- [x] Capture settings with mock inputs on both themes; full-height production-frame test verifies no technical prose underneath controls.
- [x] Compile new uniquely located local Setup only after screenshots inspected; preserve existing trial package.
- [x] Record source commit, SHA256s, sizes, tests, residual unverified external gates and single-card Windows blank-selection limitation in `docs/ui-refinement-validation.md`. Inspect real r3 screenshots; compile/verify final local Setup; no release.
