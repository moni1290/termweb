[Setup]
AppName=termweb
AppVersion=0.1.0
DefaultDirName={localappdata}\Programs\termweb
DefaultGroupName=termweb
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=installer
OutputBaseFilename=termweb-setup
SetupIconFile=termweb.ico
UninstallDisplayIcon={app}\termweb.ico

[Files]
Source: "dist\*"; DestDir: "{app}"; Flags: ignoreversion
Source: "termweb.ico"; DestDir: "{app}"

[Icons]
Name: "{group}\termweb"; Filename: "{app}\termweb.exe"; IconFilename: "{app}\termweb.ico"
Name: "{userdesktop}\termweb"; Filename: "{app}\termweb.exe"; IconFilename: "{app}\termweb.ico"

[Run]
Filename: "{app}\termweb.exe"; Description: "Open termweb"; Flags: nowait postinstall skipifsilent
