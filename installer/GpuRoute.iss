#ifndef AppVersion
  #define AppVersion "1.1.4"
#endif
#ifndef RuntimeSource
  #define RuntimeSource "..\dist\GpuRoute"
#endif
#ifndef OutputBaseFilename
  #define OutputBaseFilename "GpuRoute-Setup"
#endif

[Setup]
AppId={{8D6E4A21-3C9B-4E12-9A77-21D9C04E6B11}}
AppName=GpuRoute
AppVerName=GpuRoute {#AppVersion}
UninstallDisplayName=GpuRoute {#AppVersion}
AppVersion={#AppVersion}
VersionInfoVersion={#AppVersion}.0
AppPublisher=GpuRoute
DefaultDirName={autopf}\GpuRoute
DefaultGroupName=GpuRoute
OutputDir=..\dist
OutputBaseFilename={#OutputBaseFilename}
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\GpuRoute.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "chinesesimplified"; MessagesFile: "Languages\ChineseSimplified.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#RuntimeSource}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

; No blanket deletion: old Python executable is replaced above.
; v1.0.3 installed an onedir PyInstaller payload. Its old _internal/sidecars
; and unknown user-created files remain until exact ownership is reviewed.
; Never delete these residual files without exact ownership verification.

[Icons]
Name: "{group}\GpuRoute"; Filename: "{app}\GpuRoute.exe"; Parameters: "--live"
Name: "{autodesktop}\GpuRoute"; Filename: "{app}\GpuRoute.exe"; Parameters: "--live"; Tasks: desktopicon

[Run]
Filename: "{app}\GpuRoute.exe"; Parameters: "--live"; Description: "{cm:LaunchProgram,GpuRoute}"; Flags: nowait postinstall skipifsilent unchecked
