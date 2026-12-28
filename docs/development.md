# 开发与打包 / Development and packaging

## 中文

当前实现为 Windows x64 Rust 应用。需要 MSVC C++ 构建工具、Windows SDK 及 `rust-toolchain.toml` 指定的 Rust 工具链。不要使用旧 Python 版本的启动和打包方式。

- 构建：`cargo build --locked --release --bin GpuRoute`。
- 格式：`cargo fmt --check`。
- 针对性测试：执行 `.github/workflows/tests.yml` 中列出的过滤测试命令。测试位于 `src/`；忽略的手动原生诊断不自动执行。
- 模拟预览：`target/release/GpuRoute.exe --preview`。
- 真实应用管理：`target/release/GpuRoute.exe --live`；只在需要修改真实偏好时使用，不用于自动验收。
- 隔离配置：`GPUROUTE_CONFIG_DIR` 指定独立配置目录；它不隔离 live 模式的 Windows 显卡偏好。

### 打包

1. 仅在依赖或第三方声明变化时，执行 `scripts/update-embedded-notices.ps1 -WorkDirectory artifacts/notices-new`，随后重新构建。输出目录必须不存在。
2. 执行 `scripts/package-candidate.ps1 -Output artifacts/package-new -Version 1.1.3`。该脚本校验 PE、版本、许可证、ZIP 内容及体积，并用模拟数据启动实际 staged 和 ZIP 解压产物，不写真实偏好。
3. 需要安装器时，用 `scripts/get-candidate-tools.ps1 -Output artifacts/tools-new` 获取校验过的工具，再执行 `scripts/compile-candidate-installer.ps1`，传入 `-Compiler`、`-ExpectedCompilerHash` 和 `-PackageDirectory`。编译器 SHA256 必须匹配 `scripts/candidate-identity.ps1` 中的固定值。
4. 编译安装器不等于验证安装流程。不要在开发机上为验收执行安装器；安装、升级、卸载需要另行授权的可还原隔离环境。

`scripts/test-candidate-contracts.ps1 -Output artifacts/contracts-new` 使用合成文件检查打包保护，不执行安装器。`.github/workflows/release.yml` 仅提供手动包验证，没有自动发布权限。发布时应先核对附件哈希，再显式发布；不要覆盖现有版本附件或移动旧标签。

旧版本源码保留在版本标签和 Git 历史中。当前源码树不包含旧架构、试用记录、性能实验和迁移过程报告。

## English

The current application is written in Rust for Windows x64. Install MSVC C++ build tools, the Windows SDK, and the toolchain pinned in `rust-toolchain.toml`. Do not use the former Python launch or build procedure.

- Build: `cargo build --locked --release --bin GpuRoute`.
- Format check: `cargo fmt --check`.
- Targeted tests: use the filtered test commands in `.github/workflows/tests.yml`. Tests reside in `src/`; ignored manual native diagnostics are not run automatically.
- Mock preview: `target/release/GpuRoute.exe --preview`.
- Live management: `target/release/GpuRoute.exe --live`. Use only when real preference changes are intended, never for automated acceptance.
- `GPUROUTE_CONFIG_DIR` isolates configuration files, not Windows GPU preferences in live mode.

### Packaging

1. If dependencies or license notices change, run `scripts/update-embedded-notices.ps1 -WorkDirectory artifacts/notices-new`, then rebuild. Output directories must not already exist.
2. Run `scripts/package-candidate.ps1 -Output artifacts/package-new -Version 1.1.3`. It checks PE resources, version, notices, ZIP contents, size limits, and mock startup of the staged and extracted executables.
3. Obtain verified tools with `scripts/get-candidate-tools.ps1 -Output artifacts/tools-new`. Compile an installer with `scripts/compile-candidate-installer.ps1`, supplying `-Compiler`, `-ExpectedCompilerHash`, and `-PackageDirectory`. The compiler hash must match the pin in `scripts/candidate-identity.ps1`.
4. Installer compilation is not installation lifecycle validation. Do not execute installers on a development machine for acceptance; use a separately authorized, restorable isolated environment.

`scripts/test-candidate-contracts.ps1 -Output artifacts/contracts-new` checks package protections using synthetic files and does not execute installers. The manual package workflow has no publication permission. Verify attachment hashes before explicitly publishing; do not overwrite existing release assets or move older tags.

Older source versions remain available in tags and Git history. Obsolete implementations, trial records, performance experiments, and migration reports are not part of the current source tree.
