# Task0 bounded one-shot poll experiment — 2026-12-25

## Scope and design

Starting point: `11918f6`, clean tracked branch; prior evidence in
`memory-experiment-report.md`. Only the owned, archived adapter-retention patch
is restored into `vendor/egui-wgpu` with its local Cargo override. No product
expansion, feature/font/window geometry changes, global Cargo edits, script
edits, subagents or pushes/merges. Evidence root:
`artifacts/memory-poll-20261225/`. No acceptance or gate waiver is asserted.

Diagnostic switch: `GPUROUTE_PROBE_POLL_ONCE` is an explicit **evidence-directory
path**, not a boolean. Unset means reference behavior, with no poll worker.
When set, the selected device is cloned into a single optional pending task.
After reaching update frame 3 (earlier frames already submitted), `.take()`
starts one background worker that sleeps two seconds, writes `poll-start.json`,
calls `Device::poll(wgpu::Maintain::Wait)` once, writes `poll-complete.json`, and
signals completion/repaint. Logs use an additional process-ID subdirectory, so
sequential probe evidence does not overwrite prior runs. Completion is not
inferred from a surviving GUI; a missing completion file is a failed/incomplete
diagnostic. No UI-thread or per-frame wait and no trimming/accounting changes.

Native screenshot probes wait for this diagnostic to complete before requesting
their screenshot, preserving the existing 25-second probe timeout and script's
40-second process timeout. Normal env-unset screenshots remain unchanged.
The enhanced idle script retains its original 5-second warmup/10 samples and
bounded close behavior. It is not modified.

## Source evidence and documentation

Exact cached source, read-only:

- `wgpu-24.0.5/src/api/device.rs:17-22,35-46`: Device clone/thread traits;
  `poll` resource cleanup and blocking semantics.
- `wgpu-core-24.0.5/src/device/queue.rs:120-127`: submission triage/mapping.
- `wgpu-core-24.0.5/src/device/life.rs:258-266`: completed encoders drop command
  buffer resource trackers.
- `wgpu-types-24.0.0/src/lib.rs:4824-4840`: `MaintainResult` has
  `is_queue_empty()` but no Debug implementation; completion log records this
  boolean as **queue empty at poll start**, not permanent queue state.

Context7 resolve succeeded for `/gfx-rs/wgpu`; its version-24.0.5 query returned
no matching documentation. The exact fetched local version's source is therefore
the API authority; no claim of current online API verification. Initial Clippy
caught an attempted Debug-format of MaintainResult. It was corrected before any
candidate build/measurements; the original failed log remains preserved.

## Build commands

Process-local PATH prefix `C:\Users\hc\.cargo\bin`,
`RUSTUP_TOOLCHAIN=stable`; dependency resolution offline.

```powershell
cargo fmt
cargo fmt --check
cargo clippy --offline --release --bin GpuRoute -- -D warnings
cargo test --offline --release --bin GpuRoute
cargo build --offline --release --bin GpuRoute
```

Logs: `build-validation.log` (initial compiler failure),
`build-validation-fixed.log` (corrected run).
Corrected format check, strict release Clippy, release build and both native
font-mapping tests passed (Clippy 0.42 s, test compilation 4.64 s, release build
14.18 s).

## Controlled measurement commands

```powershell
$root = 'artifacts/memory-poll-20261225'
Remove-Item Env:GPUROUTE_PROBE_POLL_ONCE -ErrorAction SilentlyContinue
./scripts/validate-rust-probe.ps1 -Exe ./target/release/GpuRoute.exe -Output "$root/reference-native-10x2" -Samples 10
$exe = "$root/reference-native-10x2/runtime/GpuRoute.exe"
$metadata = "$root/reference-native-10x2/summary.json"
./scripts/measure-rust-idle.ps1 -Exe $exe -Output "$root/reference-idle-hardware.json" -AdapterMetadata $metadata
$env:GPUROUTE_PROBE_POLL_ONCE = "$root/idle-hardware-poll-events"
./scripts/measure-rust-idle.ps1 -Exe $exe -Output "$root/polled-idle-hardware.json" -AdapterMetadata $metadata
$env:GPUROUTE_PROBE_POLL_ONCE = "$root/idle-software-poll-events"
./scripts/measure-rust-idle.ps1 -Exe $exe -Output "$root/polled-idle-software.json" -AdapterMetadata $metadata -Software
```

