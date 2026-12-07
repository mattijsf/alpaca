; SPDX-License-Identifier: GPL-3.0-or-later
; Inno Setup 6 installer script for Alpaca (Windows x64 & ARM64).
;
; Build on Windows:
;   iscc /DAppVersion=0.1.0 /DArch=arm64 /DStageDir=..\..\target\dist\alpaca-windows-arm64 apps\desktop\windows\alpaca.iss

#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#ifndef Arch
  #define Arch "arm64"
#endif
#ifndef StageDir
  #define StageDir "..\..\..\target\dist\alpaca-windows-" + Arch
#endif

[Setup]
AppId={{8D7B23F9-6E8B-4A56-9E6A-2A7E1C4C0A11}
AppName=Alpaca
AppVersion={#AppVersion}
AppPublisher=Alpaca
AppPublisherURL=https://alpaca.fm
DefaultDirName={autopf}\Alpaca
DefaultGroupName=Alpaca
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir=..\..\..\target\dist
OutputBaseFilename=AlpacaSetup-{#AppVersion}-{#Arch}
SetupIconFile=alpaca.ico
UninstallDisplayIcon={app}\alpaca.exe
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
ChangesAssociations=yes
#if Arch == "arm64"
ArchitecturesAllowed=arm64
ArchitecturesInstallIn64BitMode=arm64
#else
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
#endif

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "assoc_skins"; Description: "Associate Winamp skins (.wsz, .wal), Milkdrop presets (.milk), and DSP plug-ins (.lua)"; GroupDescription: "File associations:"
Name: "assoc_audio"; Description: "Register Alpaca in Windows Default Apps for audio files and playlists"; GroupDescription: "File associations:"

[Files]
Source: "{#StageDir}\alpaca.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\resources\*"; DestDir: "{app}\resources"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#StageDir}\*.dll"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist

[Icons]
Name: "{autoprograms}\Alpaca"; Filename: "{app}\alpaca.exe"
Name: "{autodesktop}\Alpaca"; Filename: "{app}\alpaca.exe"; Tasks: desktopicon

[Registry]
; App Paths so `alpaca` works from Run / Start
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\alpaca.exe"; ValueType: string; ValueName: ""; ValueData: "{app}\alpaca.exe"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\alpaca.exe"; ValueType: string; ValueName: "Path"; ValueData: "{app}"

; ProgIDs
Root: HKA; Subkey: "Software\Classes\Alpaca.Audio"; ValueType: string; ValueName: ""; ValueData: "Alpaca Audio File"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Alpaca.Audio\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\alpaca.exe,0"
Root: HKA; Subkey: "Software\Classes\Alpaca.Audio\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\alpaca.exe"" ""%1"""

Root: HKA; Subkey: "Software\Classes\Alpaca.Playlist"; ValueType: string; ValueName: ""; ValueData: "Alpaca Playlist"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Alpaca.Playlist\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\alpaca.exe,0"
Root: HKA; Subkey: "Software\Classes\Alpaca.Playlist\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\alpaca.exe"" ""%1"""

Root: HKA; Subkey: "Software\Classes\Alpaca.Skin"; ValueType: string; ValueName: ""; ValueData: "Winamp Skin (Alpaca)"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Alpaca.Skin\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\alpaca.exe,0"
Root: HKA; Subkey: "Software\Classes\Alpaca.Skin\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\alpaca.exe"" ""%1"""

Root: HKA; Subkey: "Software\Classes\Alpaca.Milkdrop"; ValueType: string; ValueName: ""; ValueData: "Milkdrop Visualizer Preset (Alpaca)"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Alpaca.Milkdrop\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\alpaca.exe,0"
Root: HKA; Subkey: "Software\Classes\Alpaca.Milkdrop\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\alpaca.exe"" ""%1"""

Root: HKA; Subkey: "Software\Classes\Alpaca.Plugin"; ValueType: string; ValueName: ""; ValueData: "Alpaca DSP Plug-in"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Alpaca.Plugin\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\alpaca.exe,0"
Root: HKA; Subkey: "Software\Classes\Alpaca.Plugin\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\alpaca.exe"" ""%1"""

; Direct skin / preset / plugin associations
Root: HKA; Subkey: "Software\Classes\.wsz"; ValueType: string; ValueName: ""; ValueData: "Alpaca.Skin"; Flags: uninsdeletevalue; Tasks: assoc_skins
Root: HKA; Subkey: "Software\Classes\.wal"; ValueType: string; ValueName: ""; ValueData: "Alpaca.Skin"; Flags: uninsdeletevalue; Tasks: assoc_skins
Root: HKA; Subkey: "Software\Classes\.milk"; ValueType: string; ValueName: ""; ValueData: "Alpaca.Milkdrop"; Flags: uninsdeletevalue; Tasks: assoc_skins
Root: HKA; Subkey: "Software\Classes\.wsz\OpenWithProgids"; ValueType: string; ValueName: "Alpaca.Skin"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assoc_skins
Root: HKA; Subkey: "Software\Classes\.wal\OpenWithProgids"; ValueType: string; ValueName: "Alpaca.Skin"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assoc_skins
Root: HKA; Subkey: "Software\Classes\.milk\OpenWithProgids"; ValueType: string; ValueName: "Alpaca.Milkdrop"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assoc_skins
Root: HKA; Subkey: "Software\Classes\.lua\OpenWithProgids"; ValueType: string; ValueName: "Alpaca.Plugin"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assoc_skins

; Windows Default Apps / Open With registration for audio and playlists
Root: HKA; Subkey: "Software\Alpaca\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "Alpaca"; Flags: uninsdeletekey; Tasks: assoc_audio
Root: HKA; Subkey: "Software\Alpaca\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Skinnable music player supporting Winamp Classic and Modern skins"; Tasks: assoc_audio
Root: HKA; Subkey: "Software\Alpaca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mp3"; ValueData: "Alpaca.Audio"; Tasks: assoc_audio
Root: HKA; Subkey: "Software\Alpaca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".flac"; ValueData: "Alpaca.Audio"; Tasks: assoc_audio
Root: HKA; Subkey: "Software\Alpaca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ogg"; ValueData: "Alpaca.Audio"; Tasks: assoc_audio
Root: HKA; Subkey: "Software\Alpaca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".wav"; ValueData: "Alpaca.Audio"; Tasks: assoc_audio
Root: HKA; Subkey: "Software\Alpaca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m4a"; ValueData: "Alpaca.Audio"; Tasks: assoc_audio
Root: HKA; Subkey: "Software\Alpaca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".aac"; ValueData: "Alpaca.Audio"; Tasks: assoc_audio
Root: HKA; Subkey: "Software\Alpaca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".opus"; ValueData: "Alpaca.Audio"; Tasks: assoc_audio
Root: HKA; Subkey: "Software\Alpaca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m3u"; ValueData: "Alpaca.Playlist"; Tasks: assoc_audio
Root: HKA; Subkey: "Software\Alpaca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m3u8"; ValueData: "Alpaca.Playlist"; Tasks: assoc_audio
Root: HKA; Subkey: "Software\Alpaca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pls"; ValueData: "Alpaca.Playlist"; Tasks: assoc_audio
Root: HKA; Subkey: "Software\Alpaca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".wsz"; ValueData: "Alpaca.Skin"; Tasks: assoc_audio
Root: HKA; Subkey: "Software\Alpaca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".wal"; ValueData: "Alpaca.Skin"; Tasks: assoc_audio
Root: HKA; Subkey: "Software\Alpaca\Capabilities\FileAssociations"; ValueType: string; ValueName: ".milk"; ValueData: "Alpaca.Milkdrop"; Tasks: assoc_audio
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "Alpaca"; ValueData: "Software\Alpaca\Capabilities"; Flags: uninsdeletevalue; Tasks: assoc_audio

Root: HKA; Subkey: "Software\Classes\.mp3\OpenWithProgids"; ValueType: string; ValueName: "Alpaca.Audio"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assoc_audio
Root: HKA; Subkey: "Software\Classes\.flac\OpenWithProgids"; ValueType: string; ValueName: "Alpaca.Audio"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assoc_audio
Root: HKA; Subkey: "Software\Classes\.ogg\OpenWithProgids"; ValueType: string; ValueName: "Alpaca.Audio"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assoc_audio
Root: HKA; Subkey: "Software\Classes\.wav\OpenWithProgids"; ValueType: string; ValueName: "Alpaca.Audio"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assoc_audio
Root: HKA; Subkey: "Software\Classes\.m4a\OpenWithProgids"; ValueType: string; ValueName: "Alpaca.Audio"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assoc_audio
Root: HKA; Subkey: "Software\Classes\.aac\OpenWithProgids"; ValueType: string; ValueName: "Alpaca.Audio"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assoc_audio
Root: HKA; Subkey: "Software\Classes\.opus\OpenWithProgids"; ValueType: string; ValueName: "Alpaca.Audio"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assoc_audio
Root: HKA; Subkey: "Software\Classes\.m3u\OpenWithProgids"; ValueType: string; ValueName: "Alpaca.Playlist"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assoc_audio
Root: HKA; Subkey: "Software\Classes\.m3u8\OpenWithProgids"; ValueType: string; ValueName: "Alpaca.Playlist"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assoc_audio
Root: HKA; Subkey: "Software\Classes\.pls\OpenWithProgids"; ValueType: string; ValueName: "Alpaca.Playlist"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assoc_audio

[Run]
Filename: "{app}\alpaca.exe"; Description: "{cm:LaunchProgram,Alpaca}"; Flags: nowait postinstall skipifsilent
