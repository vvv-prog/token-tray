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

function TargetsApp(Path: String): Boolean;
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

var
  PreviousMenu, PreviousDesktop: String;
  Upgrading: Boolean;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Dir, Previous: String;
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

  Upgrading := not FreshInstall;
  if Upgrading then begin
    RegQueryStringValue(HKCU, UninstallKey, 'MenuLink', PreviousMenu);
    RegQueryStringValue(HKCU, UninstallKey, 'DesktopLink', PreviousDesktop);
  end;
  Result := '';
end;

{ A receipt is the SHA-256 of the link we created followed by its basename.
  Never use a directory supplied by the registry. }
function RecordedPath(Dir, Receipt: String): String;
var
  Name: String;
begin
  Result := '';
  Name := Copy(Receipt, 65, Length(Receipt));
  if (Pos('TokenTray', Name) = 1) and (ExtractFileName(Name) = Name)
    and (Pos(':', Name) = 0) and (ExtractFileExt(Name) = '.lnk') then
    Result := AddBackslash(Dir) + Name;
end;

function Unchanged(Path, Receipt: String): Boolean;
begin
  Result := False;
  try
    if (Path <> '') and FileExists(Path) and not ReparsePoint(Path) then
      Result := (GetSHA256OfFile(Path) = Copy(Receipt, 1, 64)) and TargetsApp(Path);
  except
    Log('Cannot verify shortcut ' + Path);
  end;
end;

procedure EnsureLink(Dir, Key, Receipt: String);
var
  Path, Temp, Digest, Name: String;
  I: Integer;
begin
  try
    Path := RecordedPath(Dir, Receipt);
    if Unchanged(Path, Receipt) then begin
      RegWriteStringValue(HKCU, UninstallKey, Key, Receipt);
      exit;
    end;
    { v0.2.1 had no receipts. Reuse a working menu link without claiming
      it for deletion. The same applies to a customized working link. }
    if Upgrading then begin
      if Receipt = '' then Path := AddBackslash(Dir) + 'TokenTray.lnk';
      if (Path <> '') and FileExists(Path) and not ReparsePoint(Path)
        and TargetsApp(Path) then begin
        { Keep the original digest, never adopt a user's edits. }
        if Receipt <> '' then RegWriteStringValue(HKCU, UninstallKey, Key, Receipt);
        exit;
      end;
    end;

    RegDeleteValue(HKCU, UninstallKey, Key);
    if not ForceDirectories(Dir) then exit;
    Temp := ExpandConstant('{tmp}\') + Key + '.lnk';
    CreateShellLink(Temp, 'TokenTray', ExpandConstant('{app}\token-tray.exe'),
      '', ExpandConstant('{app}'), '', 0, SW_SHOWNORMAL);
    Digest := GetSHA256OfFile(Temp);
    for I := 0 to 999 do begin
      if I = 0 then Name := 'TokenTray.lnk'
      else if I = 1 then Name := 'TokenTray (Installed).lnk'
      else Name := 'TokenTray (Installed ' + IntToStr(I) + ').lnk';
      Path := AddBackslash(Dir) + Name;
      { FailIfExists also protects a shortcut created after the name check. }
      if CopyFile(Temp, Path, True) then begin
        if not RegWriteStringValue(HKCU, UninstallKey, Key, Digest + Name) then
          Log('Cannot record shortcut ' + Path);
        exit;
      end;
      if not FileExists(Path) and not DirExists(Path) and not ReparsePoint(Path) then break;
    end;
    Log('No writable shortcut name in ' + Dir);
  except
    Log('Could not create shortcut in ' + Dir + ': ' + GetExceptionMessage);
  end;
end;

procedure CurStepChanged(Step: TSetupStep);
begin
  if Step <> ssPostInstall then exit;
  EnsureLink(ExpandConstant('{#Menu}'), 'MenuLink', PreviousMenu);
  { Respect a desktop shortcut removed by the user between upgrades. }
  if WizardIsTaskSelected('desktop') or
    ((PreviousDesktop <> '') and FileExists(RecordedPath(ExpandConstant('{#Desktop}'), PreviousDesktop))) then
    EnsureLink(ExpandConstant('{#Desktop}'), 'DesktopLink', PreviousDesktop);
end;

procedure RemoveOwnedLink(Dir, Key: String);
var
  Receipt, Path: String;
begin
  if RegQueryStringValue(HKCU, UninstallKey, Key, Receipt) then begin
    Path := RecordedPath(Dir, Receipt);
    if Unchanged(Path, Receipt) then DeleteFile(Path);
  end;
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
  RemoveOwnedLink(ExpandConstant('{#Menu}'), 'MenuLink');
  RemoveOwnedLink(ExpandConstant('{#Desktop}'), 'DesktopLink');
end;
