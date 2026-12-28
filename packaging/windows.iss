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

UsePreviousLanguage=no
LanguageDetectionMethod=uilanguage
ShowLanguageDialog=yes

[Languages]
Name: en; MessagesFile: "compiler:Default.isl"
Name: zhCN; MessagesFile: "compiler:Languages\ChineseSimplified.isl"
Name: zhTW; MessagesFile: "compiler:Languages\ChineseTraditional.isl"
Name: ja; MessagesFile: "compiler:Languages\Japanese.isl"
Name: ko; MessagesFile: "compiler:Languages\Korean.isl"
Name: de; MessagesFile: "compiler:Languages\German.isl"
Name: fr; MessagesFile: "compiler:Languages\French.isl"
Name: es; MessagesFile: "compiler:Languages\Spanish.isl"
Name: ptBR; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: ru; MessagesFile: "compiler:Languages\Russian.isl"

[CustomMessages]
en.DesktopShortcut=Create a desktop shortcut
zhCN.DesktopShortcut=创建桌面快捷方式
zhTW.DesktopShortcut=建立桌面捷徑
ja.DesktopShortcut=デスクトップにショートカットを作成する
ko.DesktopShortcut=바탕 화면에 바로 가기 만들기
de.DesktopShortcut=Desktopverknüpfung erstellen
fr.DesktopShortcut=Créer un raccourci sur le bureau
es.DesktopShortcut=Crear un acceso directo en el escritorio
ptBR.DesktopShortcut=Criar um atalho na área de trabalho
ru.DesktopShortcut=Создать ярлык на рабочем столе
en.StartLogin=Launch TokenTray when I sign in
zhCN.StartLogin=登录时启动 TokenTray
zhTW.StartLogin=登入時啟動 TokenTray
ja.StartLogin=ログイン時に TokenTray を起動
ko.StartLogin=로그인할 때 TokenTray 시작
de.StartLogin=TokenTray bei der Anmeldung starten
fr.StartLogin=Lancer TokenTray à la connexion
es.StartLogin=Iniciar TokenTray al iniciar sesión
ptBR.StartLogin=Iniciar o TokenTray ao entrar
ru.StartLogin=Запускать TokenTray при входе
en.OpenApp=Launch TokenTray
zhCN.OpenApp=启动 TokenTray
zhTW.OpenApp=啟動 TokenTray
ja.OpenApp=TokenTray を起動
ko.OpenApp=TokenTray 시작
de.OpenApp=TokenTray starten
fr.OpenApp=Lancer TokenTray
es.OpenApp=Abrir TokenTray
ptBR.OpenApp=Abrir TokenTray
ru.OpenApp=Запустить TokenTray
en.ExitFirst=Quit TokenTray and retry.
zhCN.ExitFirst=请退出 TokenTray 后重试。
zhTW.ExitFirst=請結束 TokenTray 後重試。
ja.ExitFirst=TokenTray を終了して再試行してください。
ko.ExitFirst=TokenTray를 종료하고 다시 시도하세요.
de.ExitFirst=TokenTray beenden und erneut versuchen.
fr.ExitFirst=Quittez TokenTray et réessayez.
es.ExitFirst=Cierre TokenTray e inténtelo de nuevo.
ptBR.ExitFirst=Feche o TokenTray e tente novamente.
ru.ExitFirst=Закройте TokenTray и повторите попытку.
en.Reserved=Reserved installation folder. Move any portable copy first:
zhCN.Reserved=此目录仅供安装使用，请先移出便携版：
zhTW.Reserved=這是安裝專用資料夾，請先移出可攜版：
ja.Reserved=インストール専用です。ポータブル版を移動してください：
ko.Reserved=설치 전용 폴더입니다. 휴대용 버전을 옮기세요:
de.Reserved=Installationsordner reserviert. Portable Version verschieben:
fr.Reserved=Dossier réservé. Déplacez la version portable :
es.Reserved=Carpeta reservada. Mueva la versión portátil:
ptBR.Reserved=Pasta reservada. Mova a versão portátil:
ru.Reserved=Папка установки зарезервирована. Переместите переносную версию:

[Tasks]
Name: desktop; Description: "{cm:DesktopShortcut}"; Flags: unchecked; Check: FreshInstall
Name: startup; Description: "{cm:StartLogin}"; Flags: unchecked; Check: CanEnableStartup

[Files]
Source: "..\target\release\token-tray.exe"; DestDir: "{app}"; Flags: ignoreversion

[Run]
Filename: "{app}\token-tray.exe"; Description: "{cm:OpenApp}"; Flags: nowait postinstall skipifsilent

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
  Result := CustomMessage('ExitFirst');
  if CheckForMutexes('{#Instance}') then exit;

  Dir := ExpandConstant('{app}');
  Result := CustomMessage('Reserved') + ' ' + Dir;
  if CompareText(Dir, ExpandConstant('{#Folder}')) <> 0 then exit;
  if ReparsePoint(Dir) or ReparsePoint(Dir + '\token-tray.exe') then exit;
  if (ExpandConstant('{param:TTUPDATE|0}') = '1') and FreshInstall then exit;
  if ReparsePoint(Dir + '\unins000.dat') or ReparsePoint(Dir + '\unins000.exe') then exit;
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
      '', ExpandConstant('{app}'), ExpandConstant('{app}\token-tray.exe'), 0, SW_SHOWNORMAL);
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

