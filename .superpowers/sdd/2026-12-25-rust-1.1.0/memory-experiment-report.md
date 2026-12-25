# Task0 memory-only experiment — 2026-12-25

## Scope and status

Controller brief: `memory-experiment-brief.md`. Starting commit `60d93fc`;
initial branch clean. Only the local `egui-wgpu` adapter-retention experiment
is implemented. No product expansion, registry/preferences writes, global Cargo
source edits, subagents, pushes, merges or tags. Existing Fix1 scripts untouched.
The <100 MiB private-commit target remains binding. **BLOCKED: hardware still
fails.** The active Cargo patch and vendor directory were removed after recording
the tested candidate; `Cargo.toml`/`Cargo.lock` are restored to baseline. The
candidate's complete source is archived locally under
`artifacts/memory-adapter-retention-20261225/candidate-source`, not active or
presented as a solution. No production code change is retained.

## Candidate and source evidence

For the measured build, `Cargo.toml` patched `egui-wgpu` 0.31.1 to
`vendor/egui-wgpu`; `Cargo.lock` resolved that local crate. The cached source tree, both manifests and README
are preserved; `.cargo-ok`/`.cargo_vcs_info.json` are not copied. Both upstream
licenses were fetched from the pinned upstream commit through jsDelivr after
raw.githubusercontent.com failed (HTTP 503/unavailable).

Upstream revision: `1669e52a7ccfc3489c1b0999b9ed48894a0b3887`.
Archive SHA256: `d319dfef570f699b6e9114e235e862a2ddcf75f0d1a061de9e1328d92146d820`.
Original lib.rs SHA256: `6eaedfc0d5f5b9cdc2637b310517ace3c2d06d598c3c174ec63d9070d13b49b9`.
The global original hash was re-read after the local patch and is unchanged.
Full file-by-file upstream/local comparison:
`artifacts/memory-adapter-retention-20261225/source-inventory.json`.
Only `src/lib.rs` differs among copied files.

Exact source delta: change `RenderState.available_adapters` documentation to
selected-only; immediately after the adapter/device/queue selection match,
under native cfg, `drop(available_adapters)` and shadow with
`vec![adapter.clone()]`. This releases unselected enumeration ownership before
the renderer/RenderState is built or cloned. Existing selector and diagnostics
receive the full list beforehand. The selected adapter/device/queue survive.
No app source, font, features or software selection changes.

Maintenance tradeoff: this is a local fork and changes a public field's inventory
semantics; it requires review/rebasing on updates. GpuRoute reads selected
`adapter`, not `available_adapters`. This is not a permanent fork decision.
Precise patch notes (archived after measurement):
`artifacts/memory-adapter-retention-20261225/candidate-source/GPUROUTE-PATCH.md`.

Reproduction delta in `RenderState::create`, immediately after the selection
match and before `let surface_formats`:

```rust
// Enumeration can create real D3D12 devices for unselected adapters.
// Drop those owners before RenderState is cloned by eframe. Selection
// and its diagnostics above still see the complete enumeration.
#[cfg(not(target_arch = "wasm32"))]
let available_adapters = {
    drop(available_adapters);
    vec![adapter.clone()]
};
```

The other source change is the field doc comment from `All the available
adapters.` to `The selected adapter only (GpuRoute memory experiment).`.
The Cargo delta adds `[patch.crates-io]` with
`egui-wgpu = { path = "vendor/egui-wgpu" }`; the lock delta removes only that
crate's registry `source` and `checksum`. These deltas are now reverted.

## Commands and validation

Process-local `RUSTUP_TOOLCHAIN=stable` and PATH prefix `C:\Users\hc\.cargo\bin`;
all dependency resolution offline. No new dependency API was introduced.

```powershell
cargo fmt --check
cargo clippy --offline --release --bin GpuRoute -- -D warnings
cargo test --offline --release --bin GpuRoute
cargo build --offline --release --bin GpuRoute
```

All four passed; two native mapping tests passed (read-only bytes/handle release,
empty/missing input). Clippy 1.00 s; tests compile 6.86 s; release build 14.43 s.
Build shell output preserved in the evidence directory.

```powershell
$root = 'artifacts/memory-adapter-retention-20261225'
./scripts/validate-rust-probe.ps1 -Exe ./target/release/GpuRoute.exe -Output "$root/native-10x2" -Samples 10
./scripts/measure-rust-idle.ps1 -Exe "$root/native-10x2/runtime/GpuRoute.exe" -Output "$root/idle-hardware.json" -AdapterMetadata "$root/native-10x2/summary.json"
./scripts/measure-rust-idle.ps1 -Exe "$root/native-10x2/runtime/GpuRoute.exe" -Output "$root/idle-software.json" -AdapterMetadata "$root/native-10x2/summary.json" -Software
```

