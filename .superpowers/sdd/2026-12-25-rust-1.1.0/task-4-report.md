# Task4 remaining release acceptance

Base: `6b13415`, isolated `rewrite/1.1.0`; Task0–3 not reimplemented.

## Outcome: DONE_WITH_CONCERNS; release BLOCKED / NOT ACCEPTED

Packaging/workflow/resource/license/verifier implementation is complete locally.
The real installer compiler was obtained safely in upstream portable mode and an
actual production-identity candidate installer compiled successfully, but was
NEVER executed. Hardware/WARP smoke, license export, full runtime accounting,
10+10 runs, idle memory/CPU, WDDM memory counters, demo sizes and native read-only
scan all passed on the intermediate fully licensed build.

Self-review caught its direct VCRUNTIME140 dependency. The supported static-CRT
packaging correction rebuilt and passed all tests, strict lint, staged/ZIP
smoke, ten hardware plus ten WARP real-window samples, idle checks and extended
matrix. Direct imports no longer include VCRUNTIME/MSVCP or dynamic UCRT API
sets. Earlier exact hashes are **INTERMEDIATE**, not final evidence.

Already fixed and retested: missing PE resources; original tag/draft-release
publication path; permanent-demo installer shortcuts; omitted upstream/font/std
notices; ZIP epoch timestamps; process deadline termination race. Added a
pre-UI `--export-notices NEW_FILE` solely to make the standalone EXE carry and
export its full notices, with create-new protection and unit coverage.

No production preferences/configuration changed: before/after hashes pass.
No app actions, production AppId installs, system installs, dispatch, push,
tag, merge, draft/release or subagents. No source edits outside task packaging
scope except the narrowly necessary notice exporter. Renderer pins/features
and upstream implementation remain unchanged.

External acceptance remains BLOCKED. One existing running Hyper-V VM was found
read-only, but no approved disposable/clean target or snapshot was established;
it was not accessed or modified. WPR exists, no WPA/PresentMon was found, and no
trace session or privilege changes were made. Native scale-boundary capture
failed closed because the owned window was not foreground; no unrelated screen
was captured and navigation/scroll messages were not sent. This is UNAVAILABLE,
not a pass. Native first-interactive/input-to-present, Windows10/clean-machine,
actual-old installer lifecycle, multi-GPU routing and manual actions remain open.

## Final evidence and handoff

Authoritative evidence: `docs/rust-1.1.0-evidence.json`,
`artifacts/task-4-static-candidate/`, `artifacts/task-4-static-ui/summary.json`,
`artifacts/task-4-static-matrix/matrix.json`. All final validation commands exited
0, except the intentional dynamic-CRT rejection (101). No local gate failed in
the final immutable UI summary. External mandatory gates remain unpassed.

| Asset | Bytes | SHA256 |
| --- | ---: | --- |
| EXE | 13,542,400 | `DC1C67DDB766359015BB1BE1D0F8AD8758E06C25C066CDADE82AC9B31459ED26` |
| Portable ZIP | 4,207,064 | `6C2C7235D59B1F5FE84DA89730EB288AFF8F0B2472AC1DEF6FBB24F998AB7E68` |
| Compiled installer | 5,020,693 | `4FA77E382C8D1A433DA7D873FE767F1CD464955216203CDE44F3A0C72E389E39` |

Complete runtime **18,621,980 bytes**, all files counted. EXE <=15MiB and runtime
<=20MiB PASS. Actual ISCC compile exit 0, 2.875 seconds. PE x64, FileVersion
1.1.0.0, ProductVersion1.1.0, original icon seven images, resource types3/14/16.

Final measured idle private mean/max: hardware **148.27734375 MiB**, WARP
**122.19921875 MiB**; no samples/outliers discarded, no GPU/runtime overhead
subtraction. Hardware headroom is only ~1.72MiB: PASS for this observation, not
cross-host assurance. Working-set maxima116.03125/108.3203125MiB. CPU total-machine
hardware0%, WARP0.0257077556% (one-core0/0.308493067%) over10113.2014/10129.8873ms.
Both <1% local idle gate PASS; zero observed delta is not absolute zero usage.

