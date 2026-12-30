#define Version "1.0"
[Setup]
AppId={{190C777F-C605-4CFC-BB37-01FA64F04749}
AppName=PauseList
AppVersion={#Version}
AppPublisher=erebusperhaps
AppPublisherURL=https://github.com/erebusperhaps/PauseList
AppUpdatesURL=https://github.com/erebusperhaps/PauseList/releases/latest
DefaultDirName={localappdata}\Programs\PauseList
DefaultGroupName=PauseList
DisableProgramGroupPage=yes
AllowNoIcons=yes
DisableDirPage=yes
DisableWelcomePage=no
DisableReadyPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
WizardStyle=modern
SetupIconFile=assets\PauseList.ico
UninstallDisplayIcon={app}\PauseList.exe
OutputBaseFilename=PauseList-Setup
OutputDir=target\installer
Compression=lzma2
SolidCompression=yes
VersionInfoVersion={#Version}.0.0
VersionInfoProductVersion={#Version}.0.0
CloseApplications=no
RestartApplications=no
UsePreviousTasks=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: desktopicon; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "target\release\pauselist.exe"; DestDir: "{app}"; DestName: "PauseList.exe"; Flags: ignoreversion
Source: "LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "assets\OFL.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\PauseList"; Filename: "{app}\PauseList.exe"; WorkingDir: "{app}"; Check: not WizardNoIcons
Name: "{userdesktop}\PauseList"; Filename: "{app}\PauseList.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\PauseList.exe"; Description: "Launch PauseList"; Flags: nowait postinstall skipifsilent

[Code]
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if FileExists(ExpandConstant('{app}\PauseList.exe')) and CheckForMutexes('Local\PauseList.Singleton') and not WizardSilent then
    Result := 'Exit PauseList from Settings > About, then select Install again. Your rules will be kept.';
end;

