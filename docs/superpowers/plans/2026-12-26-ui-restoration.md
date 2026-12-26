# Legacy UI Restoration Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Restore the v1.0.3 visual layout within the Rust app and show actual mock-preview screenshots for approval, without publishing.

**Architecture:** Retain `Application`, its controller and production frame/input lifecycle. Extract visual tokens and lightweight painted icons into a focused presentation module; change layout/painting, not persistence or routing. Reuse the existing virtualized row implementation and tested modal/batch boundaries.

**Tech Stack:** Existing pinned Rust, egui/eframe and D3D12/wgpu; no new runtime or font dependencies.

**Spec:** `docs/superpowers/specs/2026-12-26-ui-restoration-design.md`

Execution choice: user approved the plan in the inline card and selected direct
implementation in this session. The existing linked worktree is reused on
`fix/restore-legacy-ui`; published branches/tags/assets are untouched. A native
screenshot additionally demonstrated incorrect weight-700 default font selection;
`src/platform/font.rs` receives a narrow normal-weight ranking fix and regression.

## Global Constraints

- Restore the original interface, not a fresh design: `ui/main_window.py`, `ui/widgets.py`, `ui/theme.py`, `ui/settings_page.py` are authoritative.
- Keep Rust backend, four GPU preference modes, unknown fields, virtualized rows, exact renderer selection and explicit WARP recovery.
- Keep Preview/Read-only/Live capability distinctions clearly visible; automated verification uses isolated mock storage/configuration only.
- No production preference/configuration writes, real app actions, installer execution, VM access or publication. Never alter the v1.1.0 tag/assets or v1.0.3.
- No redistributed Windows fonts; no new rendering stack or unreviewed vendor fork.
- EXE ≤15 MiB, complete runtime ≤20 MiB, idle private commit <150 MiB. New-source screenshots/measurements must be labeled with the new EXE hash; old evidence is historical only.
- Defaults: 1220×760 viewport, 46px title bar, 330×28 search, 16px/12px body margins, 10px gaps, 74–92px KPI cards, 38px table rows and 32px status footer. Font/scale changes and minimum viewport must remain usable.

## Review Focus

- Window dragging/double-click and icon buttons must not steal search input, touch real actions in tests, or bypass safe close.
- Hiding permanent bulk buttons must not remove multi-selection actions, frozen targets, keyboard ownership or cancellation-before-write.
- New row/card styling must not break virtual stride, stable IDs, inherited clipping, popup selection or filtering.
- Long English labels, CJK, missing adapters, 80/150% scale and 11/20px fonts must not hide essential controls.
- Grouped settings must preserve draft/save failures, restart notices, installed-font filtering, exact renderer validation and scan warnings.

---

### Task 1: Original visual tokens and integrated application shell

**Files:** Create `src/ui/presentation.rs`; modify `src/ui/mod.rs`, `src/ui/app.rs`, `src/ui/startup.rs`.

**Interfaces:** Presentation module provides `Palette::for_theme(light: bool) -> Palette` and `Icon` painting helpers using existing egui types; application retains `header`, `background_blocked`, `update_frame` and `request_close` responsibilities. Startup owns initial viewport/decorations; no routing/platform APIs change.

- [ ] Add palette tests for exact dark/light backgrounds, text and four original accent colors. Add full-frame shell probes asserting title/search/footer geometry and absence of the extra Apps/Settings navigation strip.
- [ ] Run `cargo test --locked --bin GpuRoute restoration_`; verify new assertions fail before layout changes.
- [ ] Implement original palette, flat controls, rounded cards, typography and lightweight line icons. Restore integrated title/search/window buttons, preserve safe close and mode visibility in the compact footer. Remove unconditional `1.1.0 PREVIEW` branding; display actual capability, not a version-derived claim.
- [ ] Add input tests: search press/typing remains search input, window controls cannot start dragging or real system actions, close requests still cancel queued work before mutation.
- [ ] Run targeted tests, all existing modal/cancel tests and `cargo fmt --check`; commit the shell change without touching package/version/release files.

### Task 2: Compact app page, virtual table and accessible actions

**Files:** Modify `src/ui/app.rs`, `src/ui/presentation.rs`; reuse `src/ui/controller.rs` unchanged unless a demonstrated presentation boundary requires a narrow adjustment.

**Interfaces:** `Application::table` still emits controller intents keyed by `AppIdentity`; existing `BatchAction` and frozen context/confirmation snapshots remain the only mutation paths. Retain/update row and header probes so tests observe actual production rendering rather than an alternative test-only layout.

- [ ] Add `restoration_app_layout_matches_legacy_order` asserting four cards, left filters/right tools and five visible columns in original order. Assert 38px row stride at baseline and stable identities after filtering/scrolling.
- [ ] Run the new tests to establish failing legacy-layout assertions.
- [ ] Restore compact color-dot/numeric cards and metadata; filter pills and icon tools; original name/GPU/source/size/path proportions; amber/green/purple preference tint; muted monospace paths and size alignment. Eliminate the extra visible checkbox column while retaining row multi-selection and shortcuts.
- [ ] Keep all bulk operations in a discoverable context/selection menu. Keep cancel visible while busy, with press/release ownership and batch stepping after input. Keep cleanup conditional. Tooltips and accessible text identify every icon action.
- [ ] Extend full `update_frame` regressions for context dismissal, selected-target bulk actions, delete confirmation, Cancel/close on the last queued record, unrelated-popup upper/lower clipping, valid popup option changes and warning retention.
- [ ] Exercise both languages/themes, minimum viewport and all font/scale extrema; permit safe scrolling/wrapping rather than clipped interactive controls.
- [ ] Run full tests, strict Clippy and format checks; commit the application-page change.

### Task 3: Grouped settings and actual-build visual verification

**Files:** Modify `src/ui/app.rs`, `src/ui/presentation.rs`; create `docs/ui-restoration-validation.md`. Adjust existing preview verification scripts only if the changed geometry proves a hardcoded test assumption invalid; never weaken capability/hash checks.

**Interfaces:** Keep `persist_settings(candidate, ctx, frame)` and its transactional config/actual-window renderer validation. Existing smoke screenshot/output options remain supported. Settings groups are presentation around the same draft model.

- [ ] Add `restoration_settings_groups_preserve_transactional_save` covering back navigation, draft persistence, appearance reset scope, save failure retention and unavailable renderer refusal; require no writes to production config.
- [ ] Run failing presentation/grouping assertions, then replace the generic settings grid with original full-width rows, descriptions, reset controls and back button. Retain explicit Save, restart/error messages and diagnostic access; do not restore old silent-fallback descriptions.
- [ ] Run `cargo test --locked --all-targets`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo fmt --check` and release build. All must pass before opening the new preview build.
- [ ] Use uniquely named artifact directories and exact SHA256 to run only mock-preview hardware/WARP screenshots in Chinese dark and English light, plus settings screenshots. Visually inspect against the legacy source and approved preview, including overflow and glyphs. Do not launch live mode.
- [ ] Measure the new EXE/runtime size and idle private commit using the existing safe verification workflow; record actual results or an explicit unmet gate. Never relabel v1.1.0 candidate evidence as restored-build evidence.
- [ ] Record commands, logs, new build hash, screenshots, limitations and any remaining differences in `docs/ui-restoration-validation.md`. Commit task files only, preserve artifacts ignored.
- [ ] Review the resulting diff for the five review-focus classes. Show actual Rust screenshots and ask for visual approval; no push/tag/release or installer lifecycle operation is part of this plan.
