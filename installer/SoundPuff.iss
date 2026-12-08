; Inno Setup script for SoundPuff.
; Build: cargo build --release, then  iscc installer\SoundPuff.iss
; Output: installer\Output\SoundPuff-setup-<version>.exe

#define AppName "SoundPuff"
#ifndef AppVersion
  #define AppVersion "0.1.19"
#endif
#define AppExe "SoundPuff.exe"

[Setup]
AppId={{B3E7A1C2-5D84-4F6A-9C21-8E4D7F0A3B65}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=CaptainJF
AppPublisherURL=https://github.com/CaptainJF/SoundPuff
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputBaseFilename=SoundPuff-setup-{#AppVersion}
Compression=lzma2/ultra
SolidCompression=yes
WizardStyle=modern
SetupIconFile=..\assets\app.ico
UninstallDisplayIcon={app}\{#AppExe}
CloseApplications=yes

[Languages]
Name: "japanese"; MessagesFile: "compiler:Languages\Japanese.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\target\release\soundcloud-rs.exe"; DestDir: "{app}"; DestName: "{#AppExe}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{group}\{cm:UninstallProgram,{#AppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[UninstallDelete]
Type: filesandordirs; Name: "{localappdata}\soundcloud-rs\updates"

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
; The in-app updater runs this installer silently: start the new version afterwards.
Filename: "{app}\{#AppExe}"; Flags: nowait runasoriginaluser skipifnotsilent
