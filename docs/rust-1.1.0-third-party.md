# Candidate dependency and runtime inventory

This is an engineering inventory, not a legal opinion or clean-machine approval.
The acceptance ledger identifies the exact tested binary and its complete bundle.

## License coverage

`collect-third-party.ps1` conservatively inventories all 218 resolved Windows
dependency packages, including build tools and dependencies that the linker may
discard. It preserves declared license alternatives and original copyright,
LICENSE/NOTICE/COPYING and bundled-font license texts. It does **not** claim all
218 packages contribute executable bytes.

| Key component | Version | Declared license / source |
| --- | --- | --- |
| eframe / egui / egui-wgpu | 0.31.1 | MIT OR Apache-2.0 |
| wgpu | 24.0.5 | MIT OR Apache-2.0 |
| windows-rs | 0.58.0 | MIT OR Apache-2.0 |
| serde_json | 1.0.157 | MIT OR Apache-2.0 |
| json-syntax | 0.13.1 | MIT/Apache-2.0, original declaration preserved |
| ttf-parser | 0.25.1 | MIT OR Apache-2.0 |
| AccessKit | 0.17.1 | MIT OR Apache-2.0; Chromium notice also retained |
| epaint_default_fonts | 0.31.1 | (MIT OR Apache-2.0) AND OFL-1.1 AND Ubuntu-font-1.0 |
| embed-resource (build only) | 3.0.6 | MIT |
| Rust standard library/runtime | 1.101.0 | Pinned toolchain's full standard-library copyright/dependency inventory; includes its license exceptions |
| MSVC CRT (linked code) | Installed licensed MSVC toolchain | Microsoft Visual Studio / Distributable Code terms, **not** the application's MIT license |
| Inno Setup installer engine | 6.7.4 | Original Inno Setup license and engine copyright/website retained |

25 published crates omitted root license files. Their exact `.cargo_vcs_info.json`
revisions were used to fetch upstream root notices, recorded with SHA256 in
`assets/third-party/sources.json`. `epaint_default_fonts` also receives the egui
root license from its verified identical revision, in addition to **all** font
`.txt` notices (Hack/Bitstream/DejaVu, Ubuntu, Noto/OFL, emoji icon font).
`raw-btree`'s exact upstream README offers Apache-2.0 but omits the linked text;
the inventory includes that README plus complete standard Apache-2.0 terms.
`hexf-parse`'s CC0 dedication is retained in its upstream README.

The exact Rust toolchain `COPYRIGHT-library.html` and signed portable Inno
package's license are pinned in `runtime-sources.json`. The generated readable
`NOTICES.txt` retains every Rust copyright/license word, decodes HTML entities
and preserves referenced URLs; the original HTML remains tracked for audit.
`.gitattributes` disables newline rewriting for audited vendored bytes.

The single EXE embeds `NOTICES.txt`; `--export-notices NEW_FILE` exports it before
any UI, configuration, registry or renderer access and refuses existing files.
ZIP/installer additionally contain the readable file and dependency/provenance
indexes. Per-crate paths in the index identify collection inputs, **not** extra
runtime files. Their complete texts are concatenated into `NOTICES.txt`, rather
than shipping a third duplicate. No required license text is omitted from the
bundle byte count. Regeneration/checking is reproducible with
`update-embedded-notices.ps1`; build/license costs are included in the final size.

## Actual runtime and prerequisites

The supplied runtime consists of `GpuRoute.exe`, `GpuRoute-live.cmd`, `LICENSE`,
`NOTICES.txt`, `README.txt` and three JSON license indexes. No loose runtime DLL,
Python, Qt, WebView2, commercial Windows font, PDB or build cache is shipped.

An intermediate candidate directly imported `VCRUNTIME140.dll`. Finding it in
`System32` did **not** make it an OS-guaranteed dependency. `.cargo/config.toml`
therefore requests the supported MSVC static CRT; `build.rs` rejects an override
that disables it, and packaging rejects direct VCRUNTIME/MSVCP DLL imports.
Final PE imports and live loaded modules still need separate recording: drivers
can independently load runtimes. No Visual C++ installer is installed or bundled.
Statically linked CRT code is inside the measured EXE, not excluded from size.

Windows D3D12/WARP, DXGI, system DLLs, display drivers and installed fonts are
platform resources. Chinese text uses the installed Windows CJK font read-only;
selected UI/mono faces and fallback diagnostics are recorded per smoke run.
Neither “the module path is under Windows” nor “no direct CRT DLL import” proves
all transitive prerequisites on a clean machine. **Clean Windows 10/11 runtime
verification remains unpassed.** Source/build toolchain license terms must be
honored; MIT licensing of GpuRoute does not relicense Microsoft components.

## Authoritative references

- [Rust static CRT](https://doc.rust-lang.org/reference/linkage.html#static-and-dynamic-c-runtimes)
- [Cargo target flags and overrides](https://doc.rust-lang.org/cargo/reference/config.html#targettriplerustflags)
- [Microsoft CRT linkage and boundaries](https://learn.microsoft.com/en-us/cpp/c-runtime-library/crt-library-features)
- [Microsoft redistribution/licensing](https://learn.microsoft.com/en-us/cpp/windows/redistributing-visual-cpp-files)
- [Inno source/license](https://github.com/jrsoftware/issrc/tree/is-6_7_4)
