# Task 0 fix round 1

Status: reviewer fixes implemented and validated; **Phase 0 remains BLOCKED FOR EXPANSION** by private-commit memory. Memory investigation and validation fixes only. No domain/persistence/scanner/full UI expansion until resolved with evidence or explicit new authorization.

Implementation commit: `a5788040d685029d6c54877f0dc291f481a8dcfb` (`fix: enforce phase zero hold and complete runtime probe evidence`). This report is committed separately after that change.

## Scope and corrected ruling

- Corrected `docs/rust-1.1.0-progress.md` and `docs/superpowers/plans/2026-12-25-rust-1.1.0.md`: proposal §1's size/time/memory stop-expansion requirement is binding; §8 does not override it. Local size/Chinese/true CPU feasibility passes do not authorize migration expansion. Task 0's complete gate is unchecked.
- Binding `docs/rust-1.1.0-approved-proposal.md` unchanged. The earlier Task 0 report remains historical evidence; its permissive ruling is superseded by this correction.
- No Rust sources, Cargo files or font modules changed; no build/clippy/test rerun. No production preferences/settings accessed. No subagents, push, tag, merge or publication. Original checkout untouched.

## Runtime and sample validation

`scripts/validate-rust-probe.ps1` now:

- Requires `Samples` in 10–100, and independently checks the actual sample count for each backend before reporting success. No quick/nonacceptance mode.
- Checks EXE <=15 MiB and **complete declared runtime set <=20 MiB before GUI launch**. Default current probe runtime is the EXE alone. `-RuntimeDirectory` supplies a runtime-only tree containing that EXE, recursively including hidden files and preserving relative resource paths. Rejects PDB/build-cache input instead of counting it as runtime or silently distributing it.
- Refuses existing output directories, makes a fresh `runtime/` stage and runs its staged EXE, not the mutable build output. Checks executable SHA256 before/after validation and staged bytes against input total.
- Writes `runtime-manifest.json` and embeds it in `summary.json`: relative filename, individual byte sizes and SHA256, total bytes, source/staged executable paths, exclusions/declaration. Only Windows-installed fonts/OS libraries/display drivers are excluded. This is not a clean-machine dependency proof; callers must supply all required bundled dependencies.
- Bounds each GUI to 40 seconds with cleanup in `finally`; bounds OS/CPU CIM queries to 10 seconds each. The finite sample range bounds total planned work.

For a future product runtime, first assemble an explicit runtime-only directory, then run:

```powershell
.\scripts\validate-rust-probe.ps1 -Exe <runtime-dir>\GpuRoute.exe -RuntimeDirectory <runtime-dir> -Samples 10 -Output artifacts\<new-evidence-dir>
```

## Idle identity enhancement

`scripts/measure-rust-idle.ps1` requires `-AdapterMetadata <validate-summary.json>`. Before starting any GUI, it validates executable SHA256 and an unambiguous actual adapter/device type from the requested backend's prior native probes. It records executable path, actual process path, executable hash, OS/CPU, UTC timestamp, adapter identity, and metadata path/hash.

This is explicitly **prior same-build/backend correlation**, not live adapter telemetry from the idle process. It cannot prove the OS selected the same adapter again if environment/preferences changed. Private bytes remain `PrivateMemorySize64`, working set remains separately reported, and GPU memory remains explicitly unmeasured. Existing output files are refused; process cleanup retains the ten-second close/kill bound. Observation remains five seconds settling plus ten one-second samples.

No idle observation ran, to avoid interfering with the controller's experiments. The controller can run these **sequentially**, only when other rendering/build experiments are idle:

```powershell
$base = 'artifacts\task0-fix1-20261225-190425\native-10x2'
.\scripts\measure-rust-idle.ps1 -Exe "$base\runtime\GpuRoute.exe" -AdapterMetadata "$base\summary.json" -Output artifacts\idle-fix1-hardware-new.json
.\scripts\measure-rust-idle.ps1 -Exe "$base\runtime\GpuRoute.exe" -AdapterMetadata "$base\summary.json" -Software -Output artifacts\idle-fix1-software-new.json
```

For rebuilt experiments, first create a fresh probe summary from that exact build; old metadata is intentionally rejected when hashes differ.

## Executed commands and results

Evidence root: `artifacts/task0-fix1-20261225-190425/` (ignored local artifacts; all prior evidence preserved).

1. Parsed both scripts with `[Management.Automation.Language.Parser]::ParseFile`: zero parse errors.
2. `validate-rust-probe.ps1 -Samples 0 -Output <root>/zero`: rejected by parameter validation, before script body/GUI. `-Samples -1` similarly rejected.
3. Built `<root>/oversize-input` containing the current EXE and a 21 MiB `required-resource.bin` (bounded `FileStream.SetLength`). Ran validator with `-Exe <fixture>/GpuRoute.exe -RuntimeDirectory <fixture> -Output <root>/oversize-output`: rejected with `Runtime size gate failed`; output directory not created, so no staging or GUI launch occurred.
4. Runtime fixture containing EXE plus `GpuRoute.pdb`: rejected with debug/build-artifact error before GUI launch.
5. Idle script with `{"sha256":"wrong-build","samples":[]}` metadata: rejected before GUI launch. Structurally checked identity fields, distinct private/working-set fields, `finally`, and bounded close. Executed only the idle metadata preamble (up to but excluding process-launch argument preparation), using real summary/staged executable, for both hardware/software: both accepted, OS/CPU collection succeeded, **no idle GUI launched**.
6. `.\scripts\validate-rust-probe.ps1 -Samples 10 -Output artifacts\task0-fix1-20261225-190425\native-10x2`: **20/20 passed**, 10 hardware plus 10 software, staged EXE immutable through the runs. All 5000-row/worker/font/backend/exit checks passed; screenshot BMPs and sample-zero PNGs generated. No new visual legibility claim beyond the prior inspected screenshots.
7. Independently checked report count=20, each backend count=10, manifest <=20 MiB, and staged executable hash equal to summary hash. `git diff --check`: passed (only expected LF/CRLF notices).

Native results:

- EXE and full declared runtime: **7,552,512 bytes**, one runtime file, no PDB/cache counted.
- SHA256: `22669B233054DCF8C344880597ED1B4155AA9D39C65E8E045B190FC61B896CDD`.
- Windows 11 Pro 10.0.26200 64-bit; 12th Gen Intel Core i5-12400F.
- Hardware: NVIDIA Quadro P1000 / DiscreteGpu, 10/10; first-UI CPU-submission median **227.0101 ms**, nearest-rank P95 **272.5507 ms**.
- Software: Microsoft Basic Render Driver / Cpu, 10/10; first-UI CPU-submission median **209.1918 ms**, nearest-rank P95 **223.7761 ms**.
- Warm local runs, not controlled cold boot; CPU submission is not input-to-present or final interactive timing. This run does not remeasure memory or establish platform acceptance.

## Remaining block and coverage limits

Latest existing representative private commit remains **127.9 MiB hardware / 103.6 MiB software**, above <100 MiB. No new idle numbers or reclassification supplied here; controller/investigator memory-only work may continue. GPU allocation, final input/search latency, clean Windows 10/11, multi-GPU and installer acceptance remain incomplete. No broad migration or merge authorization follows from these fixes.

Timeout kill branches and a full enhanced idle-report write were reviewed structurally, not forced/exercised with a hanging GUI. Missing-dependency discovery still needs clean-machine tests; a caller-declared runtime manifest is not a dynamic dependency resolver.
