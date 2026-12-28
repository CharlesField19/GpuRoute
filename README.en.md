<p align="center">
  <img src="assets/icon.png" width="84" alt="GpuRoute Logo" />
</p>

<h1 align="center">GpuRoute</h1>

<p align="center">
  An app-level GPU routing manager for multi-GPU Windows PCs.
</p>

**Language:** [简体中文](README.md) · English

GpuRoute is primarily designed for Windows PCs with two or more GPUs. It helps you choose which GPU each app should use—for example, assigning games and rendering software to a discrete GPU while keeping everyday apps on integrated graphics—so you can manage performance and power use more easily.

## The problem it solves

Windows lets you set a graphics preference for each app, but doing so often means going through several manual steps:

1. Open Windows Graphics settings;
2. Find or add the app;
3. Browse for and locate the correct `.exe` file;
4. Choose power saving, high performance, or a specific GPU.

This process has a few common pitfalls:

- It can be hard to find the `.exe` file an app actually uses;
- An app's folder may contain several executable files;
- Choosing a launcher, updater, or helper executable by mistake may leave the preference ineffective;
- Finding and configuring apps one by one becomes tedious when you have many of them;
- Windows Settings works for occasional changes, but is less convenient for managing preferences across many apps.

GpuRoute is designed to make those steps easier. It collects apps from common Windows sources, shows the executable path associated with each app, and writes GPU preferences directly to Windows graphics settings.

## Features

### App discovery

GpuRoute looks for apps in several common locations:

- Windows Start Menu shortcuts;
- The Windows list of installed programs;
- `App Paths` registry entries;
- Steam libraries;
- Apps that already have GPU preferences configured;
- Folders you add manually.

The scanner tries to filter out uninstallers, installers, runtimes, updaters, and other helper files to reduce the chance of adding the wrong `.exe` to the list.

If an app is not found automatically, you can add its folder and scan it manually.

### Set a GPU preference for each app

Choose a GPU policy for each app:

- **System default**: Let Windows use its default behavior;
- **High performance**: Prefer the high-performance GPU;
- **Power saving**: Prefer integrated or lower-power graphics;
- **Specific GPU**: Select a particular GPU directly.

Preferences are saved to the current Windows user's graphics settings. No changes to the app itself or app-specific plugins are required.

### Identify installed GPUs

GpuRoute reads GPU information from the system and distinguishes integrated from discrete graphics.

On supported systems, it uses Windows' native GPU information interfaces to identify GPU models, vendors, and hardware IDs instead of relying on names alone.

### Review and manage existing preferences

GpuRoute can read existing app GPU preferences as well as add new ones.

You can:

- See which apps have a GPU preference configured;
- Review the selected GPU policy for an app;
- Inspect the app's `.exe` path;
- Open the executable's location;
- Restore an individual app to the Windows default;
- Clean up preferences that point to files that are no longer available.

### Interface and settings

GpuRoute includes these interface options:

- Simplified Chinese and English;
- Light, dark, or system theme;
- Interface scaling;
- Menu, combo box, and tooltip animations (applied immediately);
- Hardware acceleration;
- GPU used for rendering the interface.

## How to use

1. Download a Windows build from GitHub Releases;
2. Launch an installed shortcut or `GpuRoute-live.cmd` from the portable folder and wait for the app scan to finish;
3. Search for or locate the app you want to configure;
4. Under its graphics preference, choose System default, Power saving, High performance, or a specific GPU;
5. The preference is saved automatically to Windows graphics settings;
6. Restart the target app for the new preference to take effect.

If an app is missing, use **Add Folder** to select its installation directory and scan it again.

We recommend configuring the app's main executable rather than an uninstaller, updater, or launcher. For games and professional apps with multiple launch executables, check the path and open its location to confirm that you selected the correct file.

## Releases

Download a Windows build from GitHub **Releases**:

| File | Description |
| :--- | :--- |
| `GpuRoute-v1.1.3-win64.exe` | Standalone executable; opens a mock preview by default. Use `--live` to manage real applications |
| `GpuRoute-v1.1.3-win64-portable.zip` | Portable folder; extract and run `GpuRoute-live.cmd` |
| `GpuRoute-v1.1.3-Setup.exe` | Windows installer with Start Menu and desktop shortcut options |

[Download GpuRoute v1.1.3](https://github.com/CharlesField19/GpuRoute/releases/tag/v1.1.3)

Scan errors are reported as warnings. Inaccessible files and offline volumes are not treated as invalid cleanup candidates. Closing waits for cooperative scan cancellation; an active system query may take a few seconds to finish.

## Development and validation

The current implementation uses Rust. Development requires Windows x64, the Rust toolchain pinned in `rust-toolchain.toml`, and MSVC C++ build tools. Python and Qt are not required.

Build with `cargo build --locked --release --bin GpuRoute` and check formatting with `cargo fmt --check`. CI runs only the targeted regressions listed in `.github/workflows/tests.yml`. Rust tests live alongside the code in `src/`.

Dependencies are locked in `Cargo.lock`. The standalone executable opens a mock preview by default; use installed shortcuts, `GpuRoute-live.cmd`, or explicit `--live` for real application management. `GPUROUTE_CONFIG_DIR` isolates configuration files only; it does not isolate real GPU preference writes in live mode.

See [Development and packaging](docs/development.md). Previous implementations remain available through older version tags; obsolete implementations and migration reports are not retained in the current branch.

## Requirements

- Windows 10 or Windows 11;
- 64-bit Windows;
- Primarily intended for PCs with two or more GPUs;
- Suitable for laptops with integrated and discrete graphics;
- Also suitable for desktop PCs with multiple discrete GPUs.

GpuRoute can run on a single-GPU PC, but switching between GPUs will have limited practical use.

## Notes

- Windows applies a new graphics preference to apps launched afterward; already-running apps usually need to be restarted;
- Some apps start their main process through a launcher or child process, so make sure you select the executable that actually runs the app;
- GpuRoute uses Windows per-user graphics preferences and does not modify app files;
- Automatic discovery may not find every app. If one is missing, add its folder manually;
- To restore GPU settings, manually back up or restore `HKCU\Software\Microsoft\DirectX\UserGpuPreferences` in Registry Editor.

## License

[MIT License](LICENSE)
