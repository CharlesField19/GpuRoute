GpuRoute 1.1.1 LOCAL PREVIEW BUILD - NOT PUBLISHED

GpuRoute.exe alone opens a safe mock preview, not your real application list.
For real discovery without modification: GpuRoute.exe --read-only
For the real product: GpuRoute-live.cmd (or GpuRoute.exe --live).
Live mode may save production configuration/preferences after user actions.
Production installer shortcuts explicitly use --live; postinstall launch is unchecked.
Do not use the production installer on a development host to simulate isolation.

Bundled: executable, MIT LICENSE, launcher, this README, third-party notices.
The single EXE embeds all notices. Export without starting the application:
  GpuRoute.exe --export-notices NEW_FILE.txt
The destination must not already exist. No configuration/registry is accessed.
No Windows fonts are redistributed. Installed Windows fonts are loaded read-only.
No Python, Qt, WebView2 or downloaded runtime is bundled. OS/driver DLLs are
loaded from Windows. The candidate links its MSVC CRT statically; no loose
VC runtime DLL is shipped or directly imported. Clean Windows 10/11 prerequisite validation is still open;
this is not a promise that no non-OS prerequisite will be required.
UI restoration checks: docs/ui-restoration-validation.md in the source.
Installer fresh/upgrade/uninstall lifecycle is NOT validated. Back up existing
configuration before trying this local setup; it retains the existing install identity.