The three commands execute sequentially, not concurrently. Probe script stages
a fresh runtime; idle measurements use only that staged exact executable and
the matching summary. Transcript: `$root/native-validation.log`. All previous
artifacts remain intact. Timings are UI submission, not input-to-present latency;
idle adapter identity is correlated prior same-build evidence, not live telemetry;
GPU memory is unmeasured. No overhead subtraction or working-set substitution.

## Baseline (existing evidence, not remeasured)

`artifacts/idle-fix1-{hardware,software}.json`, build SHA256
`22669b233054dcf8c344880597ed1b4155aa9d39c65e8e045b190fc61b896cdd`.
Hardware private bytes 135000064; CPU private bytes 107311104. Both exceed
104857600 bytes. Existing exact-build probe metadata:
`artifacts/task0-fix1-20261225-190425/native-10x2/summary.json`.

## Candidate results

Exact EXE/runtime: **7552000 bytes (7.2021484375 MiB)**, SHA256
`5b494ec2d8925ccb58c5744fef3f5dc0f3f401bb15ff157c85769d4496d08830`.
Summary SHA256:
`20f773d48f2da611c2ba0c469b8b5b6ff2ff15f4d8667d7afe4e49902a9dc5b8`.
Windows 11 Pro 10.0.26200 x64; Intel Core i5-12400F.

**All 10 hardware + 10 software native probes passed** with 5000 rows,
worker completion, system CJK font (`C:\WINDOWS\Fonts\msyh.ttc`), screenshot
capture and actual expected adapter type. Hardware selected NVIDIA Quadro P1000
(`DiscreteGpu`); software selected Microsoft Basic Render Driver (`Cpu`). First
screenshots for both modes were visually checked: Chinese characters render,
not missing-glyph boxes. Their PNGs and all original BMP/probe JSONs are retained
under `native-10x2/{hardware,software}-0` through `-9` (PNG only sample 0).

| Metric | Hardware | Software/CPU |
| --- | ---: | ---: |
| Private bytes average | 114537676.8 | 29714841.6 |
| Private bytes min | 114085888 | 26726400 |
| Private bytes max | 118603776 | 56610816 |
| Private MiB average / max | 109.2316 / 113.1094 | 28.3383 / 53.9883 |
| Working-set bytes average | 93597696 | 58148044.8 |
| Working-set bytes max | 97652736 | 71024640 |
| Idle CPU % total machine / one core | 0 / 0 | 0 / 0 |
| Observation ms (after 5 s warmup) | 10150.4011 | 10137.2142 |
| First UI submission median ms | 237.4093 | 249.88105 |
| First UI nearest-rank p95 ms (n=10) | 273.5862 | 253.1638 |

Both idle reports have ten samples and matching staged path/process path/hash;
hardware and CPU were measured sequentially. Samples drop after the first
observation (hardware 118603776 to 114085888; CPU 56610816 to 26726400);
no samples are removed. A reported 0% is sampled process CPU-time resolution,
not a claim that execution consumes literally no CPU forever.

Relative to the older baseline, average private commit falls about 19.51 MiB
on hardware and 74.00 MiB on CPU. This is a useful feasibility signal, not a
controlled repeated A/B effect estimate. **Every hardware sample still exceeds
104857600 bytes; neither averaging nor discarding startup overhead can pass it.**
CPU samples pass, but the joint gate fails. Clean-machine compatibility, GPU
memory, accessibility interaction, input latency and broader acceptance remain
unproven; feature retention is not a full accessibility test.

## Disposition and next gate

The experiment is not retained as an active dependency change because it fails
the joint target. Its complete local source, immutable staged executable,
measurements, source inventory and logs remain under the evidence root. Old
artifacts are untouched. The fallback one-shot `Device::poll` experiment was
**not run**: the brief conditions it on no useful adapter-retention improvement,
whereas this experiment shows a substantial reduction but insufficient hardware
headroom. No every-frame waits or speculative rewrites were added. Any further
bounded candidate needs controller direction/review; no automatic waiver.

Controller should review this evidence and retain the Task0/expansion block.
Only this report is committed; generated artifacts stay local as in Fix1.