Actual commands used absolute evidence paths and restore the caller's prior
process-local environment in `finally`. All commands run sequentially.
`reference-and-poll.log` is the full transcript. The reference native probes
provide adapter metadata from this exact build, never reused from an older
executable. Reference versus polled idle runs use the same staged executable.
If the polled hardware remains over target, no extra 20 polled native probes
are needed to pretend a failed route passed; investigation will stop after
the optional natural-settling observation.

Complete app source/config delta preserved as `main-candidate.rs`,
`Cargo-candidate.toml`, `Cargo-candidate.lock`, `candidate.patch`; the copied
vendor source is byte-identical to the prior archived candidate (lib.rs SHA256
`4e41f612dea6117c505dde4b58dd7d0bf12b9293eba5b51c3eecf8025f888300`).

## Measurements and disposition

**BLOCKED. The one-shot poll completed promptly but did not materially reduce
hardware private commit.** Every standard hardware sample, polled or unpolled,
remains above 104857600 bytes. No additional rewrite or tuning was attempted.

Exact EXE/runtime size: **7579136 bytes**, SHA256
`b69ecbf3f26b40f85cc01f7f00ac40b7c152c26313983abcd43225458f3bddbf`.
Summary: `reference-native-10x2/summary.json`, SHA256
`0077be2e879bb83cbcd785235dcf92d2dcc85e017b0d685638f702de970af25c`.
Windows 11 Pro 10.0.26200 x64, Intel Core i5-12400F.

All **10 hardware + 10 software env-unset native probes passed** with 5000 rows,
completed worker, CJK font and screenshots. Hardware: NVIDIA Quadro P1000,
`DiscreteGpu`; software: Microsoft Basic Render Driver, `Cpu`. The two sample-0
PNGs were visually inspected and show readable Chinese text with
`C:\WINDOWS\Fonts\msyh.ttc`; originals remain under `reference-native-10x2`.
Accessibility/font/renderer feature flags and geometry are unchanged, but this
does not constitute a full accessibility interaction test.

### Original enhanced idle script: five-second warmup, ten samples

| Metric | Unpolled hardware | Polled hardware | Polled CPU |
| --- | ---: | ---: | ---: |
| Private bytes average | 113530470.4 | 115430195.2 | 30497587.2 |
| Private bytes min | 113078272 | 114978816 | 27463680 |
| Private bytes max | 117600256 | 119492608 | 57802752 |
| Private MiB average | 108.2711 | 110.0828 | 29.0848 |
| Private MiB max | 112.1523 | 113.9570 | 55.1250 |
| Working-set bytes average | 93737779.2 | 93847552 | 58201292.8 |
| Working-set bytes max | 97800192 | 97902592 | 71077888 |
| Idle CPU % total machine / one core | 0 / 0 | 0 / 0 | 0 / 0 |
| Observation ms | 10140.5089 | 10124.5290 | 10113.1366 |

All three reports have matching staged/process paths, exact SHA256 and ten raw
samples. Adapter identity is correlated prior same-build native evidence, not
live idle telemetry. CPU zeros reflect process CPU-time sampling resolution,
not an assertion of zero execution forever. No samples were omitted; no
working-set trims, overhead deductions or accounting substitutions were used.
GPU memory is unmeasured. Runtime inventory excludes only installed system
fonts/OS libraries/drivers and does not prove clean-machine compatibility.

### Poll execution, not assumed completion

