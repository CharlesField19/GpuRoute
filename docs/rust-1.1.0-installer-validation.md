# Candidate packaging and disposable-VM validation

**Not release approval. Never run the production installer on the reference host.**
Changing `/DIR` does not isolate the stable AppId, uninstall identity, shortcuts or
installation history. No native product installation was performed for Task4.

## Local, non-installing reproduction

Run from the rewrite worktree using the pinned Rust toolchain. Each output must
be a new ignored directory; scripts refuse to overwrite previous evidence.
The target-local Cargo configuration requests static MSVC CRT linkage;
`build.rs` fails closed if environment flags override it. Packaging checks the
actual PE imports rather than inferring dependencies from loaded DLL locations.

```powershell
cargo fmt --check
cargo test --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
./scripts/update-embedded-notices.ps1 -WorkDirectory artifacts/notices-check-new -Check
cargo build --locked --release --bin GpuRoute
./scripts/get-candidate-tools.ps1 -Output artifacts/tools-new
./artifacts/tools-new/actionlint/actionlint.exe -shellcheck= -pyflakes= .github/workflows/release.yml
./scripts/test-candidate-contracts.ps1 -Output artifacts/contracts-new
./scripts/package-candidate.ps1 -Output artifacts/candidate-new
$runtime = (Resolve-Path artifacts/candidate-new/GpuRoute).Path
$output = (Resolve-Path artifacts/candidate-new).Path
$tools = Get-Content artifacts/tools-new/provenance.json -Raw | ConvertFrom-Json
./scripts/compile-candidate-installer.ps1 -Compiler ./artifacts/tools-new/inno-portable/ISCC.exe -ExpectedCompilerHash $tools.inno.compiler_sha256 -PackageDirectory $output
$exe = Join-Path $runtime 'GpuRoute.exe'
$hash = (Get-FileHash $exe -Algorithm SHA256).Hash
./scripts/verify-final-ui.ps1 -Exe $exe -ExpectedHash $hash -RuntimeDirectory $runtime -Output artifacts/ui-final-new -Samples 10
./scripts/verify-candidate-matrix.ps1 -Exe $exe -ExpectedHash $hash -Output artifacts/matrix-new -IncludeReadOnly
./scripts/export-acceptance-evidence.ps1 -UiSummary artifacts/ui-final-new/summary.json -PackageDirectory $output -Contracts artifacts/contracts-new/contracts.json -ToolProvenance artifacts/tools-new/provenance.json -Output artifacts/evidence-new.json
```

Native commands require checked exit codes. GUI subsystem processes use
`Start-Process -PassThru`, bounded `WaitForExit`, and checked `ExitCode`; never
rely on `& GpuRoute.exe` or `& Setup.exe` waiting correctly.

The branch workflow explicitly uses `-SmokeBackend software` for real CPU/WARP
staged/ZIP smoke on a hosted runner; it does not assume that runner has a
physical GPU. Reference-host acceptance uses both actual backends in the final
verifier. No hosted workflow was dispatched during this work.

