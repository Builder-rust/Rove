; Inno Setup 7, Windows x64, current user. SourceDir is this script's directory.
#define AppVersion "0.1.0-beta.1"
#define ExeName "rove-desktop.exe"
#define Base "..\"
#define PS "WindowsPowerShell\v1.0\powershell.exe"

[Setup]
AppId={{821865AA-3AAF-403A-821A-3DED591420C5}
AppName=Rove
AppVersion={#AppVersion}
AppVerName=Rove {#AppVersion} developer preview
AppPublisher=Rove Contributors
AppCopyright=Copyright (c) 2026 Rove contributors
VersionInfoVersion=0.1.0.1
VersionInfoTextVersion={#AppVersion}
VersionInfoProductTextVersion={#AppVersion}
VersionInfoDescription=Rove installer for Windows x64
VersionInfoCompany=Rove Contributors
VersionInfoProductName=Rove
VersionInfoOriginalFileName=RoveSetup-x64.exe
DefaultDirName={localappdata}\Programs\Rove
DisableDirPage=no
DisableProgramGroupPage=yes
DisableWelcomePage=no
SetupArchitecture=x64
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
PrivilegesRequired=lowest
UninstallDisplayName=Rove
UninstallDisplayIcon={app}\Rove.ico
UninstallFilesDir={app}
ChangesAssociations=yes
RestartApplications=no
CloseApplications=no
OutputDir={#Base}dist
OutputBaseFilename=RoveSetup-x64
WizardStyle=modern dynamic windows11
WizardImageFile={#Base}assets\Setup.png
WizardSmallImageFile={#Base}assets\Rove.png
SetupIconFile={#Base}assets\Rove.ico
Compression=lzma2/normal
SolidCompression=yes
AllowCancelDuringInstall=yes
UsePreviousTasks=yes

[Messages]
WelcomeLabel1=Install Rove
WelcomeLabel2=Create, browse and extract archives on this PC with Rove {#AppVersion}.%n%nRove is free and open source. It runs offline and does not start any background service.%n%nThis developer preview is unsigned. Install only if you trust its source.
SelectTasksLabel2=Choose how Rove appears in Windows. Your existing default apps stay the same.
FinishedHeadingLabel=Rove is ready
FinishedLabel=Launch Rove from Start or open rove.exe in a terminal. You can change Explorer options by running this installer again.

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Shortcuts"; Flags: unchecked
Name: "associations"; Description: "List Rove under Open with for supported archives"; GroupDescription: "File Explorer"; Flags: unchecked
Name: "classic"; Description: "Add a Rove submenu to the classic menu (Show more options on Windows 11)"; GroupDescription: "File Explorer"; Flags: unchecked
#ifdef ModernEnabled
Name: "modern"; Description: "Add Rove to the Windows 11 menu using the signed shell package"; GroupDescription: "File Explorer"; Flags: unchecked; MinVersion: 10.0.22000
#endif

[Files]
Source: "{#Base}target\release\{#ExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Base}target\release\rove.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Base}assets\Rove.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Base}LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Base}README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "INSTALL.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Base}RELEASES.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Base}benchmarks\BENCHMARKS.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Base}SECURITY.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Base}THIRD_PARTY_NOTICES.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Base}docs\dependencies\sbom.cdx.json"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Base}docs\dependencies\rustsec.json"; DestDir: "{app}"; Flags: ignoreversion
Source: "InnoSetup-LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Base}target\release\rove-build.json"; DestDir: "{app}"; Flags: ignoreversion
#ifdef ModernEnabled
Source: "{#Base}target\modern\RoveShell.dll"; DestDir: "{app}"; Flags: ignoreversion; Tasks: modern
Source: "{#Base}target\modern\Rove.png"; DestDir: "{app}"; Flags: ignoreversion; Tasks: modern
Source: "{#Base}target\modern\RoveShell.msix"; DestDir: "{app}"; Flags: ignoreversion; Tasks: modern
Source: "{#Base}target\modern\Manage-RoveShell.ps1"; DestDir: "{app}"; Flags: ignoreversion; Tasks: modern
Source: "{#Base}target\modern\README.md"; DestName: "Shell-README.md"; DestDir: "{app}"; Flags: ignoreversion; Tasks: modern
Source: "{#Base}target\modern\THIRD_PARTY_NOTICES.md"; DestName: "Shell-THIRD_PARTY_NOTICES.md"; DestDir: "{app}"; Flags: ignoreversion; Tasks: modern
Source: "{#Base}target\modern\sbom.cdx.json"; DestName: "Shell-sbom.cdx.json"; DestDir: "{app}"; Flags: ignoreversion; Tasks: modern
#endif

[InstallDelete]
Type: files; Name: "{userdesktop}\Rove.lnk"; Tasks: not desktopicon; Check: PreviousDesktopIcon

[Icons]
Name: "{userprograms}\Rove"; Filename: "{app}\{#ExeName}"; WorkingDir: "{app}"; IconFilename: "{app}\Rove.ico"; Comment: "Browse, compress and extract archives"
Name: "{userdesktop}\Rove"; Filename: "{app}\{#ExeName}"; WorkingDir: "{app}"; IconFilename: "{app}\Rove.ico"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Rove"; Flags: uninsdeletekeyifempty
; Evaluate all previous-install checks before recording this installation.
#include "..\windows-integration\classic.iss"
Root: HKCU; Subkey: "Software\Rove\Installer"; ValueType: string; ValueName: "Path"; ValueData: "{app}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Rove\Installer"; ValueType: dword; ValueName: "Desktop"; ValueData: "1"; Tasks: desktopicon
Root: HKCU; Subkey: "Software\Rove\Installer"; ValueType: none; ValueName: "Desktop"; Flags: deletevalue; Tasks: not desktopicon

[Run]
Filename: "{app}\{#ExeName}"; Description: "Launch Rove"; Flags: nowait postinstall skipifsilent

[Code]
function PreviousRoveInstall: Boolean;
var OldPath: String;
begin
  Result := RegQueryStringValue(HKCU, 'Software\Rove\Installer', 'Path', OldPath)
    and (CompareText(OldPath, ExpandConstant('{app}')) = 0);
end;

function PreviousDesktopIcon: Boolean;
begin
  Result := PreviousRoveInstall and RegValueExists(HKCU, 'Software\Rove\Installer', 'Desktop');
end;

function ManageShell(const Action: String): Boolean;
var ResultCode: Integer;
begin
  Result := Exec(ExpandConstant('{sys}\{#PS}'),
    '-NoProfile -NonInteractive -File "' + ExpandConstant('{app}\Manage-RoveShell.ps1') +
    '" -Action ' + Action, ExpandConstant('{app}'), SW_HIDE, ewWaitUntilTerminated, ResultCode)
    and (ResultCode = 0);
  if not Result then Log('Rove Explorer action failed (' + Action + '), code ' + IntToStr(ResultCode));
end;

function HasModernRegistration: Boolean;
begin
  Result := RegValueExists(HKCU, 'Software\Rove\Installer', 'Modern');
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Found: TFindRec;
  OldPath: String;
begin
  Result := '';
  if WizardIsTaskSelected('desktopicon') and not PreviousDesktopIcon and
     FileExists(ExpandConstant('{userdesktop}\Rove.lnk')) then
  begin
    Result := 'A different Rove desktop shortcut already exists. Deselect the desktop shortcut or rename the existing shortcut.';
    exit;
  end;
  if RegQueryStringValue(HKCU, 'Software\Rove\Installer', 'Path', OldPath) and not PreviousRoveInstall then
  begin
    Result := 'An existing Rove installation uses a different folder. Reuse that location or uninstall it first.';
    exit;
  end;
  if PreviousRoveInstall then
  begin
    if HasModernRegistration then
    begin
      if not ManageShell('Unregister') then
      begin
        Result := 'Could not unregister the previous Windows 11 menu. Close Explorer windows and try again.';
        exit;
      end;
      RegDeleteValue(HKCU, 'Software\Rove\Installer', 'Modern');
    end;
    exit;
  end;
  if FileExists(ExpandConstant('{userprograms}\Rove.lnk')) or
     RegKeyExists(HKCU, 'Software\Classes\Rove.Archive') or
     RegKeyExists(HKCU, 'Software\Classes\Rove.FileCommands') or
     RegKeyExists(HKCU, 'Software\Classes\Rove.FolderCommands') or
     RegKeyExists(HKCU, 'Software\Classes\*\shell\Rove') or
     RegKeyExists(HKCU, 'Software\Classes\*\shell\Rove.ExtractHere') or
     RegKeyExists(HKCU, 'Software\Classes\*\shell\Rove.ExtractFiles') or
     RegKeyExists(HKCU, 'Software\Classes\Directory\shell\Rove') or
     RegValueExists(HKCU, 'Software\RegisteredApplications', 'Rove') then
  begin
    Result := 'A different Rove registration already exists. Remove it with its original installer before continuing.';
    exit;
  end;
  if FindFirst(ExpandConstant('{app}\*'), Found) then
  begin
    try
      repeat
        if (Found.Name <> '.') and (Found.Name <> '..') then
        begin
          Result := 'Choose an empty folder for Rove. This one contains other files.';
          break;
        end;
      until not FindNext(Found);
    finally
      FindClose(Found);
    end;
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep <> ssPostInstall then exit;
#ifdef ModernEnabled
  if WizardIsTaskSelected('modern') then
  begin
    if ManageShell('Register') then
      RegWriteDWordValue(HKCU, 'Software\Rove\Installer', 'Modern', 1)
    else
      SuppressibleMsgBox('Rove was installed, but Windows could not register the modern menu. Use the classic menu or check the signed package and system policy.', mbError, MB_OK, IDOK);
  end;
#endif
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if (CurUninstallStep = usUninstall) and HasModernRegistration then
    if not ManageShell('Unregister') then
      RaiseException('Windows could not remove the Rove shell registration. Close Explorer windows and try uninstalling again.');
end;
