# Legacy UI restoration — local validation, awaiting visual approval

Branch: `fix/restore-legacy-ui`, based on published release documentation commit
`bd265e1`. Approved design and execution plan are in
`docs/superpowers/specs/2026-12-26-ui-restoration-design.md` and
`docs/superpowers/plans/2026-12-26-ui-restoration.md`. User approved the visual
preview and chose direct implementation in this session. No publication.

## Implemented for local review

- Original dark/light palette, compact line icons and integrated title/search /
  window controls; no version-derived PREVIEW title.
- Compact four-card summary, filter/tool strip, tinted GPU controls, five-column
  virtualized table and status-footer capability label.
- Grouped settings, back navigation, descriptions, per-control draft resets and
  existing explicit transactional save/renderer validation.
- Corrected font-family face selection: the first native screenshot exposed
  Segoe UI being resolved to `segoeuib.ttf` (weight 700). A new failing regression
  demonstrated the problem. Family resolution now prefers upright weight 400
  rather than trusting only the REGULAR flag and enumeration order.

## Evidence so far

- Baseline: 58 library + 32 binary tests passed; one manual diagnostic ignored.
  `artifacts/ui-restoration-baseline-tests.log`.
- New production-frame shell and settings tests failed on the old layout before
  implementation: `artifacts/ui-restoration-red.log` and
  `artifacts/ui-restoration-settings-red.log`.
- Current interim full suite: 58 library + 35 binary tests passed, one manual
  diagnostic ignored. `artifacts/ui-restoration-pass2-tests.log`. Existing modal,
  cancellation, frozen-owner, clipping and scan-warning regressions still pass.
- Final current suite: **58 library + 39 binary tests passed**, one existing
  manual diagnostic ignored. Format, strict all-target Clippy and release build
  passed. Logs: `artifacts/ui-restoration-final-{tests,clippy,build}.log`.
- New build SHA256:
  `57BCBAD8F2DAE54A5C5FADA4A7A6F39A8586F147D66E11A6E56E72D441380EE0`.
  This was an intermediate build, superseded by the final r3 below.

## Self-review scope

This change was implemented directly in the current session, as selected by the
user. The new change is **not independently reviewed** by another agent. Local
self-review checks title-bar drag/input separation, safe close before the next
batch write, inherited disabled state, context/confirmation target ownership,
stable row IDs and clipping, settings draft retention on failed saves, and
unchanged rendering validation/capability boundaries. Production-frame tests
cover both languages/themes at 80/150% and 11/20px on the minimum viewport,
including one-line filter/tool bounds and row stride. Synthetic events do not
establish native high-DPI/manual-input acceptance.

The initial native screenshot (`ui-restoration-first-hardware`, earlier hash
`DED99032…`) is diagnostic only. It exposed a wrapped settings icon, centered
table text and the heavy font face. These were corrected before the new hash
above; do not substitute that screenshot or its old size for final evidence.

## Final screenshot follow-up

The first packaged restoration (`ui-restoration-r1-*`) passed its local mock
checks, including both renderer idle gates. Its settings-named screenshot folders
were discovered to contain the application page: the screenshot-settings option
was only honored by the separate read-only smoke branch. The mock smoke now
honors it too; no native read-only scan is needed for settings pictures. Labels
also now use explicitly left-aligned cell layouts rather than relying on label
text alignment inside a centered `put` layout. The resulting r2 build is being
retested and measured separately; r1 evidence is not final r2 evidence.

Plan execution deviations: the shell, table and settings production layout live
in one application implementation and were committed together as `3d570da`
rather than in separate task commits. Assertions use the existing production
probes and additional `restoration_*` tests, not every suggested test name in the
plan. Unchecked plan items must not be treated as independently verified merely
because the suite passes.

The r2 settings image correctly displayed the settings page, exposing a further
layout defect: automatic allocation shrank the label column and left controls
beside descriptions rather than at the right edge. Settings rows now reserve
explicit left/right rectangles, clip/truncate descriptions in their own column,
and keep controls anchored right. A production-frame assertion requires the
language control to be on the right in the standard viewport. Final evidence is
being regenerated as `ui-restoration-r3-*`; r2 is retained as diagnostic evidence.

## Final r3 evidence

- SHA256: `008AFCD6355EDCABF2F0F05FE180268E80A3DE1355B34BA1D6470286FEE127AD`.
- EXE: **13,607,936 bytes (12.98 MiB)**; complete runtime including notices:
  **18,687,516 bytes (17.82 MiB)**. Both local size gates passed.
- Observed idle private-commit maximum: hardware **154,808,320 bytes
  (147.64 MiB)**; WARP **133,582,848 bytes (127.39 MiB)**. Both below 150 MiB;
  hardware headroom is small, and this is one machine/observation window, not a
  universal memory guarantee.
- `cargo fmt`, locked all-target tests (**58 + 39 passed, one pre-existing manual
  diagnostic ignored**), strict all-target Clippy and release build passed.
  Logs: `artifacts/ui-restoration-r3-{tests,clippy,build}.log`.
- New staging/ZIP mock smoke and notices: `artifacts/ui-restoration-r3-candidate`.
  No installer executed or assets uploaded.
- Hardware and genuine CPU/WARP: **10 mock samples each**, alternating Chinese
  dark/English light, plus separate idle observations. Exact EXE/runtime hashes
  and results: `artifacts/ui-restoration-r3-ui/summary.json`; no failed local gates.
