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
& ./artifacts/tools-new/inno-portable/ISCC.exe "/DRuntimeSource=$runtime" "/O$output" /DAppVersion=1.1.0 /DOutputBaseFilename=GpuRoute-v1.1.0-Setup installer/GpuRoute.iss
if ($LASTEXITCODE -ne 0) { throw 'Installer compile failed' }
$exe = Join-Path $runtime 'GpuRoute.exe'
$hash = (Get-FileHash $exe -Algorithm SHA256).Hash
./scripts/verify-final-ui.ps1 -Exe $exe -ExpectedHash $hash -RuntimeDirectory $runtime -Output artifacts/ui-final-new -Samples 10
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

- Production AppId remains `{8D6E4A21-3C9B-4E12-9A77-21D9C04E6B11}`.
  Inno uses it for uninstall-log continuity and the `_is1` registry identity.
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
- [InstallDelete runs first](https://jrsoftware.org/ishelp/topic_installdeletesection.htm)
- [Icons Parameters](https://jrsoftware.org/ishelp/topic_iconssection.htm)
- [Run Parameters and flags](https://jrsoftware.org/ishelp/topic_runsection.htm)
- [Pinned portable implementation](https://github.com/jrsoftware/issrc/blob/is-6_7_4/isportable.iss)
- [Pinned compiler setup source](https://github.com/jrsoftware/issrc/blob/is-6_7_4/setup.iss)
- [Publisher/integrity verification](https://jrsoftware.org/inno-setup/downloads/verify)
