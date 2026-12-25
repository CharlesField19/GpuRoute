# Rust migration behavior and evidence index

Baseline: v1.0.3, commit dd1f921. This index is a checklist, not a claim of completion.

## Preferences (baseline tests/test_preferences.py)

- Failed reset/delete leaves old entry unchanged.
- Failed assignment leaves old entry unchanged.
- Full record deletion clears all additional flags.
- Resetting only GPU selection preserves additional flags.
- Failed full deletion preserves additional flags.
- Additional migration coverage: read-before-write flags, all four modes, full specific IDs, unavailable adapters, externally changed values, mixed-case path identities.

## Scanner (baseline tests/test_scanner.py)

- Similar directory prefixes do not match; actual child directories do.
- Different paths with identical executable names survive.
- Path aliases deduplicate.
- Explicit portable scans retain same-name executables in different directories.
- One discovery-source failure preserves other results.
- Cancellation before discovery stops immediately.
- Permission failures and offline volumes are not classified invalid.
- Missing file on accessible volume is classified invalid.
- One unreadable Steam manifest does not hide other games.
- Cancellation inside directory walking stops processing.
- Authoritative preference-read failure is surfaced rather than converted to unassigned state.
- Additional migration coverage: store IDs, Unicode, UNC, long paths, rejected path traversal in Steam manifests, recheck immediately before cleanup, no reparse-point recursion.

Discovery contract: Start Menu Shell links; strict Uninstall entries with name and uninstall command and no patch/system/runtime classification; App Paths as target lookup; Steam libraries/manifests and main/shipping executable scoring; existing preferences; explicitly selected portable directories. No previously nonexistent Epic/store inventory is required.

## Settings (baseline tests/test_settings.py)

- Invalid fields do not discard unrelated valid fields.
- Save/load round trip.
- Failed atomic replacement preserves old file and reports failure.
- Corrupt configuration uses defaults.
- Additional migration coverage: clear warning and backup for corrupt configuration, preview isolation, unknown field retention, one-time versioned migration, runtime apply rollback on failed save.

Effective settings: system/Chinese/English language, system/light/dark theme, scale 80–150%, font size 11–20, UI and mono font selection, system/on/off control animation, actual hardware/software renderer, actual self-render GPU selection. Historical unused navigation/window transition/sparkline fields are retained as data, not revived as fake features.

## UI/jobs (baseline tests/test_ui.py)

- Failed GPU write restores selector and model.
- Partial cleanup retains failed records.
- Deletion followed by assignment does not resurrect extra flags.
- An unavailable specific adapter is not shown as default.
- Failed scan re-enables UI and preserves existing apps.
- Closing cooperatively cancels work and ignores late results.
- Search debounce behavior is replaced only by measured equivalent end-to-end responsiveness, not by a slower scan per keystroke.
- Icons are cached until refresh; bounded async cache replaces synchronous extraction.
- Filtering reuses data and avoids rebuilding all rows; virtual rows satisfy the same outcome.
- Assignment updates the active filter without rebuilding unrelated rows.
- Quick assignment does not rebuild unrelated rows.
- Settings-save failure rolls back applied settings.
- Control-animation change applies without rebuilding app data.
- Refresh reuses loaded GPU metadata, unless explicitly refreshed.
- Worker catches failures and delivers a recoverable error.

## Release acceptance (separate from unit parity)

- Real release-EXE hardware and CPU-renderer Chinese screenshots.
- 5000-row first display/filtering, repeated startup distribution, idle CPU/private memory/working set and GPU resource accounting.
- Complete runtime size and dynamically loaded module inventory.
- Windows 10 22H2 and Windows 11 x64; clean environment; multi-GPU routing; high DPI and font fallback.
- Signed-off EXE/ZIP/installer installation, upgrade, uninstall and process-exit checks.
- No production preference/configuration mutations by automated tests.
- No merge/tag/release until the mandatory acceptance checklist passes.
