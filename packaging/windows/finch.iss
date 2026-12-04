; Windows installer for Finch (Inno Setup 6). Built by .github/workflows/release.yml:
;   iscc /DVersion=<x.y.z> /DSource=<folder with finch-player.exe> packaging\windows\finch.iss
; Installs for the current user (no admin prompt), with a Start menu entry.

#ifndef Version
  #define Version "0.0.0"
#endif
#ifndef Source
  #define Source "..\..\target\release"
#endif

[Setup]
AppId={{5B0E1F0A-6C77-4F4B-9C0E-FA1C2E0B7F21}
AppName=Finch
AppVersion={#Version}
AppVerName=Finch {#Version}
AppPublisher=webhookstudios
AppPublisherURL=https://webhookstudioapps.netlify.app
AppSupportURL=https://github.com/webhookstudios/finch/issues
DefaultDirName={autopf}\Finch
DefaultGroupName=Finch
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
LicenseFile=..\..\LICENSE
OutputDir=..\..\dist
OutputBaseFilename=Finch-{#Version}-windows-x64-setup
SetupIconFile=..\icons\finch.ico
UninstallDisplayIcon={app}\Finch.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Files]
Source: "{#Source}\finch-player.exe"; DestDir: "{app}"; DestName: "Finch.exe"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"

[Icons]
Name: "{autoprograms}\Finch"; Filename: "{app}\Finch.exe"
Name: "{autodesktop}\Finch"; Filename: "{app}\Finch.exe"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "Put Finch on the desktop"; Flags: unchecked

[Run]
Filename: "{app}\Finch.exe"; Description: "Open Finch"; Flags: nowait postinstall skipifsilent