`get-candidate-tools.ps1` verifies a pinned official digest and the valid Pyrsys
B.V. Authenticode publisher before running Inno's own `/PORTABLE=1 /CURRENTUSER
/NOICONS` extraction into artifacts. This is compiler extraction, **not a product
installation**. It creates no compiler uninstall identity or associations under
the upstream portable contract. actionlint's official release digest is pinned.

## Installer semantics and residual policy

- The production **raw declaration** remains `AppId={{8D6E4A21-3C9B-4E12-9A77-21D9C04E6B11}}`.
  Inno escapes only `{{`, not the closing braces. The historical **effective**
  AppId is `{8D6E4A21-3C9B-4E12-9A77-21D9C04E6B11}}` (two closing braces), and
  its uninstall key is `{8D6E4A21-3C9B-4E12-9A77-21D9C04E6B11}}_is1`.
  Preserve this exact identity for upgrade/uninstall-log continuity; do not
  "correct" it to the GUID-shaped single-closing-brace value. The disposable
  verifier's freshness/install/uninstall checks all use the effective identity.
- Version defaults and compiler override are `1.1.0`; PE version is `1.1.0.0`.
- Production shortcuts explicitly pass `--live`. Postinstall launch also does,
  but is **unchecked** and skipped when silent. None were executed here.
- Bare EXE remains safe preview. ZIP includes an explicit live launcher and
  README; `--read-only` is real discovery without write/action capability.
- Stable v1.0.3 workflow actually fed its **onedir** PyInstaller `dist/GpuRoute`
  payload to the installer; it was not the standalone one-file download.
  Existing `GpuRoute.exe` is replaced, not launched. There are no
  `[InstallDelete]`, `[UninstallDelete]` or registry-deletion rules. Never remove
  `%APPDATA%`, preferences, an entire installation directory, or `_internal`
  merely because it resembles an old runtime. Unknown sidecars remain until an
  exact old package manifest proves ownership and a separate cleanup is reviewed.
  In particular, `_internal`/Qt/Python sidecars can remain after upgrade. Their
  exact inventory and any cleanup are a **release blocker**, not hidden from
  the installed-footprint review.
- Thus safe preservation is intentional, **not a claim of zero upgrade
  residuals**. Actual v1.0.3 packaged contents/uninstall-log behavior need the VM
  test. PyInstaller temporary extraction files are not installer-owned files.

Evidence export now fails closed unless standalone EXE equals staged/tested EXE,
the entire ZIP entry/path/hash/size set equals the runtime manifest, the UI runtime
inventory equals that manifest, and `installer-compile.json` binds the exact
runtime manifest, compiler hash/invocation/success and installer result hash/size.
The compiler record retains the absolute arguments under ignored artifacts; the
tracked export replaces machine-local paths with explicit package-role placeholders.
Before sanitizing, the verifier requires the exact resolved runtime and output
paths for the directory under test, the repository installer script path and
its current bytes, and the pinned compiler hash in both the compile record and
retained Inno provenance. If the package is moved, recompile into a new output
directory; do not edit invocation paths in an existing compile record.
Always compile with the wrapper above; an independently hashed old installer is
not evidence for a newly tested build. These records prove engineering build
correlation, not artifact signing or native installer lifecycle acceptance.

## Real fresh/upgrade/uninstall acceptance (external)

Provide clean Windows 10 22H2 x64 and Windows 11 x64 disposable VMs, snapshots,
administrator permission **inside those VMs only**, the built candidate, and the
actual verified v1.0.3 installer. Do not substitute a dummy old payload.

Inside each VM, record OS/build, installer/EXE hashes and prerequisite state;
copy test scripts and original product icon with the candidate. Set the
process-local acknowledgement only after taking a snapshot:

```powershell
$env:GPUROUTE_DISPOSABLE_VM = 'SNAPSHOT_READY_NO_USER_DATA'
./scripts/test-installer-disposable.ps1 -Installer C:/candidate/GpuRoute-v1.1.0-Setup.exe -ExpectedInstallerHash VERIFIED_NEW_HASH -ExpectedExeHash VERIFIED_EXE_HASH -OldInstaller C:/candidate/GpuRoute-v1.0.3-Setup.exe -ExpectedOldInstallerHash VERIFIED_OLD_HASH -Output C:/candidate/lifecycle-evidence -ConfirmDisposableVm
```

The script refuses a physical workstation even if `HypervisorPresent` is true.
It checks fresh install, real-old upgrade, stable uninstall version, installed
hash/resources, live shortcut **arguments without invoking them**, mock-only
installed EXE smoke, uninstall and preservation of an unowned sentinel. It
records residuals rather than broadly deleting them. It does not create a VM,
download an old installer, change privileges, or configure GPU routes.

Additional required manual evidence: optional desktop shortcut, explicit user
postinstall choice, Add/Remove Programs, launch modes, font and DPI boundary
readability, actual older config migration/backup/rollback, Windows runtime DLL
availability, and multi-physical-GPU routing with authorized restore steps. Stop
and restore snapshot after failure. Export logs then restore/delete the VM using
the operator's normal tooling; no production-host cleanup commands are supplied.

## Primary documentation

- [AppId and uninstall continuity](https://jrsoftware.org/ishelp/topic_setup_appid.htm)
- [Constants: only the opening brace needs doubling](https://jrsoftware.org/ishelp/topic_consts.htm)
- [InstallDelete runs first](https://jrsoftware.org/ishelp/topic_installdeletesection.htm)
- [Icons Parameters](https://jrsoftware.org/ishelp/topic_iconssection.htm)
- [Run Parameters and flags](https://jrsoftware.org/ishelp/topic_runsection.htm)
- [Pinned portable implementation](https://github.com/jrsoftware/issrc/blob/is-6_7_4/isportable.iss)
- [Pinned compiler setup source](https://github.com/jrsoftware/issrc/blob/is-6_7_4/setup.iss)
- [Publisher/integrity verification](https://jrsoftware.org/inno-setup/downloads/verify)
