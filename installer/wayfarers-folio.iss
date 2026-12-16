; The Wayfarer's Folio installer (Inno Setup 6). Built by tools\package.ps1, which
; passes AppVersion, Stage (the folder of files to install) and Icon.
;
; A per-user install: no administrator rights. The program goes to
; %LOCALAPPDATA%\Programs\Wayfarers Folio; configuration, log and the folio
; folder (characters, notes, journals) live in %APPDATA%\Wayfarers Folio, which installing, updating and uninstalling never touch.

#define AppName "The Wayfarer's Folio"
; For Pascal strings.
#define AppNameCode "The Wayfarer''s Folio"
#define Folder "Wayfarers Folio"
#define ExeName "wayfarers-folio.exe"
#define HostClass "WayfarersFolioHost"
#define Mutex "Local\WayfarersFolio"

[Setup]
AppId={{D3A4F2C9-8B61-4E07-A5D2-19C6E0F7B342}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=bVan!
AppPublisherURL=https://github.com/bVan566/wayfarers-folio
AppSupportURL=https://github.com/bVan566/wayfarers-folio/issues
AppUpdatesURL=https://github.com/bVan566/wayfarers-folio/releases
AppCopyright=Copyright (c) 2026 bVan!
VersionInfoVersion={#AppVersion}
VersionInfoDescription={#AppName} Setup
PrivilegesRequired=lowest
DefaultDirName={autopf}\{#Folder}
DisableProgramGroupPage=yes
DisableDirPage=auto
UninstallDisplayName={#AppName}
UninstallDisplayIcon={app}\{#ExeName}
SetupIconFile={#Icon}
OutputBaseFilename=wayfarers-folio-{#AppVersion}-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000

[Tasks]
Name: "startup"; Description: "Start {#AppName} when I sign in to Windows (you can change this later from its tray icon)"; Flags: unchecked dontinheritcheck
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "{#Stage}\{#ExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\made-with-slint.svg"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#ExeName}"; Comment: "Companion for World of Warcraft Forever characters"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#ExeName}"; Tasks: desktopicon

[Registry]
; The same entry the tray's "Start with Windows" writes and reads.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "{#AppName}"; ValueData: """{app}\{#ExeName}"" --background"; Tasks: startup
; Removed on uninstall however it was turned on.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "{#AppName}"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"; ValueType: none; ValueName: "{#AppName}"; Flags: uninsdeletevalue

[Run]
Filename: "{app}\{#ExeName}"; Description: "Open {#AppName} now"; Flags: nowait postinstall skipifsilent
; A silent update starts it again if it was running.
Filename: "{app}\{#ExeName}"; Parameters: "--background"; Flags: nowait skipifnotsilent; Check: WasRunning

[Code]
var
  Running: Boolean;

{ Asks a running copy to exit as its tray's Exit does, so it saves first, and
  waits for it to finish. }
function CloseApp(): Boolean;
var
  Wnd: HWND;
  I: Integer;
begin
  Wnd := FindWindowByClassName('{#HostClass}');
  if Wnd <> 0 then begin
    Running := True;
    PostMessage(Wnd, 16 { WM_CLOSE }, 0, 0);
  end;
  I := 0;
  while CheckForMutexes('{#Mutex}') and (I < 100) do begin
    Sleep(100);
    I := I + 1;
  end;
  Result := not CheckForMutexes('{#Mutex}');
end;

function WasRunning(): Boolean;
begin
  Result := Running;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  if CloseApp() then
    Result := ''
  else
    Result := '{#AppNameCode} is still running. Exit it from its tray icon, then try again.';
end;

function InitializeUninstall(): Boolean;
begin
  Result := CloseApp();
  if not Result then
    MsgBox('{#AppNameCode} is still running. Exit it from its tray icon, then try again.', mbError, MB_OK);
end;
