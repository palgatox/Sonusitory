; Inno Setup script. The release workflow builds it with: ISCC /DAppVersion=x.y.z sonusitory.iss
; Per-user install (no admin prompt). User data lives in %APPDATA%\Sonusitory, so
; upgrades and uninstalls never touch the library, playlists or settings.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
AppId={{6B1E5A52-3C8F-4F0B-9E7A-2D5C8B41F7A3}
AppName=Sonusitory
AppVersion={#AppVersion}
AppPublisher=palgatox
AppPublisherURL=https://github.com/palgatox/Sonusitory
AppSupportURL=https://github.com/palgatox/Sonusitory/issues
DefaultDirName={autopf}\Sonusitory
DefaultGroupName=Sonusitory
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
LicenseFile=..\LICENSE
SetupIconFile=..\crates\sonusitory-app\assets\brand\icon.ico
UninstallDisplayIcon={app}\sonusitory.exe
OutputDir=..\target\installer
OutputBaseFilename=sonusitory-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\target\release\sonusitory.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"

[Icons]
Name: "{autoprograms}\Sonusitory"; Filename: "{app}\sonusitory.exe"
Name: "{autodesktop}\Sonusitory"; Filename: "{app}\sonusitory.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\sonusitory.exe"; Description: "{cm:LaunchProgram,Sonusitory}"; Flags: nowait postinstall skipifsilent