| CPU-only metric ms | Hardware median / P95 | WARP median / P95 |
| --- | --- | --- |
| First UI callback | 227.28475 / 235.6663 | 210.4799 / 217.1936 |
| First list from ready | 7.5086 / 11.2457 | 8.6808 / 8.8438 |
| Scan commit | 62.2174 / 65.1909 | 78.5298 / 85.0487 |
| Search controller | 4.63485 / 4.6634 | 4.6893 / 5.9088 |
| Search through next UI | 6.8902 / 7.3194 | 8.5203 / 9.6381 |
| Process through scenario/screenshot/clean exit | 2464.7736 / 2481.7645 | 2634.63375 / 2654.5028 |

Each backend n=10, alternating Chinese-dark/English-light, 5000 rows. Warm caches;
no cold-boot or actual first-interactive/input-to-present claim. The full process
duration includes scenario/screenshot/exit and is NOT startup latency.
GPU counters were valid PID-correlated WDDM single observations: hardware
dedicated41,201,664/shared45,408,256 bytes, committed86,609,920 plus4096 on another
adapter instance; WARP dedicated14,393,344, shared24,510,464+17,539,072,
committed25,108,480+31,932,416. Separate instances retained in JSON; never add
dedicated/shared/committed together or label these peaks.

Final hardware/WARP Chinese-dark/English-light and native-readonly-settings
screenshots inspected visually: glyphs, selected row, unavailable-GPU warning,
long-path truncation and backend identity render. Partial final row/controls
are clipped at the viewport edge; no claim of perfect layout or manual scroll
acceptance. Settings expose actual renderer and Segoe UI/Cascadia Mono fallback.
Real high-DPI/scale boundary remains UNAVAILABLE due foreground privacy guard.

Final `-SmokeBackend software` staged/ZIP path also PASS for the same EXE hash
and runtime sum. An initial separate shell omitted the toolchain PATH and failed
to find cargo before packaging finished; rerun with the toolchain PATH in a new
output directory passed. No failed/intermediate output is used for final claims.
All PowerShell files parsed; actionlint and19 negatives passed; deterministic
embedded-notice check passed. Final production/config preservation comparisons
passed again after static-CRT UI/matrix and WARP packaging.

## Owned implementation map

- `.github/workflows/release.yml`: branch/PR/manual candidate checks, read-only
  token, no tag condition or release publication, staged/ZIP WARP checks,
  installer compilation only and artifact retention.
- `Cargo.toml`, `Cargo.lock`, `build.rs`, `.cargo/config.toml`,
  `assets/gpuroute.rc`: pinned `embed-resource =3.0.6`, original icon and version
  resource, MSVC static CRT with fail-closed build guard. No renderer migration.
- `src/main.rs`: only early, capability-exclusive `--export-notices NEW_FILE`
  parsing/export and tests; notices are embedded with `include_bytes!` and
  exported with create-new semantics before UI/config/native services initialize.
- `assets/third-party/**`, `.gitattributes`: exact upstream/root/font/Rust/Inno
  license inputs, SHA256/revision provenance, full deterministic embedded notices,
  newline preservation; Microsoft CRT redistribution terms explicitly separate.
- `installer/GpuRoute.iss`, `scripts/GpuRoute-live.cmd`,
  `docs/candidate-README.txt`: stable production AppId, full runtime source,
  explicit live shortcuts/launcher; unchecked optional postinstall action.
- `scripts/candidate-common.ps1`: checked bounded child lifetime, immutable hash
  assertions, screenshot/scenario/backend validation and median/nearest-rank P95.
- `scripts/get-candidate-tools.ps1`: pinned upstream download/digest/publisher,
  official portable extraction, recorded tool provenance; no global installation.
- `scripts/collect-third-party.ps1`, `update-embedded-notices.ps1`: resolved
  dependency notices, exact upstream omissions, complete default-font/std/engine
  texts and deterministic check mode.
- `scripts/package-candidate.ps1`, `verify-pe-resources.ps1`: original icon
  image-by-image verification, real x64 version/resources/imports, complete byte
  inventory, standalone notice export, staged and ZIP-extracted smoke, hashes.
- `scripts/verify-final-ui.ps1`, `verify-candidate-matrix.ps1`: exact-build
  hardware/WARP distributions/idle/modules/GPU counters and demo/read-only matrix.
- `scripts/capture-preview-boundaries.ps1`: isolated mock-only scale config,
  own-window foreground guard; attempted boundary evidence remains UNAVAILABLE.
