; Build with package.ps1. Test builds use a unique identity and redirected paths.
#ifdef TestId
  #define Identity TestId
  #define Folder TestRoot + "\app"
  #define Menu TestRoot + "\Menu"
  #define Desktop TestRoot + "\Desktop"
  #define RunKey "Software\" + TestId + "\Run"
  #define Instance "Local\" + TestId
#else
  #define Identity "TokenTray.Windows.x64"
  #define Folder "{localappdata}\Programs\TokenTray-Installed"
  #define Menu "{userprograms}"
  #define Desktop "{userdesktop}"
  #define RunKey "Software\Microsoft\Windows\CurrentVersion\Run"
  #define Instance "Local\TokenTraySingleInstanceV1"
#endif

[Setup]
AppId={#Identity}
AppName=TokenTray
AppVersion={#AppVersion}
VersionInfoVersion={#AppVersion}.0
DefaultDirName={#Folder}
UsePreviousAppDir=no
DisableDirPage=yes
DisableProgramGroupPage=yes
UsePreviousTasks=no
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UseSetupLdr=x64
AppMutex={#Instance}
SetupMutex={#Identity}.Setup
CloseApplications=no
RestartApplications=no
UninstallDisplayIcon={app}\token-tray.exe
WizardStyle=modern
OutputDir=..\target\release
OutputBaseFilename=token-tray-setup-x64

[Tasks]
Name: desktop; Description: "Create a desktop shortcut"; Flags: unchecked; Check: FreshInstall
Name: startup; Description: "Launch TokenTray when I sign in"; Flags: unchecked; Check: CanEnableStartup

[Files]
Source: "..\target\release\token-tray.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{#Menu}\TokenTray"; Filename: "{app}\token-tray.exe"; Flags: uninsneveruninstall
Name: "{#Desktop}\TokenTray"; Filename: "{app}\token-tray.exe"; Tasks: desktop; Flags: uninsneveruninstall

[Run]
Filename: "{app}\token-tray.exe"; Description: "Launch TokenTray"; Flags: nowait postinstall skipifsilent

[Registry]
Root: HKCU; Subkey: "{#RunKey}"; ValueType: string; ValueName: "TokenTray"; ValueData: """{app}\token-tray.exe"""; Tasks: startup; Flags: createvalueifdoesntexist; Check: CanEnableStartup

[Code]
const
  UninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{#Identity}_is1';
  RunKey = '{#RunKey}';

function GetFileAttributes(Path: String): LongWord;
  external 'GetFileAttributesW@kernel32.dll stdcall';

function ReparsePoint(Path: String): Boolean;
var
  Attributes: LongWord;
begin
  Attributes := GetFileAttributes(Path);
  Result := (Attributes <> $FFFFFFFF) and ((Attributes and $400) <> 0);
end;

function FreshInstall: Boolean;
begin
  Result := not RegKeyExists(HKCU, UninstallKey);
end;

function CanEnableStartup: Boolean;
begin
  Result := FreshInstall and not RegValueExists(HKCU, RunKey, 'TokenTray');
end;

function OwnLink(Path: String): Boolean;
var
  Shell, Link: Variant;
begin
  Result := False;
  try
    Shell := CreateOleObject('WScript.Shell');
    Link := Shell.CreateShortcut(Path);
    Result := (CompareText(Link.TargetPath, ExpandConstant('{app}\token-tray.exe')) = 0)
      and (Link.Arguments = '');
  except
    Log('Cannot verify shortcut ' + Path);
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Dir, Previous, Menu, Desktop: String;
begin
  Result := 'Quit TokenTray and retry.';
  if CheckForMutexes('{#Instance}') then exit;

  Dir := ExpandConstant('{app}');
  Result := 'The installation folder is reserved for TokenTray Setup. Move any portable copy elsewhere first: ' + Dir;
  if CompareText(Dir, ExpandConstant('{#Folder}')) <> 0 then exit;
  if ReparsePoint(Dir) or ReparsePoint(Dir + '\token-tray.exe') then exit;
  if FreshInstall then begin
    { In-app updates can leave rollback copies behind after uninstall. }
    if FileExists(Dir) or FileExists(Dir + '\token-tray.exe')
      or FileExists(Dir + '\unins000.dat') or FileExists(Dir + '\unins000.exe') then exit;
  end else begin
    if not RegQueryStringValue(HKCU, UninstallKey, 'InstallLocation', Previous)
      or (CompareText(RemoveBackslashUnlessRoot(Previous), Dir) <> 0)
      or not FileExists(Dir + '\unins000.dat') then exit;
  end;

  Menu := ExpandConstant('{#Menu}\TokenTray.lnk');
  Desktop := ExpandConstant('{#Desktop}\TokenTray.lnk');
  Result := 'A different shortcut already exists: ' + Menu;
  if FileExists(Menu) and (FreshInstall or not OwnLink(Menu)) then exit;
  Result := 'A different shortcut already exists: ' + Desktop;
  if WizardIsTaskSelected('desktop') and FileExists(Desktop) then exit;
  Result := '';
end;

procedure RemoveOwnedLink(Path: String);
begin
  if FileExists(Path) and OwnLink(Path) then DeleteFile(Path);
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Command, Exe: String;
begin
  if Step <> usUninstall then exit;
  Exe := ExpandConstant('{app}\token-tray.exe');
  if RegQueryStringValue(HKCU, RunKey, 'TokenTray', Command)
    and ((Command = '"' + Exe + '"') or (Command = Exe)) then
    RegDeleteValue(HKCU, RunKey, 'TokenTray');
  RemoveOwnedLink(ExpandConstant('{#Menu}\TokenTray.lnk'));
  RemoveOwnedLink(ExpandConstant('{#Desktop}\TokenTray.lnk'));
end;
