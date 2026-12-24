; MOONDROP Hub Desktop installer. Build it with installer\build-installer.ps1.
; Installs for the current user only, so it never needs administrator rights.

#ifndef AppVersion
  #error Run installer\build-installer.ps1, which passes AppVersion from Cargo.toml
#endif
#define AppName "MOONDROP Hub Desktop"
#define AppExe "moondrop-hub.exe"
; Must match APP_RUN_VALUE_NAME and format_autostart_command in src-gpui\src\autostart.rs.
#define RunKey "Software\Microsoft\Windows\CurrentVersion\Run"
#define RunValue "MOONDROPHubDesktop"

[Setup]
; Never change AppId: it is how upgrades find the existing install.
AppId={{34288D38-4137-4C10-B05D-D2DD0B2ECBD5}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppName}
VersionInfoVersion={#AppVersion}
DefaultDirName={localappdata}\Programs\MOONDROP Hub Desktop
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
; Closes a running copy, including one hidden in the tray, before replacing it.
CloseApplications=force
RestartApplications=no
UsePreviousTasks=no
SetupIconFile=..\src-gpui\assets\moondrop.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
OutputDir=..\src-gpui\target\installer
OutputBaseFilename=MOONDROP-Hub-Desktop-{#AppVersion}-Setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "zhhant"; MessagesFile: "languages\ChineseTraditional.isl"
Name: "zhhans"; MessagesFile: "languages\ChineseSimplified.isl"
Name: "ja"; MessagesFile: "compiler:Languages\Japanese.isl"

[CustomMessages]
en.StartWithWindows=Start with Windows (minimized to the tray)
zhhant.StartWithWindows=開機自動啟動（最小化至系統匣）
zhhans.StartWithWindows=开机自动启动（最小化至系统托盘）
ja.StartWithWindows=Windows 起動時に自動起動（最小化）

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "autostart"; Description: "{cm:StartWithWindows}"

[Files]
Source: "..\src-gpui\target\release\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
; The bundled fonts' licence has to travel with them.
Source: "..\src-gpui\assets\fonts\*-OFL.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "{#RunKey}"; ValueType: string; ValueName: "{#RunValue}"; ValueData: """{app}\{#AppExe}"" --minimized"; Tasks: autostart
Root: HKCU; Subkey: "{#RunKey}"; ValueType: none; ValueName: "{#RunValue}"; Flags: deletevalue; Tasks: not autostart

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
; An update started from inside the app (src-gpui\src\updater.rs) opens it again.
Filename: "{app}\{#AppExe}"; Flags: nowait; Check: ShouldRelaunch

[Code]
function ShouldRelaunch: Boolean;
begin
  Result := WizardSilent and (ExpandConstant('{param:RELAUNCH|0}') = '1');
end;

function IsUpgrade: Boolean;
begin
  Result := RegKeyExists(HKCU, ExpandConstant(
    'Software\Microsoft\Windows\CurrentVersion\Uninstall\{#emit SetupSetting("AppId")}_is1'));
end;

var
  TasksPrepared: Boolean;

{ Preselects tasks from how things are now rather than from an earlier install: the app can switch
  autostart itself, and an update must not bring back a desktop shortcut the user removed. The
  task list only exists once its page is reached, which also happens in silent installs. }
procedure CurPageChanged(CurPageID: Integer);
begin
  if (CurPageID <> wpSelectTasks) or TasksPrepared then
    Exit;
  TasksPrepared := True;
  if RegValueExists(HKCU, '{#RunKey}', '{#RunValue}') then
    WizardSelectTasks('autostart')
  else
    WizardSelectTasks('!autostart');
  if IsUpgrade and not FileExists(ExpandConstant('{autodesktop}\{#AppName}.lnk')) then
    WizardSelectTasks('!desktopicon');
end;

{ The app may be running hidden in the tray. Windows keeps its exe locked for a moment after it
  stops, so wait until the file can be written; otherwise it would be left behind. }
procedure StopApp;
var
  ExitCode, Attempt: Integer;
  Stream: TFileStream;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/f /im {#AppExe}', '', SW_HIDE,
    ewWaitUntilTerminated, ExitCode);
  for Attempt := 1 to 50 do
    try
      Stream := TFileStream.Create(ExpandConstant('{app}\{#AppExe}'), fmOpenReadWrite);
      Stream.Free;
      Exit;
    except
      Sleep(100);
    end;
end;

{ Presets and settings in %APPDATA%\com.moondroplab.hub are kept on purpose. }
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Command: String;
begin
  if CurUninstallStep = usUninstall then
    StopApp;
  if (CurUninstallStep = usPostUninstall)
    and RegQueryStringValue(HKCU, '{#RunKey}', '{#RunValue}', Command)
    and (Pos(Lowercase(ExpandConstant('{app}\{#AppExe}')), Lowercase(Command)) > 0) then
    RegDeleteValue(HKCU, '{#RunKey}', '{#RunValue}');
end;
