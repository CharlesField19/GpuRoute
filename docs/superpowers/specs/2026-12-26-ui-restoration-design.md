# Restore the v1.0.3 visual interface on the Rust application

Status: approved through the inline visual preview. The user selected
“认可旧版界面还原预览与设计，开始正式实现；不发布”.

## Intent and agreed direction

The user finds the published Rust UI substantially different from the previous
version and agreed to restore the v1.0.3 appearance, preview it first, and only
consider a new release after visual confirmation. This is restoration, not a
new visual identity. Keep the Rust backend and reviewed safety fixes. Do not
replace the published v1.1.0 assets or move its tag.

## Source of truth

- `ui/main_window.py:150–325`: shell, title bar, cards, filter strip, table and footer.
- `ui/widgets.py`: integrated title/search/window controls and compact KPI cards.
- `ui/theme.py`: original dark/light palettes, rounding and control styles.
- `ui/settings_page.py`: full-width grouped settings with a back button.
- `core/i18n.py`: original labels; retain Rust-only safety/recovery explanations.

These existing files are the reference, not a new approximation from memory.
The HTML preview is a visual specification with synthetic sample rows, not an
application screenshot, a working Rust build, or evidence of native parity.

## Approaches

1. Restore layout and visual tokens in the existing Rust UI (chosen direction).
   Preserves the lightweight backend and reviewed input/selection boundaries;
   requires custom widget painting and layout rather than stock widget styling.
2. Reintroduce the original Python/Qt interface. Rejected: reverses the approved
   migration and runtime/dependency goals.
3. Recolor the current Rust layout only. Rejected: does not address the user's
   complaint about the substantially different overall interface.

## Visual specification

- Full-width layout, no sidebar and no new Apps/Settings tab strip.
- At the default desktop size, preserve the 1220×760 baseline, 46px integrated
  title bar, centered 330×28 search, logo/name left and window controls right.
- Main body: 16px horizontal / 12px vertical padding and 10px gaps. Four compact
  equal-width cards (74–92px), colored dots, muted hardware/subtext, numeric values.
- Palette: canvas `#181818`, surface `#1F1F1F`, elevated `#242424`, primary text
  `#ECECEC`, secondary `#A0A0A0`, muted `#6E6E6E`. Accents: cyan `#6FB8C9`, amber
  `#CFA46A`, green `#6EC09E`, purple `#9B86C9`. Light theme follows the existing
  `LIGHT_PALETTE`, not inverted dark colors.
- Segoe UI Variable Text / existing configured UI font with Chinese fallback;
  Cascadia Mono / configured monospace for paths and numeric roles. No bundled
  Windows fonts. Preserve configured font/scale ranges.
- Filter pills: All / Assigned / Unassigned left. Compact refresh, folder,
  Windows graphics settings and settings icons right. Cleanup appears only
  when relevant. Existing additional/bulk actions stay accessible via the
  selection/context interaction without an always-visible extra toolbar.
- Five table columns in the original order: name/icon, GPU preference, source,
  size, path. Base row height 38px, tinted inline preference controls, muted
  monospace paths and restrained hover/selection. Keep virtualization and stable
  AppIdentity ownership; never allocate one native widget per app.
- Thin progress indicator beneath title bar; compact 32px status footer. Preserve
  unmistakable Preview/Read-only/Live mode and renderer/recovery information
  without a permanent multi-line debug banner. Warnings remain discoverable.
- Settings uses a back button and full-width groups: language/appearance,
  animation, hardware acceleration/rendering. Keep the reviewed save validation,
  errors and explicit restart requirements; do not restore unsafe fallback
  semantics just because the old description used them.

## Non-goals and verification

No backend migration, true preference/configuration writes during verification,
automatic real-app actions, installer execution or publication. Exact native
text rasterization across toolkits is not promised. Preserve modal press/release
and keyboard ownership, cancellation-before-write, clipped popup hit testing,
warning retention, unknown preference fields and exact renderer selection.

After preview approval, implement on an unpublished follow-up branch. Test
production-frame input/layout in both languages, themes, minimum viewport and
font/scale extremes; repeat hardware/WARP mock-preview screenshots and size /
memory checks for the new build. Show actual screenshots for user confirmation
before any separately authorized release. Old build measurements do not certify
the restored build. External acceptance gaps remain honestly recorded.
