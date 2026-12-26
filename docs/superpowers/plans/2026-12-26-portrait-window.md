# Portrait Window Implementation Plan

**Goal:** Deliver an independently resizable compact portrait window, correct rounded virtual list, and automatic settings with no obsolete font/reset/save UI.
**Architecture:** Keep Rust controller/store transactions. Extract reusable geometry to a small UI layout module; make header/table/settings responsive. Native boundary behavior is tested separately from egui drawing.
**Tech Stack:** Existing Rust, egui/eframe 0.31.1, wgpu and Windows bindings. No UI framework migration.
**Spec:** `docs/superpowers/specs/2026-12-26-portrait-window-design.md` (approved via card).
**Execution:** User explicitly chose direct implementation in this session. No delegation or further execution-mode choice.

## Execution outcome

Implemented locally in `a301f14` and `79766c7`; final package is `artifacts/portrait-r4-candidate/GpuRoute-v1.1.1-Setup.exe`. Exact-build checks and limitations are recorded in `docs/portrait-window-validation.md`. The checklist below is the original plan, not a claim that every manual acceptance item passed: 80%/150% native capture was blocked by foreground permission, and manual edge dragging, snapping/DPI and installation acceptance remain unverified. User subsequently requested small targeted tests only; no further broad testing will be added.

## Global Constraints

- Default portrait 9:16 fitted to work area, freely resizable; no graphs or tree UI.
- Hide Source/Size and editable font settings; automatic fonts remain Chinese-capable.
- Automatic transactional settings: no writes on initial entry/no change; no per-frame retries on failure; no Save/Reset controls.
- Keep unknown config/preference fields, backups, actual errors, safe cancellation and single-GPU policy.
- Mock and isolated configuration only; no product installer execution, production preference writes, real app launch or Argus configuration changes.
- EXE ≤15 MiB; runtime ≤20 MiB; observed idle private commit <150 MiB. Never substitute old hashes for final-build evidence.

## Review Focus

- 360px logical width and 150% scaling must keep window controls and settings reachable.
- Filtering a long list to a short/empty one must clamp offset without blank overscroll.
- Slider drag must not write on each frame, and autosave failure must not spin or silently commit.
- Border resize gestures must not select rows or activate window controls beneath them.
- Old font/config values and unavailable explicit GPUs must not cause startup writes, data loss or silent GPU replacement.

### Task 1: Geometry and responsive shell

Files: `src/ui/layout.rs`, `src/ui/mod.rs`, `src/ui/startup.rs`, `src/ui/app.rs`, optional `src/platform/window.rs`.
Interfaces: pure `portrait_size(available: egui::Vec2) -> egui::Vec2`; resize hit-testing returns `Option<egui::ResizeDirection>`; responsive breakpoints shared by header/table/settings.
- [ ] Write and run red tests for 9:16 fit, minimum sizes, edge/corner hit tests and portrait toolbar reachability.
- [ ] Implement work-area-aware portrait startup and explicit resize commands, with true window-corner handling; preserve title drag/maximize/minimize/close.
- [ ] Make portrait search a separate row and cards 2×2; keep tools reachable and settings Back inside content.
- [ ] Verify unit/raw-input tests and compile; commit scoped implementation.

### Task 2: Rounded list and scrolling

Files: `src/ui/app.rs`, `src/ui/layout.rs`, `src/ui/presentation.rs`.
Interfaces: list viewport has fixed available height; row height and columns derive from narrow/wide layout, and scroll offsets use the same stride.
- [ ] Write/run red tests: no Source/Size text; complete border inside viewport; one/zero/5000 rows; huge offset then filter to one row.
- [ ] Implement fixed-height inset frame, sticky header, constrained scroll area and responsive name/path/GPU cells.
- [ ] Preserve frozen right-click targets, clipping, keyboard ranges and cancel ownership; update previous five-column tests to new requirements rather than removing protection.
- [ ] Run full list/input regression suite; commit scoped implementation.

### Task 3: Automatic minimal settings

Files: `src/ui/app.rs`, `src/ui/presentation.rs`, `src/platform/font.rs`, `src/ui/startup.rs`.
Interfaces: settings edits call existing validated `persist_settings`; temporary failure/drag state is UI-only and no longer an explicit Save draft.
- [ ] Write/run red tests for no Save/Reset/font controls or initial config diagnostic, Back below title, external percent label and compact slider.
- [ ] Implement responsive settings rows, automatic effective font defaults and change-driven save; scale commits only on drag stop/value submission.
- [ ] Test no initial writes, one valid save, slider debounce, failed-save retention/no retry loop, GPU validation and unknown-field preservation.
- [ ] Remove dead font-selection inventory/UI handlers and obsolete tests; audit Source/Size-only helpers before removing any scanner/model paths.
- [ ] Verify bounded animation settling with stationary pointer on main/settings pages; commit.

### Task 4: Exact-build acceptance and local Setup

Files: `docs/portrait-window-validation.md`, existing evidence/package scripts as needed.
- [ ] Format/test/strict Clippy/Release; use a unique candidate folder.
- [ ] Capture portrait main/settings dark/light, resize native preview in both axes and verify corner/border/scroll/input behavior using mock storage only.
- [ ] Record Argus visual reference only if a target-window screenshot is actually obtained; otherwise clearly mark unavailable.
- [ ] Stage/ZIP identity, hardware/WARP 10 samples, idle memory/CPU and size gates on final executable hash.
- [ ] Compile/verify uniquely located 1.1.1 Setup without executing it; retain all failure observations, hashes, source commit and unverified native/external gates.
- [ ] Commit validation record; deliver actual screenshots and Setup link. No publication or old package overwrite.