- Extended mock matrix: 100/1,000/10,000 rows for each backend under
  `artifacts/ui-restoration-r3-matrix`. The optional native read-only scan was
  **not requested/run**; the script's generic success text does not imply it ran.
- Actual screenshots inspected: `ui-restoration-r3-ui/hardware-0/application.png`
  (Chinese dark), `hardware-1/application.png` (English light), corresponding
  software frames, and `ui-restoration-r3-settings-{hardware,software}-{dark,light}`.
  Settings rows now place controls right of descriptions as intended. Lower
  settings groups use the existing scroll area at the standard viewport.

Reproduction commands, using the final staged EXE and hash above:

```powershell
cargo test --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo fmt --check
cargo build --locked --release --bin GpuRoute
# Output paths must be new; these existing evidence directories are not overwritten.
./scripts/verify-final-ui.ps1 -Exe <staged-exe> -ExpectedHash <sha256> -RuntimeDirectory <runtime> -Output <new-ui-output> -Samples 10
./scripts/verify-candidate-matrix.ps1 -Exe <staged-exe> -ExpectedHash <sha256> -Output <new-matrix-output>
```

No visual approval or release authorization is inferred from these checks.
Residual visual differences include egui-native controls/font rasterization,
explicit Rust transactional Save, capability/diagnostic footer, and a conditional
selection action strip. Failure/missing-GPU indicators in demo screenshots are
intentional mock data and injected-failure coverage, not real registry errors.

## User screenshot feedback — r4 (current preview)

The user requested removing the bottom “Operation failures” drawer and the
selection/bulk-action row below All / Assigned / Unassigned. These visible
elements are removed. Batch preference/delete actions remain in the existing
right-click menu, with frozen selection, confirmation and cancellation semantics
unchanged. Transient busy Cancel and conditional missing-record cleanup remain
available; selecting rows alone no longer creates another toolbar row. Actual
error messages and scan warnings remain visible; diagnostic state is not erased.

Production input tests now invoke batch assignment and delete confirmation from
the real context menu instead of removed toolbar buttons. A new frame regression
asserts no extra row on selection, no failure drawer, and preserved error/scan
warning visibility. r3 screenshots/metrics above predate this user-requested
change; new r4 evidence is required before showing the updated preview.

### Completed r4 checks

- SHA256: `7ADC81DCAA1225A164D900D35A7B3B829F6C2F0DBA90F35C40C58E8D4B703A5E`.
- Format, locked all-target tests (**58 library + 40 binary passed**, one existing
  manual diagnostic ignored), strict Clippy and release build passed. Logs:
  `artifacts/ui-restoration-r4-{tests,clippy,build}.log`.
- EXE **13,605,376 bytes**; runtime **18,684,956 bytes**. Staged/ZIP mock smoke
  passed in `artifacts/ui-restoration-r4-candidate`.
- Ten mock samples for each hardware/WARP backend plus separate idle checks
  passed. Observed maximum private commit: hardware **154,984,448 bytes** and WARP
  **134,635,520 bytes**, both below 150 MiB. Hardware memory headroom remains small.
  Exact-build record: `artifacts/ui-restoration-r4-ui/summary.json`.
- Visually checked `artifacts/ui-restoration-r4-ui/hardware-0/application.png`:
  selected-row highlight remains, but the extra selection action strip and bottom
  operation-failure drawer are absent. No production writes, installer execution,
  push/tag/release performed. User visual confirmation is still outstanding.
- The extended 100/1,000/10,000 matrix and separate settings screenshots are from
  r3, not rerun for r4; r4 evidence above is limited to its full automated suite,
  packaged smoke and 5,000-row repeated renderer/idle checks.

## User feedback r5 — remove idle footer text and compare v1.0.3

Removed the persistent left capability and idle Ready/F5 text as explicitly
requested. Busy progress, actual errors, scan warnings, safe-close messages and
right-side renderer remain. No fonts/files removed. This intentionally supersedes
the earlier requirement to keep a permanent footer capability label; backend
Preview/ReadOnly/Live isolation is unchanged. Losing the visible mode cue is a
known usability trade-off. New bilingual production-frame regression checks
absence of idle labels and continued visibility of busy/error text.

- SHA256: `EBE8F7F08E01D0D98FA71DE775E43804A0144B3F75F809797235BFCB2A38994B`.
- 58 library + 41 binary tests passed; one existing diagnostic ignored. Format,
  strict Clippy, release and staged/ZIP mock checks passed.
- EXE 13,604,352 bytes; complete runtime 18,683,932 bytes.
- Hardware/WARP ten 5,000-row samples each and separate idle checks passed;
  private maxima 153,403,392 / 132,685,824 bytes, respectively, below 150 MiB.
- Evidence: `artifacts/ui-restoration-r5-{tests,clippy,build}.log`,
  `artifacts/ui-restoration-r5-ui/summary.json`. Native screenshot `hardware-0`
  inspected, confirming blank idle left footer. No publication or live writes.
- Detailed code-grounded legacy comparison, remaining UI/interaction gaps,
  improvements and measurement limitations: [v1.0.3 comparison](ui-restoration-vs-1.0.3.md).

All checks use mock stores / isolated preview. The original v1.1.0 exact-build
evidence is historical and does not attest this build. No production preferences
or configuration were written, no real apps launched, no installer executed,
and no VM/remote/publish operations are included. Existing external platform,
installer-lifecycle, multi-GPU and native-interaction acceptance gaps remain.

This is not a claim of pixel-perfect native parity or release acceptance. The
HTML prototype approved by the user is a visual specification, not a screenshot
of the running application. Actual Rust screenshots will be shown separately.