- `scripts/test-candidate-contracts.ps1`, `test-installer-disposable.ps1`:
  negative/static safety tests and guarded external-only actual installer lifecycle.
- `scripts/export-acceptance-evidence.ps1`: whitelist-only compact tracked JSON
  without personal paths, preserving raw measured values and unmet external gates.
- `docs/rust-1.1.0-{acceptance,installer-validation,third-party}.md`,
  `docs/rust-1.1.0-evidence.json`, `docs/release-notes-1.1.0-candidate.md`:
  acceptance ledger, reproducible runbook, inventory, evidence, unpublished notes.

## Commands and verification boundaries

All foreground/background shell commands had explicit timeouts. Long commands
redirected logs under ignored `artifacts/`; only completion notifications were
used, without background polling. Bounded script-owned child cleanup was tested;
no broad process cleanup or deletion was used.

Commands executed (repository-relative; each script output directory was new):

```powershell
cargo fmt --check
cargo test --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo build --locked --release --bin GpuRoute
./artifacts/task-4-tools-verified/actionlint/actionlint.exe -shellcheck= -pyflakes= .github/workflows/release.yml
./scripts/test-candidate-contracts.ps1 -Output artifacts/task-4-contracts-static
./scripts/update-embedded-notices.ps1 -WorkDirectory artifacts/task-4-static-notices-check -Check
./scripts/package-candidate.ps1 -Output artifacts/task-4-static-candidate
```

Actual ISCC invocation used `/DRuntimeSource=<staged GpuRoute directory>`,
`/O<artifact directory>`, `/DAppVersion=1.1.0`,
`/DOutputBaseFilename=GpuRoute-v1.1.0-Setup`, `installer/GpuRoute.iss`.
It compiled only; no product installer executable was started.
The exact staged EXE/hash/runtime were passed to `verify-final-ui.ps1 -Samples 10`
and `verify-candidate-matrix.ps1 -IncludeReadOnly`. Final JSON was exported from
their matching summary and manifest, plus contracts and tool provenance.

Negative CRT test temporarily set only process-local
`RUSTFLAGS=-C target-feature=-crt-static`, ran `cargo check --locked --bin GpuRoute`,
and verified the intended build-guard failure; original process flags restored
in `finally`. This is an expected negative PASS, not a build regression.
Other negatives include malformed/missing smoke state, wrong hash/version/rows/
renderer/scenario, missing screenshot, invalid expected hash, nonzero/deadline
child exit, unsupported mode combinations and host installer refusal. See the
19-case machine-readable contract list for exact cases; native/manual failures
are not replaced by these unit/static contracts.

## Environment, preservation and unavailable resources

Reference: Windows 11 Pro 10.0.26200 x64, i5-12400F, Quadro P1000;
hardware device reports DiscreteGpu, WARP Microsoft Basic Render Driver/Cpu.
Rust 1.101.0 and MSVC 14.52.37025. No Windows 10 host or clean OS baseline.
All module paths were retained only in ignored raw evidence; the tracked JSON
keeps module names/origin classifications. Before/after production and preview
config existence/hashes and sorted GPU preference values were compared, without
writing those data. Stable refs checked read-only:
`main=dd1f921279c3614c7ca23cb81f169ca194d0e650`,
`v1.0.3=9ce280386992d4405bc5019739646bc85a1d42cc`.
No Git remote query/mutation was needed for this task.

Portable tool provenance: official Inno 6.7.4 package SHA256
`A549929319F9120716677C685535CA4671E4B937B5FDC87E2585F32D8EB30E8C`,
valid Pyrsys B.V. signature; extracted ISCC SHA256
`F02FA0E5F237B47D7ED1EDAE9B991866EC94FE02AF61EB6A73E94F92FE8E0604`.
actionlint 1.7.12 Windows amd64 ZIP SHA256
`6E7241B51E6817EA6A047693D8E6FED13B31819C9A0DD6C5A726E1592D22F6E9`.
Exact authoritative URLs/signature metadata are in the tracked evidence.

Required external resources/actions are itemized in the acceptance ledger;
specifically actual v1.0.3 onedir contents must be inventoried before proposing
any residual cleanup. No broad `_internal`, Qt, Python, installation-directory
or user-data deletion is justified by this local work. Clean Windows runtime,
actual live/manual/multiple-physical-GPU behavior, UI boundary/input/scroll
acceptance and real input/presentation latency remain separately unpassed.
