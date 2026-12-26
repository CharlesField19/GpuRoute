# GpuRoute 1.1.0 candidate - not accepted for release

Historical candidate notes. The later explicit publication decision is recorded
in `rust-1.1.0-release-authorization.md`; current public notes are in
`release-notes-1.1.0.md`. The limitations below remain unverified.

Unmerged, unpublished Rust Windows x64 candidate. The Windows GPU preference
manager has been migrated from Python/Qt to Rust, preserving safe preview,
explicit read-only/live modes, bilingual UI, native discovery and genuine
hardware or CPU/WARP rendering.

Candidate asset naming remains:

- `GpuRoute-v1.1.0-win64.exe`
- `GpuRoute-v1.1.0-win64-portable.zip`
- `GpuRoute-v1.1.0-Setup.exe`

The EXE embeds license notices (`--export-notices NEW_FILE`); ZIP/installer also
include readable notices. Bare EXE defaults to mock preview. The portable live
launcher and production installation shortcuts explicitly use `--live`.

**Not validated for release:** Windows 10 22H2, clean-machine prerequisites,
native fresh/upgrade/uninstall lifecycle, multiple physical-GPU routing, real
input-to-present/first-interactive timing and full manual DPI/action coverage.
Local CPU/controller measurements do not establish end-to-end latency. Consult
`rust-1.1.0-acceptance.md` for the exact build, measured results and open gates.

No tag, release (including draft), merge or publication is authorized until all
required acceptance gates pass and independent review completes. v1.0.3 remains
the stable version; its tags, releases and data are not modified.