procedure SHChangeNotify(Event, Flags: Integer; Path: String; Unused: Integer);
  external 'SHChangeNotify@shell32.dll stdcall';

procedure RefreshLink(Dir, Receipt: String);
var
  Path: String;
begin
  Path := RecordedPath(Dir, Receipt);
  if Unchanged(Path, Receipt) then
    SHChangeNotify($2000, $0005, Path, 0);
end;

procedure CurStepChanged(Step: TSetupStep);
begin
  if Step <> ssPostInstall then exit;
  { Inno stores just the installation language in the uninstaller. Run our
    confirmation in front of its silent engine for Windows Settings. }
  RegWriteStringValue(HKCU, UninstallKey, 'UninstallString',
    '"' + ExpandConstant('{uninstallexe}') + '" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /TTCONFIRM');
  { Refresh Explorer's cached icon without rewriting links tracked for rollback. }
  SHChangeNotify($2000, $0005, ExpandConstant('{app}\token-tray.exe'), 0);
  RefreshLink(ExpandConstant('{#Menu}'), PreviousMenu);
  RefreshLink(ExpandConstant('{#Desktop}'), PreviousDesktop);
  if Upgrading and (ExpandConstant('{param:TTUPDATE|0}') = '1') then begin
    if PreviousMenu <> '' then RegWriteStringValue(HKCU, UninstallKey, 'MenuLink', PreviousMenu);
    if PreviousDesktop <> '' then RegWriteStringValue(HKCU, UninstallKey, 'DesktopLink', PreviousDesktop);
    exit;
  end;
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

{ All uninstall translations must be compiled into [Code]. Uninstall only
  receives the active language's [CustomMessages] from the install log. }
var
  LanguageBox: TNewComboBox;
  Prompt: TNewStaticText;
  RemoveButton, CancelButton: TNewButton;
  RemovalLanguage: Integer;
  InteractiveRemoval: Boolean;
  Names, Questions, RemoveLabels, CancelLabels, BusyLabels, FailedLabels, DoneLabels: array[0..9] of String;

procedure SetLabels(I: Integer; Name, Question, Remove, Cancel, Busy, Failed, Done: String);
begin
  Names[I] := Name;
  Questions[I] := Question;
  RemoveLabels[I] := Remove;
  CancelLabels[I] := Cancel;
  BusyLabels[I] := Busy;
  FailedLabels[I] := Failed;
  DoneLabels[I] := Done;
end;

function CurrentUILanguage: Word;
  external 'GetUserDefaultUILanguage@kernel32.dll stdcall';

function MatchLanguage(ID: Word): Integer;
begin
  case ID and $03FF of
    4: if (ID = $0404) or (ID = $0C04) or (ID = $1404) or (ID = $7C04) then Result := 2 else Result := 1;
    17: Result := 3;
    18: Result := 4;
    7: Result := 5;
    12: Result := 6;
    10: Result := 7;
    22: Result := 8;
    25: Result := 9;
  else
    Result := 0;
  end;
end;

procedure ChangeRemovalLanguage(Sender: TObject);
begin
  RemovalLanguage := LanguageBox.ItemIndex;
  Prompt.Caption := Questions[RemovalLanguage];
  RemoveButton.Caption := RemoveLabels[RemovalLanguage];
  CancelButton.Caption := CancelLabels[RemovalLanguage];
end;

function ConfirmRemoval: Boolean;
var
  Form: TSetupForm;
  I: Integer;
begin
  SetLabels(0, 'English', 'Uninstall TokenTray? Your settings will be kept.', 'Uninstall', 'Cancel', 'Quit TokenTray first.', 'Could not uninstall TokenTray.', 'TokenTray was removed.');
  SetLabels(1, '简体中文', '卸载 TokenTray？将保留个人设置。', '卸载', '取消', '请先退出 TokenTray。', '无法卸载 TokenTray。', '已卸载 TokenTray。');
  SetLabels(2, '繁體中文', '要移除 TokenTray 嗎？將保留個人設定。', '移除', '取消', '請先結束 TokenTray。', '無法移除 TokenTray。', '已移除 TokenTray。');
  SetLabels(3, '日本語', 'TokenTray をアンインストールしますか？設定は保持されます。', 'アンインストール', 'キャンセル', '先に TokenTray を終了してください。', 'TokenTray を削除できませんでした。', 'TokenTray を削除しました。');
  SetLabels(4, '한국어', 'TokenTray를 제거할까요? 설정은 유지됩니다.', '제거', '취소', '먼저 TokenTray를 종료하세요.', 'TokenTray를 제거하지 못했습니다.', 'TokenTray를 제거했습니다.');
  SetLabels(5, 'Deutsch', 'TokenTray deinstallieren? Ihre Einstellungen bleiben erhalten.', 'Deinstallieren', 'Abbrechen', 'Beenden Sie zuerst TokenTray.', 'Deinstallation fehlgeschlagen.', 'TokenTray wurde entfernt.');
  SetLabels(6, 'Français', 'Désinstaller TokenTray ? Vos réglages seront conservés.', 'Désinstaller', 'Annuler', 'Quittez d’abord TokenTray.', 'Échec de la désinstallation.', 'TokenTray a été désinstallé.');
  SetLabels(7, 'Español', '¿Desinstalar TokenTray? Se conservarán los ajustes.', 'Desinstalar', 'Cancelar', 'Cierre TokenTray primero.', 'No se pudo desinstalar TokenTray.', 'Se ha desinstalado TokenTray.');
  SetLabels(8, 'Português (Brasil)', 'Desinstalar o TokenTray? Suas configurações serão mantidas.', 'Desinstalar', 'Cancelar', 'Feche o TokenTray primeiro.', 'Falha ao desinstalar o TokenTray.', 'TokenTray desinstalado.');
  SetLabels(9, 'Русский', 'Удалить TokenTray? Настройки сохранятся.', 'Удалить', 'Отмена', 'Сначала закройте TokenTray.', 'Не удалось удалить TokenTray.', 'TokenTray удалён.');
  Form := CreateCustomForm(ScaleX(420), ScaleY(166), False, False);
  try
    Form.Caption := 'TokenTray';
    Form.Position := poScreenCenter;
    LanguageBox := TNewComboBox.Create(Form);
    LanguageBox.Parent := Form;
    LanguageBox.Style := csDropDownList;
    LanguageBox.SetBounds(ScaleX(16), ScaleY(16), ScaleX(235), ScaleY(25));
    for I := 0 to 9 do LanguageBox.Items.Add(Names[I]);
    LanguageBox.ItemIndex := RemovalLanguage;
    Prompt := TNewStaticText.Create(Form);
    Prompt.Parent := Form;
    Prompt.AutoSize := False;
    Prompt.WordWrap := True;
    Prompt.SetBounds(ScaleX(16), ScaleY(56), ScaleX(385), ScaleY(58));
    RemoveButton := TNewButton.Create(Form);
    RemoveButton.Parent := Form;
    RemoveButton.SetBounds(ScaleX(88), ScaleY(121), ScaleX(158), ScaleY(30));
    RemoveButton.ModalResult := mrOk;
    CancelButton := TNewButton.Create(Form);
    CancelButton.Parent := Form;
    CancelButton.SetBounds(ScaleX(256), ScaleY(121), ScaleX(148), ScaleY(30));
    CancelButton.Cancel := True;
    CancelButton.Default := True;
    CancelButton.ModalResult := mrCancel;
    LanguageBox.OnChange := @ChangeRemovalLanguage;
    ChangeRemovalLanguage(nil);
    Result := Form.ShowModal = mrOk;
  finally
    Form.Free;
  end;
end;

function InitializeUninstall: Boolean;
var
  I, Code: Integer;
begin
  RemovalLanguage := MatchLanguage(CurrentUILanguage);
  Log('Uninstall UI language index ' + IntToStr(RemovalLanguage));
  for I := 1 to ParamCount do
    if CompareText(ParamStr(I), '/TTCONFIRM') = 0 then InteractiveRemoval := True;
  Result := True;
  if UninstallSilent and not InteractiveRemoval then exit;
  Result := False;
  if not ConfirmRemoval then exit;
  if CheckForMutexes('{#Instance}') then begin
    MsgBox(BusyLabels[RemovalLanguage], mbError, MB_OK);
    exit;
  end;
  if UninstallSilent then begin
    Result := True;
    exit;
  end;
  { Direct double-click: let the native first phase release its lock before
    the new silent process removes the installed uninstaller. }
  if not Exec(ExpandConstant('{uninstallexe}'), '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART',
    '', SW_HIDE, ewNoWait, Code) then MsgBox(FailedLabels[RemovalLanguage], mbError, MB_OK);
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Command, Exe: String;
begin
  if (Step = usDone) and InteractiveRemoval then begin
    if FileExists(ExpandConstant('{app}\token-tray.exe')) then
      MsgBox(FailedLabels[RemovalLanguage], mbError, MB_OK)
    else MsgBox(DoneLabels[RemovalLanguage], mbInformation, MB_OK);
  end;
  if Step <> usUninstall then exit;
  Exe := ExpandConstant('{app}\token-tray.exe');
  if RegQueryStringValue(HKCU, RunKey, 'TokenTray', Command)
    and ((Command = '"' + Exe + '"') or (Command = Exe)) then
    RegDeleteValue(HKCU, RunKey, 'TokenTray');
  RemoveOwnedLink(ExpandConstant('{#Menu}'), 'MenuLink');
  RemoveOwnedLink(ExpandConstant('{#Desktop}'), 'DesktopLink');
end;
