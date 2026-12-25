# Approved memory-target amendment — 2026-12-25

After the recorded Phase0 block and bounded memory experiments, the user explicitly selected:

> 将内存目标调整为低于 150 MiB，继续 egui 迁移

This changes ONLY the reference-machine process-private-commit target from <100MiB to **<150MiB**, and authorizes continuing the approved Rust + windows-rs + egui/eframe migration. The final complete application must still be measured against the revised target; the bare probe passing is not full product acceptance.

All other approved requirements remain unchanged: complete behavior, real CPU rendering, Chinese fonts, EXE<=15MiB/full runtime<=20MiB, performance metrics and honest provenance, preview isolation/no automated production writes, Windows10/11 and hardware/installer acceptance before merge/release, unchanged stable v1.0.3 history/releases. No authorization to silently raise any other target follows.

The immutable archived proposal remains the historical approved design, interpreted together with this later explicit amendment. Baseline128.7MiBhardware/102.3MiBCPU exact-build measurements now fit the revised preliminary target; this is not a promise the complete application will fit without further optimization.

The failed selected-only adapter/poll experiments remain archived. No local dependency fork is adopted merely because it was tested: use the original pinned baseline initially and revisit only if full-application measurements justify that maintenance cost.
