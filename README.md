<p align="center">
  <img src="assets/icon.png" width="84" alt="GpuRoute Logo" />
</p>

<h1 align="center">GpuRoute</h1>

<p align="center">
  轻量级 Windows 显卡路由管理工具，打开即列出已安装软件并直写系统显示卡设置。<br />
  A lightweight Windows GPU routing manager that lists installed apps and writes directly to system graphics preferences.
</p>

## 功能特点 / Features

- **白名单扫描 / Allowlisted scanning**：基于开始菜单快捷方式、严格规则的卸载注册表、`App Paths`、Steam 清单与已有显卡设置构建软件列表，默认不盲扫系统目录。 Builds the app list from Start Menu shortcuts, carefully filtered uninstall registry entries, `App Paths`, Steam manifests, and existing GPU preferences—without blindly scanning system directories.
- **双向同步与清理 / Sync and cleanup**：完整镜像 `HKCU\Software\Microsoft\DirectX\UserGpuPreferences`，识别失效项与商店应用，支持单项删除与一键清理失效项。 Mirrors `HKCU\Software\Microsoft\DirectX\UserGpuPreferences`, detects stale entries and Store apps, and supports individual removal or one-click stale-entry cleanup.
- **原生显卡识别 / Native GPU detection**：通过 `dxgi.dll` 读取显卡 `VendorId / DeviceId / SubSysId`，按 `4-4-8` 标准格式生成 `SpecificAdapter` 标识；单卡环境自动隐藏具体显卡选项，仅保留 `系统默认 / 节能 / 高性能`。 Reads `VendorId / DeviceId / SubSysId` via `dxgi.dll` and generates `SpecificAdapter` identifiers in the standard `4-4-8` format. On single-GPU systems, specific adapter choices are hidden; only `System default / Power saving / High performance` remain.
- **界面与设置 / UI and settings**：Fluent 深浅双色主题，支持语言、缩放、字号、字体、动画与硬件加速配置，即时保存至 `%APPDATA%\GpuRoute\settings.json`。 Fluent light and dark themes, with language, scaling, font size, font, animation, and hardware acceleration settings saved to `%APPDATA%\GpuRoute\settings.json`.

## 发布版本说明 / Release downloads

前往 GitHub **Releases** 下载以下 Windows 版本： / Download a Windows build from GitHub **Releases**:

| 文件 / File | 说明 / Description |
| :--- | :--- |
| `GpuRoute-vX.X.X-win64-portable.zip` | 绿色便携目录版，解压即用。 / Portable folder build; extract and run. |
| `GpuRoute-vX.X.X-win64.exe` | 绿色单文件版，双击即用。 / Portable single-file executable. |
| `GpuRoute-vX.X.X-Setup.exe` | 标准安装版，含快捷方式与系统卸载项。 / Installer with shortcuts and an uninstall entry. |

## 自动构建与发布 Release / Automated build and release

仓库已内置 `.github/workflows/release.yml`。 / The repository includes `.github/workflows/release.yml`.

1. 在 GitHub 仓库 **Settings → Actions → General → Workflow permissions** 中选择 **Read and write permissions**。 / In repository **Settings → Actions → General → Workflow permissions**, select **Read and write permissions**.
2. 推送版本标签（例如 `git tag v1.0.0 && git push origin v1.0.0`），或在 **Actions → Build & Release → Run workflow** 手动触发。 / Push a version tag (for example, `git tag v1.0.0 && git push origin v1.0.0`), or run it manually from **Actions → Build & Release → Run workflow**.
3. 工作流会构建单文件 EXE、便携 ZIP 和 Setup.exe，并发布到对应 Release。 / The workflow builds the single-file EXE, portable ZIP, and Setup.exe, then attaches them to the matching Release.

## 本地运行与打包 / Run and build locally

- 直接运行：双击 `run.bat`。 / Run directly: double-click `run.bat`.
- 本地打包单文件 EXE：双击 `build_exe.bat`。 / Build a single-file EXE locally: double-click `build_exe.bat`.
- 演示模式：`python main.py --demo`。 / Demo mode: `python main.py --demo`.

## 许可证 / License

[MIT License](LICENSE)。