- Hardware PID 5364: `idle-hardware-poll-events/5364/poll-start.json` at
  2308.6813 ms from app start; completion at 2308.9343 ms; poll duration
  **0.0531 ms**, queue empty at poll start = true.
- CPU PID 18204: `idle-software-poll-events/18204/poll-start.json` at
  2332.0604 ms; completion at 2332.2561 ms; poll duration **0.0380 ms**,
  queue empty at poll start = true.
- Each run has exactly one start and one completion record. Neither call blocked.
  Logs precede/follow the actual call; completion was explicitly checked.

Polled hardware average was approximately **1.81 MiB higher**, not lower, than
the same-build unpolled observation. This single sequential A/B comparison is
not a repeated statistical causality estimate; opt-in logging/worker/repaint
are also diagnostic overhead. It is sufficient to reject this candidate as
the requested hardware memory fix on this host. A source-backed possible
cleanup is not proof of actual retained resources: both calls reported an
already-empty submission queue. Polled CPU is below target, but hardware fails.

Because polled hardware failed, the conditional extra 10+10 **polled** native
probes were not run. The 20 completed native probes above are explicitly the
env-unset reference build probes, not evidence that polled native screenshots
or blocked-poll timeout handling were exercised.

### Supplementary natural settling (unpolled, not a gate substitution)

One additional hardware process from the identical staged EXE was sampled once
per second for 40 seconds with the poll environment unset. Its complete raw
record is `natural-settling-hardware.json`, including **all samples 1–40**,
exact process path/hash and matching metadata hash. This was a standalone
PowerShell observation, not a change to the enhanced idle script: start exact
EXE, record stopwatch/PrivateMemorySize64/WorkingSet64/TotalProcessorTime every
second for 40 iterations, verify hash/path, write JSON, close with ten-second
deadline and PID-specific forced stop on failure. The shell budget was 90 s;
the actual observation lasted 40646.5553 ms, with a CPU-time delta of 312.5 ms
including startup (not comparable to the standard idle-only CPU window).

| Natural observation window | Private bytes avg / min / max | Working-set bytes avg / max |
| --- | ---: | ---: |
| All 1–40 s | 114041139.2 / 113295360 / 118362112 | 93936640 / 97775616 |
| Samples 6–15 (6.107–15.227 s) | 113788518.4 / 113336320 / 117858304 | 93713203.2 / 97775616 |
| Samples 31–40 (31.415–40.496 s) | 113295360 / 113295360 / 113295360 | 93253632 / 93253632 |

First sample: 118362112 private bytes. Later samples settle to **108.046875
MiB**, still above 100 MiB. This characterizes limited natural settling only;
it does not identify a particular driver cache or establish ownership of those
allocations. No late-only result replaces or excuses the failed standard
five-second-warmup measurement, and even the late result does not pass.

## Final preservation and rollback

The unsuccessful candidate has been removed from the active tree, not erased:
`candidate-source/` holds the complete vendor source/licenses/patch provenance;
`main-candidate.rs`, Cargo snapshots and `candidate.patch` preserve the complete
app/config experiment. Their build EXE, 20 native probe directories, all idle
JSONs, poll events, natural-settling samples and logs remain under the evidence
root. All older evidence is untouched. App candidate source SHA256:
`7d751da7a2d4ac9ed8bfd869e84fece5b5fae3e8eb416dae8c6b0b3e4ea2aae2`.

`src/main.rs`, `Cargo.toml`, `Cargo.lock`, scripts and platform source were
verified byte-equivalent in Git to starting `11918f6`; there is no active vendor
override. The global cached upstream lib.rs still has SHA256
`6eaedfc0d5f5b9cdc2637b310517ace3c2d06d598c3c174ec63d9070d13b49b9`.
Only this report is committed. Generated artifacts remain local, consistent
with the prior report contract. No unsuccessful configuration is presented as
a solution. Investigation stops here: **Task0 remains blocked; independent
controller review decides any future bounded experiment, not the implementer.**
