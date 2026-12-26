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
WizardStyle=modern dark
DisableWelcomePage=no
DisableDirPage=no

[Messages]
WelcomeLabel1=.:[ termweb ]:.
WelcomeLabel2=$ ./install termweb%n.-.-.-.-.-.-.-.-.-.-.-.-%n%n :: a browser made of dots and dashes%n%n[ press Next to continue ]
FinishedHeadingLabel=.:[ done ]:.
FinishedLabelNoIcons=$ termweb installed%n :: ready
FinishedLabel=$ termweb installed%n :: ready

[Files]
Source: "dist\*"; DestDir: "{app}"; Flags: ignoreversion
Source: "termweb.ico"; DestDir: "{app}"

[Icons]
Name: "{group}\termweb"; Filename: "{app}\termweb.exe"; IconFilename: "{app}\termweb.ico"
Name: "{userdesktop}\termweb"; Filename: "{app}\termweb.exe"; IconFilename: "{app}\termweb.ico"

[Run]
Filename: "{app}\termweb.exe"; Description: "$ run termweb"; Flags: nowait postinstall skipifsilent

[Code]
procedure Paint(L: TNewStaticText);
begin
  L.Font.Name := 'Consolas';
  L.Font.Color := $A8E89F;
end;

procedure InitializeWizard;
begin
  Paint(WizardForm.WelcomeLabel1);
  Paint(WizardForm.WelcomeLabel2);
  Paint(WizardForm.PageNameLabel);
  Paint(WizardForm.PageDescriptionLabel);
  Paint(WizardForm.SelectDirLabel);
  Paint(WizardForm.FinishedHeadingLabel);
  Paint(WizardForm.FinishedLabel);
end;
