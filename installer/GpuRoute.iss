#ifndef AppVersion
  #define AppVersion "1.0.0"
#endif
#ifndef OutputBaseFilename
  #define OutputBaseFilename "GpuRoute-Setup"
#endif

[Setup]
AppId={{8D6E4A21-3C9B-4E12-9A77-21D9C04E6B11}}
AppName=GpuRoute
AppVersion={#AppVersion}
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
Name: "chinesesimplified"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\dist\GpuRoute\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\GpuRoute"; Filename: "{app}\GpuRoute.exe"
Name: "{autodesktop}\GpuRoute"; Filename: "{app}\GpuRoute.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\GpuRoute.exe"; Description: "{cm:LaunchProgram,GpuRoute}"; Flags: nowait postinstall skipifsilent
