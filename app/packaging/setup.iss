; The Windows installer, for this user only and without administrator rights: iscc /DVersion=1.0.0 packaging\setup.iss
[Setup]
AppId={{6D0C52B4-0E5B-4C57-9B0A-7C1F2F5E6A01}
AppName=Keyboard
AppVersion={#Version}
AppPublisher=scenegore
AppPublisherURL=https://github.com/scenegore/keyboard
DefaultDirName={autopf}\scenegore Keyboard
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\Keyboard.exe
OutputDir=..\..\out
OutputBaseFilename=Keyboard-setup
WizardStyle=modern
CloseApplications=yes

[Files]
Source: "..\target\release\keyboard.exe"; DestDir: "{app}"; DestName: "Keyboard.exe"

[Icons]
Name: "{autoprograms}\Keyboard"; Filename: "{app}\Keyboard.exe"

[Run]
Filename: "{app}\Keyboard.exe"; Description: "Start Keyboard"; Flags: nowait postinstall skipifsilent
