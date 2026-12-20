#ifndef Payload
  #error Payload is required
#endif
#ifndef Version
  #error Version is required
#endif
#ifndef Architecture
  #error Architecture is required
#endif
#ifndef PayloadId
  #error PayloadId is required
#endif
#define ProductId "Aldetl.TypingVE.Installed"
#define ProductKey "Software\Aldetl\TypingVE\Install"
#define VersionFolder Version + "-" + Architecture + "-" + PayloadId
#ifndef WizardTextSize
  #define WizardTextSize 11
#endif

[Setup]
AppId={#ProductId}
AppName=TypingVE
AppVersion={#Version}
AppPublisher=Aldetl
AppPublisherURL=https://xdetail.org/typing/
#ifdef Development
AppVerName=TypingVE {#Version} (development candidate)
#else
AppVerName=TypingVE {#Version}
#endif
#if !defined(Development) && !defined(UnsignedRelease)
SignTool=release
SignedUninstaller=yes
SignedUninstallerDir={#SignedUninstallerDir}
#else
SignedUninstaller=no
#endif
DefaultDirName={localappdata}\Programs\TypingVE
DefaultGroupName=TypingVE
PrivilegesRequired=lowest
ArchitecturesInstallIn64BitMode=x64
#if Architecture == "x64"
ArchitecturesAllowed=x64
#else
ArchitecturesAllowed=x86 x64
#endif
MinVersion=10.0.22000
OutputBaseFilename=TypingVE-{#Version}-win-{#Architecture}-setup
Compression=lzma2
SolidCompression=yes
SetupIconFile={#Icon}
UninstallDisplayIcon={app}\TypingVE.exe
CloseApplications=no
RestartApplications=no
AlwaysRestart=no
SetupMutex=TypingVE.Setup
WizardStyle=modern
ShowLanguageDialog=no
WizardSizePercent=100,100
DisableWelcomePage=yes
DisableDirPage=no
DisableProgramGroupPage=yes
DisableReadyPage=no
DisableFinishedPage=no
UsePreviousAppDir=yes
UsePreviousTasks=no
Uninstallable=IsInstallAction

[LangOptions]
DialogFontName=Segoe UI
DialogFontSize={#WizardTextSize}

[Languages]
Name: english; MessagesFile: "compiler:Default.isl"
Name: chinesesimp; MessagesFile: "ChineseSimplified.isl"

[CustomMessages]
english.DesktopShortcut=Create a &desktop shortcut
chinesesimp.DesktopShortcut=创建桌面快捷方式(&D)
english.DesktopCollision=Another item uses the TypingVE desktop shortcut name. It was left unchanged.
chinesesimp.DesktopCollision=桌面上已有其他项目使用 TypingVE 快捷方式名称，未对其进行更改。
english.DesktopRead=Cannot inspect the desktop shortcut. Close any application using it, then try again.
chinesesimp.DesktopRead=无法检查桌面快捷方式。请关闭正在使用它的应用后重试。
english.LocalData=Cannot locate an absolute LOCALAPPDATA folder.
chinesesimp.LocalData=无法找到绝对路径形式的 LOCALAPPDATA 文件夹。
english.Gate=Cannot acquire the TypingVE installation gate.
chinesesimp.Gate=无法取得 TypingVE 安装互斥锁。
english.Busy=Another TypingVE installation or removal is in progress.
chinesesimp.Busy=另一个 TypingVE 安装或卸载操作正在进行。
english.Registration=The installed product registration is inconsistent. No files were changed.
chinesesimp.Registration=已安装产品的注册信息不一致。未更改任何文件。
english.Version=The installed product version is missing or invalid.
chinesesimp.Version=已安装产品的版本信息缺失或无效。
english.Downgrade=This Setup would downgrade the installed application. Use the current or a newer version.
chinesesimp.Downgrade=此安装程序会降低已安装应用的版本。请使用当前版本或更新版本。
english.Quit=TypingVE could not finish normal Quit. Resolve any Save/Quit prompt and retry. No runtime was replaced.
chinesesimp.Quit=TypingVE 未能完成正常退出。请处理保存或退出提示后重试。未替换任何运行文件。
english.InUse=The previous executable is still in use. Close its error dialogs or other readers and retry.
chinesesimp.InUse=原可执行文件仍在使用中。请关闭其错误对话框或其他读取程序后重试。
english.PathLong=The installation path is too long for Windows sign-in startup.
chinesesimp.PathLong=安装路径过长，无法用于 Windows 登录时自动启动。
english.Activation=Cannot activate the new installed payload.
chinesesimp.Activation=无法启用新安装的运行文件。
english.Startup=Cannot preserve the installed startup registration.
chinesesimp.Startup=无法保留已安装应用的启动注册信息。
english.Collision=This folder contains unowned program files or integration. Choose another folder.
chinesesimp.Collision=此文件夹包含不属于此安装的程序文件或集成项。请选择其他文件夹。
english.Location=Choose a program folder separate from the user data folder and the drive root.
chinesesimp.Location=请选择独立的程序文件夹，不要选择用户数据文件夹或驱动器根目录。
english.Summary=Install TypingVE %1 (%2) for the current user.%n%nProgram files: %3%nUser data: %4%n%nUpgrades and uninstall retain your settings and profiles. Start with Windows stays opt-in in the application Settings. Setup does not launch the app automatically.
chinesesimp.Summary=为当前用户安装 TypingVE %1（%2）。%n%n程序文件：%3%n用户数据：%4%n%n升级和卸载均保留设置与映射配置。登录时自动启动仍需在应用设置中主动启用。安装程序不会自动启动应用。
english.Maintenance=Maintain TypingVE
chinesesimp.Maintenance=维护 TypingVE
english.ChooseAction=Choose what to do with the existing installation.
chinesesimp.ChooseAction=选择如何处理现有安装。
english.ReviewAction=Review the selected action before continuing.
chinesesimp.ReviewAction=继续前请确认所选操作。
english.Removing=Uninstalling TypingVE...
chinesesimp.Removing=正在卸载 TypingVE...
english.Installed=Installed: TypingVE %1 (%2)%nProgram files: %3%n%nAll actions retain your settings and profiles. To change the program folder, uninstall first, then run Setup again.
chinesesimp.Installed=已安装：TypingVE %1（%2）%n程序文件：%3%n%n所有操作均保留设置与映射配置。如需更改程序文件夹，请先卸载，再重新运行安装程序。
english.Repair=&Repair / Reinstall TypingVE %1 (%2)
chinesesimp.Repair=修复 / 重新安装 TypingVE %1（%2）(&R)
english.Upgrade=&Upgrade to TypingVE %1 (%2)
chinesesimp.Upgrade=升级到 TypingVE %1（%2）(&U)
english.Switch=&Switch to %2 — TypingVE %1
chinesesimp.Switch=切换到 %2 — TypingVE %1(&S)
english.UpgradeSwitch=&Upgrade to TypingVE %1 and switch to %2
chinesesimp.UpgradeSwitch=升级到 TypingVE %1 并切换到 %2(&S)
english.Remove=Uninstall TypingVE (retain user data)
chinesesimp.Remove=卸载 TypingVE（保留用户数据）
english.RemoveSummary=Uninstall the existing TypingVE installation from:%n%1%n%nYour settings and profiles in %2 will be retained. Only owned program files and installed integration will be removed.
chinesesimp.RemoveSummary=卸载以下位置的现有 TypingVE：%n%1%n%n将保留 %2 中的设置与映射配置。仅移除所属程序文件及安装集成项。
english.RemoveButton=&Uninstall
chinesesimp.RemoveButton=卸载(&U)
english.RepairButton=&Repair / Reinstall
chinesesimp.RepairButton=修复 / 重新安装(&R)
english.UpgradeButton=&Upgrade
chinesesimp.UpgradeButton=升级(&U)
english.SwitchButton=&Switch to %1
chinesesimp.SwitchButton=切换到 %1(&S)
english.Removed=TypingVE was uninstalled. Your settings and profiles were retained.
chinesesimp.Removed=已卸载 TypingVE。已保留设置与映射配置。
english.RemovalFailed=TypingVE could not be uninstalled. Resolve any Save/Quit prompt, file lock or registration error, then retry. See the uninstall log beside the Setup log when logging is enabled.
chinesesimp.RemovalFailed=未能卸载 TypingVE。请处理保存或退出提示、文件占用或注册错误后重试。启用日志时，卸载日志位于安装日志旁。
english.Action=The requested maintenance action is unavailable. Use auto for first installation, upgrade for a newer version, repair for the same version and architecture, switch for an architecture change, or uninstall for explicit removal.
chinesesimp.Action=请求的维护操作不可用。首次安装使用 auto，新版本升级使用 upgrade，同版本同架构修复使用 repair，架构变更使用 switch，明确卸载使用 uninstall。

[Files]
Source: "{#Payload}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs; Check: IsInstallAction
Source: "{#Payload}\typingve.files"; DestName: "typingve.incoming.files"; Flags: dontcopy

[Icons]
Name: "{autoprograms}\TypingVE"; Filename: "{app}\TypingVE.exe"; WorkingDir: "{app}"; Check: IsInstallAction

[Code]
const
  InstallKey = '{#ProductKey}';
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';
  RunValue = 'TypingVEInstalled';
type
  TMonitorDetails = record
    Size: LongWord;
    MonitorBounds, WorkBounds: TRect;
    Flags: LongWord;
  end;
var
  Gate: THandle;
  PreviousPath, PreviousBase, PreviousVersion, PreviousArch, PreviousRun, ActivationError: String;
  HadProduct, HadRun, Committed, StartupChanged: Boolean;
  TextFactor: Integer;
  Recovery: String;
  Incoming, Snapshot: TArrayOfString;
  TransactionStarted, LayingOut, UserSized: Boolean;
  HeaderTitle, HeaderDescription, MeasureText: TNewStaticText;
  LastFileCaption: String;
  MaintenancePage: TInputOptionWizardPage;
  DetectedProduct, Removed: Boolean;
  DetectedBase, DetectedVersion, DetectedArch, PrimaryAction, ActionLabel, DetectionError: String;
  RequestedAction, MaintenanceAction, Uninstaller: String;
  RemoveIndex: Integer;
  DesktopChoice: TNewCheckBox;
  PreviousDesktopChoice: String;
  HadDesktopChoice, HadDesktopLink, DesktopProtocol, DesktopChanged: Boolean;

function CreateMutexW(Attributes: Integer; Owner: Boolean; Name: String): THandle;
  external 'CreateMutexW@kernel32.dll stdcall';
function CloseHandle(Handle: THandle): Boolean;
  external 'CloseHandle@kernel32.dll stdcall';
function CreateFileW(Name: String; Access, Share: LongWord; Security: Integer;
  Creation, Flags: LongWord; Template: THandle): THandle;
  external 'CreateFileW@kernel32.dll stdcall';
function GetFileAttributesW(Name: String): LongWord;
  external 'GetFileAttributesW@kernel32.dll stdcall';
function GetSystemMetrics(Index: Integer): Integer;
  external 'GetSystemMetrics@user32.dll stdcall';
function MonitorFromWindow(Window: THandle; Flags: LongWord): THandle;
  external 'MonitorFromWindow@user32.dll stdcall';
function GetMonitorInfoW(Monitor: THandle; var Details: TMonitorDetails): Boolean;
  external 'GetMonitorInfoW@user32.dll stdcall';
function GetWindowLongW(Window: THandle; Index: Integer): Longint;
  external 'GetWindowLongW@user32.dll stdcall';
function SetWindowLongW(Window: THandle; Index: Integer; Value: Longint): Longint;
  external 'SetWindowLongW@user32.dll stdcall';

function RegistryRoot: Integer;
begin
  if IsWin64 then Result := HKCU64 else Result := HKCU32;
end;

function ActivePath: String;
begin
  Result := ExpandConstant('{app}');
end;

function StartupCommand(Path: String): String;
begin
  Result := '"' + AddBackslash(Path) + 'TypingVE.exe" --startup';
end;

function NextNumber(var Text: String): Integer;
var Dot, I: Integer; Part: String;
begin
  Dot := Pos('.', Text);
  if Dot = 0 then begin Part := Text; Text := ''; end
  else begin Part := Copy(Text, 1, Dot - 1); Delete(Text, 1, Dot); end;
  Result := -1;
  if Part = '' then Exit;
  for I := 1 to Length(Part) do
    if (Part[I] < '0') or (Part[I] > '9') then Exit;
  Result := StrToIntDef(Part, -1);
end;

function VersionRelation(OldVersion: String): Integer;
var Current: String; A, B, I, Comparison: Integer;
begin
  Current := '{#Version}';
  Comparison := 0;
  for I := 1 to 3 do begin
    A := NextNumber(OldVersion); B := NextNumber(Current);
    if (A < 0) or (B < 0) then RaiseException(CustomMessage('Version'));
    if Comparison = 0 then begin
      if A > B then Comparison := 1;
      if A < B then Comparison := -1;
    end;
  end;
  if (OldVersion <> '') or (Current <> '') then RaiseException(CustomMessage('Version'));
  Result := Comparison;
end;

function IsDowngrade(OldVersion: String): Boolean;
begin
  Result := VersionRelation(OldVersion) > 0;
end;

function IsInstallAction: Boolean;
begin
  Result := MaintenanceAction <> 'uninstall';
end;

function AcquireGate: String;
var Path, Name: String;
begin
  Result := '';
  if Gate <> 0 then Exit;
  Path := RemoveBackslashUnlessRoot(GetEnv('LOCALAPPDATA'));
  if (Length(Path) < 4) or (Length(Path) > 200) then begin
    Result := CustomMessage('LocalData'); Exit;
  end;
  if (Path[2] <> ':') or ((Path[3] <> '\') and (Path[3] <> '/')) then begin
    Result := CustomMessage('LocalData'); Exit;
  end;
  if (Uppercase(Copy(Path, 1, 1)) < 'A') or (Uppercase(Copy(Path, 1, 1)) > 'Z') then begin
    Result := CustomMessage('LocalData'); Exit;
  end;
  StringChangeEx(Path, '\', '/', True);
  Name := 'Global\TypingVE.Maintenance.' + Path;
  Gate := CreateMutexW(0, False, Name);
  if Gate = 0 then Result := CustomMessage('Gate')
  else if DLLGetLastError = 183 then begin
    CloseHandle(Gate); Gate := 0;
    Result := CustomMessage('Busy');
  end;
end;

function ReadInstalled: String;
var Marker: AnsiString;
begin
  Result := '';
  PreviousDesktopChoice := '0';
  HadDesktopChoice := RegQueryStringValue(RegistryRoot, InstallKey, 'DesktopShortcut', PreviousDesktopChoice);
  if not HadDesktopChoice then PreviousDesktopChoice := '0';
  if HadDesktopChoice and (PreviousDesktopChoice <> '0') and (PreviousDesktopChoice <> '1') then begin
    Result := CustomMessage('Registration'); Exit;
  end;
  HadProduct := RegQueryStringValue(RegistryRoot, InstallKey, 'Path', PreviousPath);
  if not HadProduct then begin
    if RegKeyExists(RegistryRoot, InstallKey) then Result := CustomMessage('Registration');
    Exit;
  end;
  if not RegQueryStringValue(RegistryRoot, InstallKey, 'BasePath', PreviousBase)
    or (CompareText(ExpandFileName(PreviousBase), ExpandConstant('{app}')) <> 0)
    or (CompareText(ExpandFileName(PreviousPath), PreviousPath) <> 0)
    or ((CompareText(PreviousPath, PreviousBase) <> 0) and
      (CompareText(Copy(PreviousPath, 1, Length(AddBackslash(PreviousBase) + 'versions\')),
        AddBackslash(PreviousBase) + 'versions\') <> 0))
    or not LoadStringFromFile(AddBackslash(PreviousPath) + 'typingve.install', Marker)
    or (Trim(String(Marker)) <> 'TypingVE.Installed.v1') then begin
    Result := CustomMessage('Registration'); Exit;
  end;
  if not RegQueryStringValue(RegistryRoot, InstallKey, 'Version', PreviousVersion)
    or not RegQueryStringValue(RegistryRoot, InstallKey, 'Architecture', PreviousArch)
    or ((PreviousArch <> 'x64') and (PreviousArch <> 'x86')) then begin
    Result := CustomMessage('Version'); Exit;
  end;
  IsDowngrade(PreviousVersion); { Validate the complete numeric version, also for removal. }
end;

function StopInstalled(Removing: Boolean): String;
var Code: Integer; FileHandle: THandle;
begin
  Result := ReadInstalled;
  if (Result <> '') or not HadProduct then Exit;
  if not Removing and IsDowngrade(PreviousVersion) then begin
    Result := CustomMessage('Downgrade'); Exit;
  end;
  HadRun := RegQueryStringValue(RegistryRoot, RunKey, RunValue, PreviousRun);
  if not Exec(AddBackslash(PreviousPath) + 'TypingVE.exe', '--prepare-install',
      PreviousPath, SW_SHOWNORMAL, ewWaitUntilTerminated, Code) or (Code <> 0) then
    Result := CustomMessage('Quit');
  if Result = '' then begin
    FileHandle := CreateFileW(AddBackslash(PreviousPath) + 'TypingVE.exe', $80000000, 0, 0, 3, $80, 0);
    if FileHandle = THandle(-1) then Result := CustomMessage('InUse')
    else CloseHandle(FileHandle);
  end;
  if Result = '' then begin
    FileHandle := CreateFileW(AddBackslash(PreviousPath) + 'inputsim.dll', $80000000, 0, 0, 3, $80, 0);
    if FileHandle = THandle(-1) then Result := CustomMessage('InUse')
    else CloseHandle(FileHandle);
  end;
end;

{ File transactions stay with the installer lifecycle owner. }
procedure RestoreRegistration; forward;

function StateFile: String;
begin
  Result := ExpandConstant('{app}\.setup\transaction.ini');
end;

procedure CheckLinks(Path: String);
var Attributes: LongWord; Base: String;
begin
  Base := AddBackslash(ActivePath);
  while Length(Path) > Length(Base) do begin
    Attributes := GetFileAttributesW(Path);
    if (Attributes <> $FFFFFFFF) and ((Attributes and $400) <> 0) then
      RaiseException(CustomMessage('Registration'));
    Path := ExtractFileDir(Path);
  end;
end;

procedure ReadList(FileName: String; var Files: TArrayOfString);
var I, J: Integer; Name: String;
begin
  if not LoadStringsFromFile(FileName, Files) or (GetArrayLength(Files) > 512) then
    RaiseException(CustomMessage('Registration'));
  for I := 0 to GetArrayLength(Files) - 1 do begin
    Name := Files[I]; StringChangeEx(Name, '/', '\', True);
    if (Name = '') or (Pos(':', Name) <> 0) or (Pos('..', Name) <> 0)
      or (Name[1] = '\') or (Pos('\\', Name) <> 0)
      or (Pos('\.\', '\' + Name + '\') <> 0)
      or (Name[Length(Name)] = '\') or (Name[Length(Name)] = '.')
      or (Name[Length(Name)] = ' ') or (CompareText(Copy(Name, 1, 6), '.setup') = 0) then
      RaiseException(CustomMessage('Registration'));
    for J := 0 to I - 1 do
      if CompareText(Name, Files[J]) = 0 then RaiseException(CustomMessage('Registration'));
    Files[I] := Name;
  end;
end;

function ContainsFile(Files: TArrayOfString; Name: String): Boolean;
var I: Integer;
begin
  Result := False;
  for I := 0 to GetArrayLength(Files) - 1 do
    if CompareText(Files[I], Name) = 0 then begin Result := True; Exit; end;
end;

procedure CopyChecked(Source, Destination: String);
begin
  CheckLinks(Destination);
  if not ForceDirectories(ExtractFileDir(Destination)) or not FileCopy(Source, Destination, False) then
    RaiseException(CustomMessage('Activation'));
  if GetSHA256OfFile(Source) <> GetSHA256OfFile(Destination) then
    RaiseException(CustomMessage('Activation'));
end;

function DesktopLink: String;
begin
  Result := ExpandConstant('{userdesktop}\TypingVE.lnk');
end;

function DesktopTargets(Path: String): Boolean;
var Shell, Link: Variant; Handle: THandle;
begin
  Result := False;
  if (Path = '') or not FileExists(DesktopLink) then Exit;
  if (GetFileAttributesW(DesktopLink) and $400) <> 0 then Exit;
  { Shell's shortcut loader can return an empty target for a locked file. }
  Handle := CreateFileW(DesktopLink, $80000000, 1, 0, 3, $80, 0);
  if Handle = THandle(-1) then RaiseException(CustomMessage('DesktopRead'));
  try
    try
      Shell := CreateOleObject('WScript.Shell');
      Link := Shell.CreateShortcut(DesktopLink);
      Result := (CompareText(Link.TargetPath, AddBackslash(Path) + 'TypingVE.exe') = 0)
        and (Link.Arguments = '');
    except
      Log('Cannot read desktop shortcut ownership: ' + GetExceptionMessage);
      RaiseException(CustomMessage('DesktopRead'));
    end;
  finally CloseHandle(Handle); end;
end;

function OwnsDesktop: Boolean;
begin
  Result := False;
  if HadProduct and (PreviousDesktopChoice = '1') then Result := DesktopTargets(PreviousPath);
end;

procedure RestoreDesktop;
var Value: String;
begin
  if not DesktopProtocol then Exit;
  if DesktopChanged then begin
    if FileExists(DesktopLink) and not DesktopTargets(ActivePath) and not DesktopTargets(PreviousPath) then
      RaiseException(CustomMessage('DesktopCollision'));
    if HadDesktopLink then begin
      CheckLinks(Recovery + '\desktop.before.lnk');
      { Windows resolves the Desktop, including legitimate redirected folders. }
      if not FileCopy(Recovery + '\desktop.before.lnk', DesktopLink, False) or
        (GetSHA256OfFile(Recovery + '\desktop.before.lnk') <> GetSHA256OfFile(DesktopLink)) then
        RaiseException(CustomMessage('Activation'));
    end
    else if FileExists(DesktopLink) and not DeleteFile(DesktopLink) then
      RaiseException(CustomMessage('Activation'));
  end;
  if HadDesktopChoice then begin
    if not (RegQueryStringValue(RegistryRoot, InstallKey, 'DesktopShortcut', Value) and (Value = PreviousDesktopChoice))
      and not RegWriteStringValue(RegistryRoot, InstallKey, 'DesktopShortcut', PreviousDesktopChoice) then
      RaiseException(CustomMessage('Registration'));
  end else if RegValueExists(RegistryRoot, InstallKey, 'DesktopShortcut') then
    if not RegDeleteValue(RegistryRoot, InstallKey, 'DesktopShortcut') then
      RaiseException(CustomMessage('Registration'));
end;

procedure DeleteOwned(Root, Name: String);
var Path, Directory: String;
begin
  Path := AddBackslash(Root) + Name; CheckLinks(Path);
  if FileExists(Path) and not DeleteFile(Path) then RaiseException(CustomMessage('InUse'));
  Directory := ExtractFileDir(Path);
  while Length(Directory) > Length(RemoveBackslashUnlessRoot(Root)) do begin
    if not RemoveDir(Directory) then Break;
    Directory := ExtractFileDir(Directory);
  end;
end;

procedure ClearTransaction;
var Files: String;
begin
  Files := ExpandConstant('{app}\.setup\transaction.files');
  if FileExists(Files) and not DeleteFile(Files) then RaiseException(CustomMessage('Activation'));
  if FileExists(StateFile) and not DeleteFile(StateFile) then RaiseException(CustomMessage('Activation'));
  TransactionStarted := False;
end;

procedure Rollback;
var I: Integer;
begin
  for I := 0 to GetArrayLength(Snapshot) - 1 do
    CopyChecked(AddBackslash(Recovery) + Snapshot[I], AddBackslash(ActivePath) + Snapshot[I]);
  for I := 0 to GetArrayLength(Incoming) - 1 do
    if not ContainsFile(Snapshot, Incoming[I]) then DeleteOwned(ActivePath, Incoming[I]);
  RestoreRegistration;
  ClearTransaction;
end;

procedure SaveState(Name, Value: String);
begin
  if not SetIniString('Transaction', Name, Value, StateFile) then
    RaiseException(CustomMessage('Activation'));
end;

procedure PrepareSnapshot;
var Files: TArrayOfString; I, N: Integer; Name, Source: String;
begin
  ExtractTemporaryFile('typingve.incoming.files');
  ReadList(ExpandConstant('{tmp}\typingve.incoming.files'), Incoming);
  SetArrayLength(Files, 0); SetArrayLength(Snapshot, 0);
  if HadProduct and (CompareText(PreviousPath, ActivePath) = 0) then
    ReadList(AddBackslash(PreviousPath) + 'typingve.files', Files);
  for I := 0 to GetArrayLength(Incoming) - 1 do begin
    CheckLinks(AddBackslash(ActivePath) + Incoming[I]);
    if FileExists(AddBackslash(ActivePath) + Incoming[I]) and not ContainsFile(Files, Incoming[I]) then
      RaiseException(CustomMessage('Collision'));
  end;
  if not HadProduct and FileExists(ExpandConstant('{autoprograms}\TypingVE.lnk')) then
    RaiseException(CustomMessage('Collision'));
  HadDesktopLink := OwnsDesktop;
  if DesktopChoice.Checked and ((FileExists(DesktopLink) and not HadDesktopLink) or DirExists(DesktopLink)) then
    RaiseException(CustomMessage('DesktopCollision'));
  Name := '{#VersionFolder}-' + GetDateTimeString('yyyymmddhhnnss', #0, #0); N := 0;
  repeat
    Recovery := ExpandConstant('{app}\.setup\recovery\') + Name + '-' + IntToStr(N); N := N + 1;
  until not DirExists(Recovery);
  CheckLinks(Recovery);
  if not ForceDirectories(Recovery) then RaiseException(CustomMessage('Activation'));
  if HadDesktopLink then CopyChecked(DesktopLink, Recovery + '\desktop.before.lnk');
  for I := 0 to GetArrayLength(Files) - 1 do begin
    Source := AddBackslash(ActivePath) + Files[I]; CheckLinks(Source);
    if FileExists(Source) then begin
      CopyChecked(Source, AddBackslash(Recovery) + Files[I]);
      N := GetArrayLength(Snapshot); SetArrayLength(Snapshot, N + 1); Snapshot[N] := Files[I];
    end;
  end;
  if not SaveStringsToFile(AddBackslash(Recovery) + 'snapshot.files', Snapshot, False) then
    RaiseException(CustomMessage('Activation'));
end;

procedure BeginTransaction;
begin
  TransactionStarted := True;
  SaveState('Base', ActivePath); SaveState('Recovery', ExtractFileName(Recovery));
  SaveState('HadProduct', IntToStr(Ord(HadProduct))); SaveState('HadRun', IntToStr(Ord(HadRun)));
  SaveState('Path', PreviousPath); SaveState('Version', PreviousVersion);
  SaveState('Architecture', PreviousArch); SaveState('Run', PreviousRun);
  DesktopProtocol := True;
  DesktopChanged := False;
  SaveState('DesktopProtocol', '1');
  SaveState('HadDesktopChoice', IntToStr(Ord(HadDesktopChoice)));
  SaveState('DesktopChoice', PreviousDesktopChoice);
  SaveState('HadDesktopLink', IntToStr(Ord(HadDesktopLink)));
  SaveState('DesktopChanged', '0');
  if not SaveStringsToFile(ExpandConstant('{app}\.setup\transaction.files'), Incoming, False) then
    RaiseException(CustomMessage('Activation'));
  SaveState('State', 'prepared');
end;

procedure RecoverPending;
var Name: String; I: Integer; Handle: THandle;
begin
  if not FileExists(StateFile) then Exit;
  CheckLinks(StateFile);
  if (GetIniString('Transaction', 'State', '', StateFile) <> 'prepared')
    or (CompareText(GetIniString('Transaction', 'Base', '', StateFile), ActivePath) <> 0) then
    RaiseException(CustomMessage('Registration'));
  Name := GetIniString('Transaction', 'Recovery', '', StateFile);
  if (Name = '') or (Name = '.') or (Pos('\', Name) <> 0) or (Pos('/', Name) <> 0)
    or (Pos(':', Name) <> 0) or (Pos('..', Name) <> 0) then RaiseException(CustomMessage('Registration'));
  Recovery := ExpandConstant('{app}\.setup\recovery\') + Name; CheckLinks(Recovery);
  ReadList(AddBackslash(Recovery) + 'snapshot.files', Snapshot);
  ReadList(ExpandConstant('{app}\.setup\transaction.files'), Incoming);
  for I := 0 to 1 do begin
    if I = 0 then Name := ActivePath + '\TypingVE.exe' else Name := ActivePath + '\inputsim.dll';
    if FileExists(Name) then begin
      Handle := CreateFileW(Name, $80000000, 0, 0, 3, $80, 0);
      if Handle = THandle(-1) then RaiseException(CustomMessage('InUse'));
      CloseHandle(Handle);
    end;
  end;
  PreviousBase := ActivePath;
  PreviousPath := GetIniString('Transaction', 'Path', '', StateFile);
  PreviousVersion := GetIniString('Transaction', 'Version', '', StateFile);
  PreviousArch := GetIniString('Transaction', 'Architecture', '', StateFile);
  PreviousRun := GetIniString('Transaction', 'Run', '', StateFile);
  HadProduct := GetIniString('Transaction', 'HadProduct', '', StateFile) = '1';
  HadRun := GetIniString('Transaction', 'HadRun', '', StateFile) = '1';
  DesktopProtocol := GetIniString('Transaction', 'DesktopProtocol', '', StateFile) = '1';
  if DesktopProtocol then begin
    Name := GetIniString('Transaction', 'HadDesktopChoice', '', StateFile);
    if (Name <> '0') and (Name <> '1') then RaiseException(CustomMessage('Registration'));
    HadDesktopChoice := Name = '1';
    PreviousDesktopChoice := GetIniString('Transaction', 'DesktopChoice', '', StateFile);
    Name := GetIniString('Transaction', 'HadDesktopLink', '', StateFile);
    if (Name <> '0') and (Name <> '1') then RaiseException(CustomMessage('Registration'));
    HadDesktopLink := Name = '1';
    Name := GetIniString('Transaction', 'DesktopChanged', '', StateFile);
    if (Name <> '0') and (Name <> '1') then RaiseException(CustomMessage('Registration'));
    DesktopChanged := Name = '1';
    if ((PreviousDesktopChoice <> '0') and (PreviousDesktopChoice <> '1')) or
      (HadDesktopLink and not FileExists(Recovery + '\desktop.before.lnk')) then
      RaiseException(CustomMessage('Registration'));
    if (HadDesktopChoice and not HadProduct) or
      (HadDesktopLink and (not HadProduct or (PreviousDesktopChoice <> '1'))) then
      RaiseException(CustomMessage('Registration'));
  end;
  if ((GetIniString('Transaction', 'HadProduct', '!', StateFile) <> '0') and not HadProduct)
    or ((GetIniString('Transaction', 'HadRun', '!', StateFile) <> '0') and not HadRun) then
    RaiseException(CustomMessage('Registration'));
  if HadProduct then begin
    if (CompareText(ExpandFileName(PreviousPath), PreviousPath) <> 0)
      or ((CompareText(PreviousPath, ActivePath) <> 0) and
        (CompareText(Copy(PreviousPath, 1, Length(ActivePath + '\versions\')), ActivePath + '\versions\') <> 0))
      or ((PreviousArch <> 'x64') and (PreviousArch <> 'x86')) then
      RaiseException(CustomMessage('Registration'));
    IsDowngrade(PreviousVersion);
    if (CompareText(PreviousPath, ActivePath) = 0) and
      (not ContainsFile(Snapshot, 'TypingVE.exe') or not ContainsFile(Snapshot, 'inputsim.dll')) then
      RaiseException(CustomMessage('Registration'));
  end else if GetArrayLength(Snapshot) <> 0 then RaiseException(CustomMessage('Registration'));
  StartupChanged := HadRun and (PreviousRun = StartupCommand(PreviousPath));
  TransactionStarted := True;
  Rollback;
end;

function ValidateAction: String;
var Command, Name: String; I: Integer;
begin
  Result := ReadInstalled;
  if Result <> '' then Exit;
  if (HadProduct <> DetectedProduct) or
    (HadProduct and ((PreviousBase <> DetectedBase) or (PreviousVersion <> DetectedVersion)
      or (PreviousArch <> DetectedArch))) then begin Result := CustomMessage('Registration'); Exit; end;
  if (MaintenanceAction = '') or ((MaintenanceAction <> 'uninstall') and
    (MaintenanceAction <> PrimaryAction)) then begin Result := CustomMessage('Action'); Exit; end;
  if IsInstallAction then Exit;
  if not HadProduct or not RegQueryStringValue(RegistryRoot,
    'Software\Microsoft\Windows\CurrentVersion\Uninstall\{#ProductId}_is1',
    'UninstallString', Command) then begin Result := CustomMessage('Registration'); Exit; end;
  Uninstaller := RemoveQuotes(Command);
  Name := ExtractFileName(Uninstaller);
  if (CompareText(ExtractFileDir(Uninstaller), PreviousBase) <> 0)
    or (CompareText(ExpandFileName(Uninstaller), Uninstaller) <> 0)
    or (Length(Name) <> 12) or (CompareText(Copy(Name, 1, 5), 'unins') <> 0)
    or (CompareText(Copy(Name, 9, 4), '.exe') <> 0)
    or not FileExists(Uninstaller) or not FileExists(ChangeFileExt(Uninstaller, '.dat')) then begin
    Result := CustomMessage('Registration'); Exit;
  end;
  for I := 6 to 8 do if (Name[I] < '0') or (Name[I] > '9') then begin
    Result := CustomMessage('Registration'); Exit;
  end;
  CheckLinks(Uninstaller);
end;

procedure RemoveInstalled;
var Error, Parameters, Value: String; Code, I: Integer;
begin
  Error := ValidateAction;
  if Error <> '' then RaiseException(Error);
  WizardForm.StatusLabel.Caption := CustomMessage('Removing');
  WizardForm.FilenameLabel.Caption := '';
  Parameters := '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART';
  if ExpandConstant('{log}') <> '' then
    Parameters := Parameters + ' /LOG="' + ExpandConstant('{log}') + '.uninstall.log"';
  if not Exec(Uninstaller, Parameters, PreviousBase, SW_HIDE, ewWaitUntilTerminated, Code) then
    RaiseException(CustomMessage('RemovalFailed'));
  Log('Uninstaller process result: ' + IntToStr(Code));
  if Code <> 0 then RaiseException(CustomMessage('RemovalFailed'));
  { Inno terminates the original EXE before usPostUninstall. The clone holds
    the existing gate until DeinitializeUninstall finishes integration cleanup. }
  for I := 1 to 600 do begin
    Error := AcquireGate;
    if Error <> CustomMessage('Busy') then Break;
    Sleep(50);
  end;
  if (Error <> '') or RegKeyExists(RegistryRoot, InstallKey)
    or FileExists(AddBackslash(PreviousBase) + 'TypingVE.exe') then
    RaiseException(CustomMessage('RemovalFailed'));
  Log('Uninstaller gate released; removal verified.');
  Removed := True;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var Base, Data: String;
begin
  try Result := ValidateAction; except Result := GetExceptionMessage; end;
  if (Result <> '') or not IsInstallAction then Exit;
  Result := AcquireGate;
  if Result <> '' then Exit;
  try
    Base := AddBackslash(ActivePath); Data := AddBackslash(GetEnv('LOCALAPPDATA') + '\xdetail\typing');
    if (Length(RemoveBackslashUnlessRoot(Base)) < 4)
      or (CompareText(Copy(Base, 1, Length(Data)), Data) = 0)
      or (CompareText(Copy(Data, 1, Length(Base)), Base) = 0) then
      RaiseException(CustomMessage('Location'));
    RecoverPending;
    Result := StopInstalled(False);
    if (Result = '') and (Length(StartupCommand(ActivePath)) > 260) then Result := CustomMessage('PathLong');
    if Result = '' then PrepareSnapshot;
  except Result := GetExceptionMessage; end;
end;

procedure CurStepChanged(Step: TSetupStep);
begin
  if not IsInstallAction then begin
    if Step = ssPostInstall then begin
      try RemoveInstalled;
      except
        ActivationError := GetExceptionMessage; Log('REMOVAL FAILED: ' + ActivationError);
        if not WizardSilent then MsgBox(ActivationError, mbError, MB_OK);
      end;
    end;
    Exit;
  end;
  if Step = ssInstall then begin BeginTransaction; Exit; end;
  if Step <> ssPostInstall then Exit;
  try
  if not RegWriteStringValue(RegistryRoot, InstallKey, 'BasePath', ExpandConstant('{app}'))
    or not RegWriteStringValue(RegistryRoot, InstallKey, 'Path', ActivePath)
    or not RegWriteStringValue(RegistryRoot, InstallKey, 'Version', '{#Version}')
    or not RegWriteStringValue(RegistryRoot, InstallKey, 'Architecture', '{#Architecture}') then
    RaiseException(CustomMessage('Activation'));
  if HadRun and (PreviousRun = StartupCommand(PreviousPath)) then begin
    if not RegWriteStringValue(RegistryRoot, RunKey, RunValue, StartupCommand(ActivePath)) then
      RaiseException(CustomMessage('Startup'));
    StartupChanged := True;
  end;
  if DesktopChoice.Checked or HadDesktopLink then begin
    if FileExists(DesktopLink) and not OwnsDesktop then RaiseException(CustomMessage('DesktopCollision'));
    SaveState('DesktopChanged', '1'); DesktopChanged := True;
    if DesktopChoice.Checked then
      CreateShellLink(DesktopLink, 'TypingVE', ActivePath + '\TypingVE.exe', '', ActivePath,
        ActivePath + '\TypingVE.exe', 0, SW_SHOWNORMAL)
    else if FileExists(DesktopLink) and not DeleteFile(DesktopLink) then
      RaiseException(CustomMessage('Activation'));
  end;
  if not RegWriteStringValue(RegistryRoot, InstallKey, 'DesktopShortcut', IntToStr(Ord(DesktopChoice.Checked))) then
    RaiseException(CustomMessage('Activation'));
  ClearTransaction;
  Committed := True;
  except
    ActivationError := GetExceptionMessage;
    Log('ACTIVATION FAILED: ' + ActivationError);
    try Rollback; except Log('ROLLBACK FAILED: ' + GetExceptionMessage + '; recovery: ' + Recovery); end;
    if not WizardSilent then MsgBox(ActivationError, mbError, MB_OK);
  end;
end;

function GetCustomSetupExitCode: Integer;
begin
  if Committed or Removed then Result := 0 else Result := 1;
end;

function RestoreValue(Name, Expected: String): Boolean;
var Value: String;
begin
  Result := (RegQueryStringValue(RegistryRoot, InstallKey, Name, Value) and (Value = Expected))
    or RegWriteStringValue(RegistryRoot, InstallKey, Name, Expected);
end;

procedure RestoreRegistration;
var Value: String;
begin
  RestoreDesktop;
  if HadProduct then begin
    if not RestoreValue('BasePath', PreviousBase) or not RestoreValue('Path', PreviousPath)
      or not RestoreValue('Version', PreviousVersion) or not RestoreValue('Architecture', PreviousArch) then
      RaiseException(CustomMessage('Registration'));
    CreateShellLink(ExpandConstant('{autoprograms}\TypingVE.lnk'), 'TypingVE',
      AddBackslash(PreviousPath) + 'TypingVE.exe', '', PreviousBase,
      AddBackslash(PreviousPath) + 'TypingVE.exe', 0, SW_SHOWNORMAL);
  end else begin
    RegDeleteValue(RegistryRoot, InstallKey, 'Path');
    RegDeleteValue(RegistryRoot, InstallKey, 'BasePath');
    RegDeleteValue(RegistryRoot, InstallKey, 'Version');
    RegDeleteValue(RegistryRoot, InstallKey, 'Architecture');
    RegDeleteKeyIfEmpty(RegistryRoot, InstallKey);
    if RegQueryStringValue(RegistryRoot, InstallKey, 'Path', Value) then RaiseException(CustomMessage('Registration'));
    if not DeleteFile(ExpandConstant('{autoprograms}\TypingVE.lnk')) and
      FileExists(ExpandConstant('{autoprograms}\TypingVE.lnk')) then RaiseException(CustomMessage('Registration'));
  end;
  if StartupChanged and not RegWriteStringValue(RegistryRoot, RunKey, RunValue, PreviousRun) then
    RaiseException(CustomMessage('Startup'));
end;

procedure DeinitializeSetup;
begin
  try
    if TransactionStarted and not Committed then
      try Rollback; except Log('ROLLBACK FAILED: ' + GetExceptionMessage + '; recovery: ' + Recovery); end;
  finally
    if Gate <> 0 then begin CloseHandle(Gate); Gate := 0; end;
  end;
end;

function InitializeUninstall: Boolean;
var Error: String; Handle: THandle;
begin
  Error := AcquireGate;
  if Error = '' then begin
    try RecoverPending; Error := StopInstalled(True); except Error := GetExceptionMessage; end;
  end;
  if (Error = '') and not HadProduct and FileExists(ActivePath + '\TypingVE.exe') then
    Error := CustomMessage('Registration');
  if (Error = '') and HadProduct and not RegWriteStringValue(RegistryRoot, InstallKey, 'Path', PreviousPath) then
    Error := CustomMessage('Registration');
  if (Error = '') and HadDesktopChoice and
    not RegWriteStringValue(RegistryRoot, InstallKey, 'DesktopShortcut', PreviousDesktopChoice) then
    Error := CustomMessage('Registration');
  if Error = '' then begin
    try
      if OwnsDesktop then begin
        Handle := CreateFileW(DesktopLink, $10000, 0, 0, 3, $80, 0);
        if Handle = THandle(-1) then Error := CustomMessage('InUse')
        else CloseHandle(Handle);
      end;
    except Error := GetExceptionMessage; end;
  end;
  if (Error = '') and HadRun and (PreviousRun = StartupCommand(PreviousPath)) then
    if not RegWriteStringValue(RegistryRoot, RunKey, RunValue, PreviousRun) then
      Error := CustomMessage('Startup');
  Result := Error = '';
  if not Result then begin
    if not UninstallSilent then MsgBox(Error, mbError, MB_OK);
    if Gate <> 0 then begin CloseHandle(Gate); Gate := 0; end;
  end;
end;

procedure RemoveRecovery;
var Found: TFindRec; Root, Directory: String; Files: TArrayOfString; I: Integer;
begin
  Root := ExpandConstant('{app}\.setup\recovery'); CheckLinks(Root);
  if FindFirst(Root + '\*', Found) then begin
    try
      repeat
        if ((Found.Attributes and $10) <> 0) and (Found.Name <> '.') and (Found.Name <> '..') then begin
          Directory := Root + '\' + Found.Name; CheckLinks(Directory);
          if FileExists(Directory + '\snapshot.files') then begin
            ReadList(Directory + '\snapshot.files', Files);
            for I := 0 to GetArrayLength(Files) - 1 do DeleteOwned(Directory, Files[I]);
            if not DeleteFile(Directory + '\snapshot.files') then RaiseException(CustomMessage('InUse'));
            if FileExists(Directory + '\desktop.before.lnk') and not DeleteFile(Directory + '\desktop.before.lnk') then
              RaiseException(CustomMessage('InUse'));
            RemoveDir(Directory);
          end;
        end;
      until not FindNext(Found);
    finally FindClose(Found); end;
  end;
  RemoveDir(Root); RemoveDir(ExpandConstant('{app}\.setup'));
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var Command, Path: String;
begin
  if Step = usUninstall then begin
    if OwnsDesktop and not DeleteFile(DesktopLink) then RaiseException(CustomMessage('InUse'));
    RemoveRecovery; Exit;
  end;
  if Step <> usPostUninstall then Exit;
  if RegQueryStringValue(RegistryRoot, InstallKey, 'BasePath', Path)
    and (CompareText(Path, ExpandConstant('{app}')) = 0) then begin
    if RegQueryStringValue(RegistryRoot, RunKey, RunValue, Command)
      and (Command = StartupCommand(PreviousPath)) then
      if not RegDeleteValue(RegistryRoot, RunKey, RunValue) then RaiseException(CustomMessage('Startup'));
    if not RegDeleteValue(RegistryRoot, InstallKey, 'Path')
      or not RegDeleteValue(RegistryRoot, InstallKey, 'BasePath')
      or not RegDeleteValue(RegistryRoot, InstallKey, 'Version')
      or not RegDeleteValue(RegistryRoot, InstallKey, 'Architecture') then
      RaiseException(CustomMessage('Registration'));
    if RegValueExists(RegistryRoot, InstallKey, 'DesktopShortcut') and
      not RegDeleteValue(RegistryRoot, InstallKey, 'DesktopShortcut') then RaiseException(CustomMessage('Registration'));
    RegDeleteKeyIfEmpty(RegistryRoot, InstallKey);
  end;
end;

procedure DeinitializeUninstall;
begin
  if Gate <> 0 then begin CloseHandle(Gate); Gate := 0; end;
end;

function UpdateReadyMemo(Space, NewLine, MemoUserInfoInfo, MemoDirInfo, MemoTypeInfo,
  MemoComponentsInfo, MemoGroupInfo, MemoTasksInfo: String): String;
begin
  if not IsInstallAction then
    Result := FmtMessage(CustomMessage('RemoveSummary'), [ExpandConstant('{app}'),
      GetEnv('LOCALAPPDATA') + '\xdetail\typing'])
  else begin
    Result := FmtMessage(CustomMessage('Summary'), ['{#Version}', '{#Architecture}',
      ExpandConstant('{app}'), GetEnv('LOCALAPPDATA') + '\xdetail\typing']);
    if DetectedProduct then Result := ActionLabel + NewLine + NewLine + Result;
  end;
end;

{ One compact header/body/footer frame for every native wizard page. }
procedure CancelButtonClick(Page: Integer; var Cancel, Confirm: Boolean);
begin
  if not TransactionStarted then Confirm := False;
end;

function ShouldSkipPage(Page: Integer): Boolean;
var Base: String;
begin
  Result := ((Page = wpSelectDir) and RegQueryStringValue(RegistryRoot, InstallKey, 'BasePath', Base))
    or ((MaintenancePage <> nil) and (Page = MaintenancePage.ID) and not DetectedProduct);
end;

function TextHeight(LabelControl: TNewStaticText; Width: Integer): Integer;
begin
  LabelControl.Width := Width; LabelControl.WordWrap := True;
  LabelControl.AdjustHeight; Result := LabelControl.Height;
end;

procedure ActionChanged(Sender: TObject);
begin
  if MaintenancePage.SelectedValueIndex = RemoveIndex then MaintenanceAction := 'uninstall'
  else if MaintenancePage.SelectedValueIndex >= 0 then MaintenanceAction := PrimaryAction
  else MaintenanceAction := '';
  WizardForm.NextButton.Enabled := MaintenanceAction <> '';
end;

procedure CreateMaintenancePage;
var Relation: Integer; MessageText, LabelKey: String;
begin
  RequestedAction := Lowercase(ExpandConstant('{param:ACTION|auto}'));
  DetectedProduct := RegKeyExists(RegistryRoot, InstallKey);
  PrimaryAction := 'auto';
  if DetectedProduct then begin
    RegQueryStringValue(RegistryRoot, InstallKey, 'BasePath', DetectedBase);
    RegQueryStringValue(RegistryRoot, InstallKey, 'Version', DetectedVersion);
    RegQueryStringValue(RegistryRoot, InstallKey, 'Architecture', DetectedArch);
    WizardForm.DirEdit.Text := DetectedBase;
    PrimaryAction := '';
    try
      Relation := VersionRelation(DetectedVersion);
      if Relation > 0 then DetectionError := CustomMessage('Downgrade')
      else begin
        PrimaryAction := 'repair'; LabelKey := 'Repair';
        if Relation < 0 then begin PrimaryAction := 'upgrade'; LabelKey := 'Upgrade'; end;
        if DetectedArch <> '{#Architecture}' then begin
          PrimaryAction := 'switch'; LabelKey := 'Switch';
          if Relation < 0 then LabelKey := 'UpgradeSwitch';
        end;
        ActionLabel := FmtMessage(CustomMessage(LabelKey), ['{#Version}', '{#Architecture}']);
        StringChangeEx(ActionLabel, '&', '', True);
      end;
    except DetectionError := GetExceptionMessage; end;
  end;
  MessageText := FmtMessage(CustomMessage('Installed'), [DetectedVersion, DetectedArch, DetectedBase]);
  if DetectionError <> '' then MessageText := MessageText + #13#10#13#10 + DetectionError;
  MaintenancePage := CreateInputOptionPage(wpSelectDir, CustomMessage('Maintenance'),
    CustomMessage('ChooseAction'), MessageText, True, True);
  MaintenancePage.Surface.Color := WizardForm.Color;
  MaintenancePage.SubCaptionLabel.Font.Assign(WizardForm.Font);
  MaintenancePage.CheckListBox.Font.Assign(WizardForm.Font);
  MaintenancePage.CheckListBox.Color := WizardForm.Color;
  MaintenancePage.CheckListBox.BorderStyle := bsNone;
  if DetectedProduct and (PrimaryAction <> '') then MaintenancePage.Add(ActionLabel);
  RemoveIndex := MaintenancePage.Add(CustomMessage('Remove'));
  MaintenancePage.SelectedValueIndex := -1;
  MaintenanceAction := RequestedAction;
  if RequestedAction = 'auto' then begin
    MaintenanceAction := PrimaryAction;
    if WizardSilent and (PrimaryAction = 'switch') then MaintenanceAction := '';
  end;
  if DetectedProduct then begin
    if MaintenanceAction = 'uninstall' then MaintenancePage.SelectedValueIndex := RemoveIndex
    else if (MaintenanceAction <> '') and (MaintenanceAction = PrimaryAction) then
      MaintenancePage.SelectedValueIndex := 0;
  end;
  MaintenancePage.CheckListBox.OnClickCheck := @ActionChanged;
end;

function NextButtonClick(Page: Integer): Boolean;
begin
  Result := True;
  if Page = MaintenancePage.ID then begin
    ActionChanged(MaintenancePage.CheckListBox);
    Result := MaintenanceAction <> '';
  end;
end;

procedure FitWizardToWorkArea;
var Details: TMonitorDetails; Left, Top: Integer;
begin
  Details.Size := 40; { Win32 MONITORINFO: DWORD, two RECTs, DWORD. }
  if not GetMonitorInfoW(MonitorFromWindow(WizardForm.Handle, 2), Details) then
    RaiseException(SysErrorMessage(DLLGetLastError));
  Left := WizardForm.Left; Top := WizardForm.Top;
  if Left + WizardForm.Width > Details.WorkBounds.Right then
    Left := Details.WorkBounds.Right - WizardForm.Width;
  if Top + WizardForm.Height > Details.WorkBounds.Bottom then
    Top := Details.WorkBounds.Bottom - WizardForm.Height;
  if Left < Details.WorkBounds.Left then Left := Details.WorkBounds.Left;
  if Top < Details.WorkBounds.Top then Top := Details.WorkBounds.Top;
  WizardForm.Left := Left; WizardForm.Top := Top;
end;

procedure ArrangeWizard(Sender: TObject);
var Gap, Width, HeaderBottom, Bottom, ButtonWidth, ButtonHeight, MemoHeight,
  DirHeight, BodyHeight, MinBodyHeight, DesiredHeight, Chrome, InfoHeight, ChoiceHeight, DesktopHeight, I: Integer;
begin
  if LayingOut or (HeaderTitle = nil) then Exit;
  LayingOut := True;
  try
    Gap := MulDiv(ScaleX(10), TextFactor, 100);
    Width := WizardForm.ClientWidth - 2 * Gap;
    HeaderTitle.SetBounds(Gap, Gap, Width, HeaderTitle.Height);
    HeaderBottom := Gap + TextHeight(HeaderTitle, Width);
    HeaderDescription.Visible := HeaderDescription.Caption <> '';
    if HeaderDescription.Visible then begin
      HeaderDescription.SetBounds(Gap, HeaderBottom + Gap, Width, HeaderDescription.Height);
      HeaderBottom := HeaderDescription.Top + TextHeight(HeaderDescription, Width);
    end;
    ButtonWidth := WizardForm.CalculateButtonWidth([WizardForm.BackButton.Caption,
      WizardForm.NextButton.Caption, WizardForm.CancelButton.Caption]);
    ButtonHeight := -WizardForm.Font.Height + 2 * MulDiv(ScaleY(5), TextFactor, 100);
    WizardForm.BackButton.Width := ButtonWidth; WizardForm.BackButton.Height := ButtonHeight;
    WizardForm.NextButton.Width := ButtonWidth; WizardForm.NextButton.Height := ButtonHeight;
    WizardForm.CancelButton.Width := ButtonWidth; WizardForm.CancelButton.Height := ButtonHeight;
    WizardForm.DirBrowseButton.Width := WizardForm.CalculateButtonWidth([WizardForm.DirBrowseButton.Caption]);
    WizardForm.DirBrowseButton.Height := ButtonHeight;
    if not IsInstallAction then
      MeasureText.Caption := FmtMessage(CustomMessage('RemoveSummary'), [WizardForm.DirEdit.Text,
        GetEnv('LOCALAPPDATA') + '\xdetail\typing'])
    else begin
      MeasureText.Caption := FmtMessage(CustomMessage('Summary'), ['{#Version}', '{#Architecture}',
        WizardForm.DirEdit.Text, GetEnv('LOCALAPPDATA') + '\xdetail\typing']);
      if DetectedProduct then MeasureText.Caption := ActionLabel + #13#10#13#10 + MeasureText.Caption;
    end;
    MemoHeight := TextHeight(MeasureText, Width - ScaleX(20)) + Gap;
    DesktopHeight := 0;
    if IsInstallAction then begin
      MeasureText.Caption := DesktopChoice.Caption;
      DesktopHeight := TextHeight(MeasureText, Width - 3 * Gap) + Gap;
    end;
    WizardForm.SelectDirLabel.SetBounds(0, 0, Width, WizardForm.SelectDirLabel.Height);
    DirHeight := TextHeight(WizardForm.SelectDirLabel, Width);
    WizardForm.SelectDirBrowseLabel.SetBounds(0, DirHeight + Gap, Width, WizardForm.SelectDirBrowseLabel.Height);
    DirHeight := WizardForm.SelectDirBrowseLabel.Top + TextHeight(WizardForm.SelectDirBrowseLabel, Width);
    WizardForm.DirEdit.SetBounds(0, DirHeight + Gap,
      Width - WizardForm.DirBrowseButton.Width - Gap, ButtonHeight);
    WizardForm.DirBrowseButton.Left := Width - WizardForm.DirBrowseButton.Width;
    WizardForm.DirBrowseButton.Top := WizardForm.DirEdit.Top;
    WizardForm.DiskSpaceLabel.SetBounds(0, WizardForm.DirEdit.Top + ButtonHeight + Gap,
      Width, WizardForm.DiskSpaceLabel.Height);
    DirHeight := WizardForm.DiskSpaceLabel.Top + TextHeight(WizardForm.DiskSpaceLabel, Width);
    BodyHeight := MemoHeight;
    if DirHeight > BodyHeight then BodyHeight := DirHeight;
    MinBodyHeight := DirHeight;
    if WizardForm.InnerNotebook.ActivePage = WizardForm.ReadyPage then begin
      BodyHeight := MemoHeight + DesktopHeight;
      MinBodyHeight := -2 * WizardForm.Font.Height + Gap + DesktopHeight;
    end;
    InfoHeight := TextHeight(MaintenancePage.SubCaptionLabel, Width);
    ChoiceHeight := ButtonHeight;
    for I := 0 to MaintenancePage.CheckListBox.Items.Count - 1 do begin
      MeasureText.Caption := MaintenancePage.CheckListBox.ItemCaption[I];
      DesiredHeight := TextHeight(MeasureText, Width - 4 * Gap) + Gap;
      if DesiredHeight > ChoiceHeight then ChoiceHeight := DesiredHeight;
    end;
    MaintenancePage.CheckListBox.MinItemHeight := ChoiceHeight;
    if WizardForm.CurPageID = MaintenancePage.ID then begin
      BodyHeight := InfoHeight + Gap + ChoiceHeight * MaintenancePage.CheckListBox.Items.Count;
      MinBodyHeight := InfoHeight + Gap + ChoiceHeight;
    end;
    if WizardForm.OuterNotebook.ActivePage = WizardForm.FinishedPage then begin
      BodyHeight := TextHeight(WizardForm.FinishedLabel, Width);
      MinBodyHeight := BodyHeight;
    end else if WizardForm.InnerNotebook.ActivePage = WizardForm.InstallingPage then begin
      BodyHeight := TextHeight(WizardForm.StatusLabel, Width) +
        TextHeight(WizardForm.FilenameLabel, Width) + WizardForm.ProgressGauge.Height + 2 * Gap;
      MinBodyHeight := BodyHeight;
    end;
    Chrome := WizardForm.Height - WizardForm.ClientHeight;
    WizardForm.Constraints.MinHeight := HeaderBottom + ButtonHeight + MinBodyHeight + 4 * Gap + Chrome;
    if not UserSized then begin
      DesiredHeight := HeaderBottom + BodyHeight + ButtonHeight + 5 * Gap + Chrome;
      if DesiredHeight > GetSystemMetrics(17) then DesiredHeight := GetSystemMetrics(17);
      WizardForm.Height := DesiredHeight;
    end;
    WizardForm.Constraints.MinWidth := 3 * ButtonWidth + 4 * Gap + WizardForm.Width - WizardForm.ClientWidth;
    Bottom := WizardForm.ClientHeight - Gap - ButtonHeight;
    WizardForm.CancelButton.SetBounds(WizardForm.ClientWidth - Gap - ButtonWidth, Bottom, ButtonWidth, ButtonHeight);
    if WizardForm.CancelButton.Visible then
      WizardForm.NextButton.Left := WizardForm.CancelButton.Left - Gap - ButtonWidth
    else WizardForm.NextButton.Left := WizardForm.ClientWidth - Gap - ButtonWidth;
    WizardForm.NextButton.Top := Bottom;
    WizardForm.BackButton.Left := WizardForm.NextButton.Left - Gap - ButtonWidth;
    WizardForm.BackButton.Top := Bottom;
    WizardForm.Bevel.Top := Bottom - Gap;
    WizardForm.OuterNotebook.SetBounds(Gap, HeaderBottom + Gap, Width,
      WizardForm.Bevel.Top - HeaderBottom - 2 * Gap);
    WizardForm.InnerNotebook.SetBounds(0, 0, Width, WizardForm.OuterNotebook.Height);
    MaintenancePage.SubCaptionLabel.SetBounds(0, 0, Width, InfoHeight);
    MaintenancePage.CheckListBox.SetBounds(0, InfoHeight + Gap, Width,
      WizardForm.OuterNotebook.Height - InfoHeight - Gap);
    WizardForm.MainPanel.Visible := False;
    WizardForm.ReadyLabel.Visible := False;
    WizardForm.ReadyMemo.SetBounds(0, 0, Width, WizardForm.OuterNotebook.Height - DesktopHeight);
    DesktopChoice.Visible := IsInstallAction;
    if DesktopHeight > 0 then DesktopChoice.SetBounds(0, WizardForm.ReadyMemo.Height + Gap,
      Width, DesktopHeight - Gap);
    WizardForm.ReadyMemo.WordWrap := True;
    if MemoHeight > WizardForm.ReadyMemo.Height then WizardForm.ReadyMemo.ScrollBars := ssVertical
    else WizardForm.ReadyMemo.ScrollBars := ssNone;
    WizardForm.StatusLabel.SetBounds(0, 0, Width, WizardForm.StatusLabel.Height);
    TextHeight(WizardForm.StatusLabel, Width);
    WizardForm.FilenameLabel.SetBounds(0, WizardForm.StatusLabel.Height + Gap, Width, WizardForm.FilenameLabel.Height);
    TextHeight(WizardForm.FilenameLabel, Width);
    WizardForm.ProgressGauge.SetBounds(0, WizardForm.FilenameLabel.Top + WizardForm.FilenameLabel.Height + Gap,
      Width, WizardForm.ProgressGauge.Height);
    WizardForm.FinishedHeadingLabel.Visible := False;
    WizardForm.FinishedLabel.SetBounds(0, 0, Width, WizardForm.FinishedLabel.Height);
    TextHeight(WizardForm.FinishedLabel, Width);
    FitWizardToWorkArea;
  finally LayingOut := False; end;
end;

procedure CurInstallProgressChanged(Current, Maximum: Integer);
begin
  if LastFileCaption <> WizardForm.FilenameLabel.Caption then begin
    LastFileCaption := WizardForm.FilenameLabel.Caption;
    ArrangeWizard(WizardForm);
  end;
end;

procedure ResizeWizard(Sender: TObject);
begin
  if not LayingOut then begin UserSized := True; ArrangeWizard(Sender); end;
end;

procedure CurPageChanged(Page: Integer);
begin
  if Page = MaintenancePage.ID then
    WizardForm.NextButton.Enabled := MaintenancePage.SelectedValueIndex >= 0;
  if (Page = wpReady) and not IsInstallAction then WizardForm.NextButton.Caption := CustomMessage('RemoveButton');
  if (Page = wpReady) and DetectedProduct and IsInstallAction then begin
    if MaintenanceAction = 'switch' then
      WizardForm.NextButton.Caption := FmtMessage(CustomMessage('SwitchButton'), ['{#Architecture}'])
    else if MaintenanceAction = 'upgrade' then WizardForm.NextButton.Caption := CustomMessage('UpgradeButton')
    else WizardForm.NextButton.Caption := CustomMessage('RepairButton');
  end;
  if Page = wpFinished then begin
    HeaderTitle.Caption := WizardForm.FinishedHeadingLabel.Caption;
    HeaderDescription.Caption := '';
    if Removed then begin
      HeaderTitle.Caption := CustomMessage('Maintenance');
      WizardForm.FinishedLabel.Caption := CustomMessage('Removed');
    end else if not Committed then begin
      if not IsInstallAction then HeaderTitle.Caption := CustomMessage('RemovalFailed')
      else HeaderTitle.Caption := CustomMessage('Activation');
      WizardForm.FinishedLabel.Caption := ActivationError;
    end else if DetectedProduct then begin
      WizardForm.FinishedLabel.Caption := ActionLabel + #13#10#13#10 + WizardForm.FinishedLabel.Caption;
    end;
  end else begin
    HeaderTitle.Caption := WizardForm.PageNameLabel.Caption;
    HeaderDescription.Caption := WizardForm.PageDescriptionLabel.Caption;
  end;
  if DetectedProduct and ((Page = wpReady) or (Page = wpInstalling)) then begin
    HeaderTitle.Caption := CustomMessage('Maintenance');
    if Page = wpReady then HeaderDescription.Caption := CustomMessage('ReviewAction')
    else if not IsInstallAction then HeaderDescription.Caption := CustomMessage('Removing');
  end;
  ArrangeWizard(WizardForm);
  WizardForm.OnResize := @ResizeWizard;
end;

procedure InitializeWizard;
var Scale: Cardinal; Width: Integer; Choice, SavedChoice: String;
begin
  TextFactor := 100;
  if RegQueryDWordValue(HKCU, 'Software\Microsoft\Accessibility', 'TextScaleFactor', Scale)
    and (Scale >= 100) and (Scale <= 225) then TextFactor := Scale;
  WizardForm.Font.Size := MulDiv(WizardForm.Font.Size, TextFactor, 100);
  WizardForm.Color := clWindow;
  CreateMaintenancePage;
  DesktopChoice := TNewCheckBox.Create(WizardForm); DesktopChoice.Parent := WizardForm.ReadyPage;
  DesktopChoice.Font.Assign(WizardForm.Font); DesktopChoice.Caption := CustomMessage('DesktopShortcut');
  DesktopChoice.Color := WizardForm.Color;
  { TNewCheckBox does not expose WordWrap; use the native BS_MULTILINE style. }
  SetWindowLongW(DesktopChoice.Handle, -16, GetWindowLongW(DesktopChoice.Handle, -16) or $2000);
  DesktopChoice.Checked := RegQueryStringValue(RegistryRoot, InstallKey, 'DesktopShortcut', SavedChoice)
    and (SavedChoice = '1');
  if GetIniString('Transaction', 'DesktopProtocol', '', AddBackslash(WizardForm.DirEdit.Text) + '.setup\transaction.ini') = '1' then
    DesktopChoice.Checked := GetIniString('Transaction', 'DesktopChoice', '', AddBackslash(WizardForm.DirEdit.Text) + '.setup\transaction.ini') = '1';
  Choice := Lowercase(ExpandConstant('{param:DESKTOPSHORTCUT|keep}'));
  if Choice = 'yes' then DesktopChoice.Checked := True
  else if Choice = 'no' then DesktopChoice.Checked := False
  else if Choice <> 'keep' then RaiseException('Invalid /DESKTOPSHORTCUT value.');
  HeaderTitle := TNewStaticText.Create(WizardForm); HeaderTitle.Parent := WizardForm;
  HeaderTitle.Font.Assign(WizardForm.Font); HeaderTitle.Font.Style := [fsBold];
  HeaderTitle.Color := WizardForm.Color;
  HeaderDescription := TNewStaticText.Create(WizardForm); HeaderDescription.Parent := WizardForm;
  HeaderDescription.Font.Assign(WizardForm.Font);
  HeaderDescription.Color := WizardForm.Color;
  MeasureText := TNewStaticText.Create(WizardForm); MeasureText.Parent := WizardForm;
  MeasureText.Font.Assign(WizardForm.Font); MeasureText.Visible := False;
  WizardForm.FinishedLabel.Font.Assign(WizardForm.Font);
  WizardForm.ReadyMemo.Color := WizardForm.Color;
  WizardForm.ReadyMemo.BorderStyle := bsNone;
  WizardForm.InnerPage.Color := WizardForm.Color;
  WizardForm.SelectDirPage.Color := WizardForm.Color;
  WizardForm.ReadyPage.Color := WizardForm.Color;
  WizardForm.InstallingPage.Color := WizardForm.Color;
  WizardForm.FinishedPage.Color := WizardForm.Color;
  WizardForm.Bevel1.Visible := False;
  WizardForm.BorderStyle := bsSizeable;
  WizardForm.Constraints.MaxWidth := 0; WizardForm.Constraints.MaxHeight := 0;
  WizardForm.Constraints.MinWidth := 0; WizardForm.Constraints.MinHeight := 0;
  WizardForm.WizardSmallBitmapImage.Visible := False;
  WizardForm.WizardBitmapImage.Visible := False; WizardForm.WizardBitmapImage2.Visible := False;
  WizardForm.SelectDirBitmapImage.Visible := False;
  LayingOut := True;
  Width := MulDiv(ScaleX(440), TextFactor, 100);
  if Width > GetSystemMetrics(16) then Width := GetSystemMetrics(16);
  WizardForm.Width := Width;
  LayingOut := False;
end;
