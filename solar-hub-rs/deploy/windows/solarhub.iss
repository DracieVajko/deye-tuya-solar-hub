; Solar Hub for Windows - Inno Setup script (per-user, no Administrator).
;
; Build:  iscc /DAppVersion=1.0.12 /DPayloadDir=<folder with solarhub.exe> deploy\windows\solarhub.iss
; The release workflow does this for every tag (solarhub-v*).
;
; The installer runs the same install.ps1 as the zip, so the self-updater,
; the tray helper and the autostart entry behave the same either way:
;   program and data: %LOCALAPPDATA%\solarhub   settings: %APPDATA%\solarhub
; Uninstalling keeps settings (config.toml, .env) and data unless the user asks.

#define AppName "Solar Hub"
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#define AppPublisher "DracieVajko"
#define AppURL "https://github.com/DracieVajko/deye-tuya-solar-hub"
#define RsRoot SourcePath + "..\.."
#ifndef PayloadDir
  #define PayloadDir RsRoot + "\target\release"
#endif
#ifndef OutDir
  #define OutDir RsRoot + "\dist"
#endif

[Setup]
AppId={{4F7B2C1E-8D3A-4E6B-9C5F-1A2B3C4D5E6F}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL={#AppURL}
AppSupportURL={#AppURL}/issues
AppUpdatesURL={#AppURL}/releases
VersionInfoVersion={#AppVersion}
UninstallDisplayName={#AppName}
UninstallDisplayIcon={app}\solarhub-setup.ico
DefaultDirName={localappdata}\solarhub
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
LicenseFile={#RsRoot}\..\LICENSE
OutputDir={#OutDir}
OutputBaseFilename=SolarHub-{#AppVersion}-windows-x64-setup
SetupIconFile={#SourcePath}\solarhub.ico
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
MinVersion=10.0
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
CloseApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "slovak"; MessagesFile: "compiler:Languages\Slovak.isl"

[CustomMessages]
english.AutoStart=Start Solar Hub when I sign in (runs hidden in the tray)
slovak.AutoStart=Spustiť Solar Hub po prihlásení (beží skrytý na paneli úloh)
english.Startup=Startup:
slovak.Startup=Spúšťanie:
english.OpenHub=Open Solar Hub
slovak.OpenHub=Otvoriť Solar Hub
english.InstallFailed=Solar Hub setup script failed (code %1). See the log: %2
slovak.InstallFailed=Inštalačný skript Solar Hub zlyhal (kód %1). Pozrite log: %2
english.RemoveData=Also delete your Solar Hub settings and history?%n%nSettings: %1%nData: %2%n%nChoose No to keep them for a later install.
slovak.RemoveData=Vymazať aj nastavenia a históriu Solar Hub?%n%nNastavenia: %1%nDáta: %2%n%nZvoľte Nie, ak ich chcete ponechať pre neskoršiu inštaláciu.

[Tasks]
Name: "autostart"; Description: "{cm:AutoStart}"; GroupDescription: "{cm:Startup}"

[Files]
; Staged in {tmp}; install.ps1 copies them into {app} (as the zip install does).
Source: "{#PayloadDir}\solarhub.exe"; DestDir: "{tmp}\payload"; Flags: ignoreversion deleteafterinstall
Source: "{#RsRoot}\install.ps1"; DestDir: "{tmp}\payload"; Flags: ignoreversion deleteafterinstall
Source: "{#SourcePath}\solarhub-tray.ps1"; DestDir: "{tmp}\payload"; Flags: ignoreversion deleteafterinstall
Source: "{#SourcePath}\solarhub-open.vbs"; DestDir: "{tmp}\payload"; Flags: ignoreversion deleteafterinstall
Source: "{#SourcePath}\solarhub.ico"; DestDir: "{tmp}\payload"; Flags: ignoreversion deleteafterinstall
; Owned by the uninstaller.
Source: "{#SourcePath}\uninstall.ps1"; DestDir: "{app}"; DestName: "solarhub-uninstall.ps1"; Flags: ignoreversion
Source: "{#SourcePath}\solarhub.ico"; DestDir: "{app}"; DestName: "solarhub-setup.ico"; Flags: ignoreversion

[Run]
Filename: "{sys}\wscript.exe"; Parameters: """{app}\solarhub-open.vbs"""; Description: "{cm:OpenHub}"; Flags: postinstall nowait skipifsilent

[Code]
function PowerShellExe(): String;
begin
  Result := ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe');
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Params, LogFile: String;
  ResultCode: Integer;
begin
  if CurStep = ssPostInstall then
  begin
    LogFile := ExpandConstant('{tmp}\solarhub-install.log');
    Params := '-NoProfile -ExecutionPolicy Bypass -Command "& ''' +
      ExpandConstant('{tmp}\payload\install.ps1') + ''' -NoStart';
    if not WizardIsTaskSelected('autostart') then
      Params := Params + ' -NoAutostart';
    Params := Params + ' *> ''' + LogFile + '''; exit $LASTEXITCODE"';
    if not Exec(PowerShellExe(), Params, '', SW_HIDE, ewWaitUntilTerminated, ResultCode)
       or (ResultCode <> 0) then
    begin
      FileCopy(LogFile, ExpandConstant('{app}\solarhub-install.log'), False);
      SuppressibleMsgBox(FmtMessage(CustomMessage('InstallFailed'), [IntToStr(ResultCode),
        ExpandConstant('{app}\solarhub-install.log')]), mbError, MB_OK, IDOK);
    end;
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Params, CfgDir, DataDir: String;
  ResultCode: Integer;
begin
  if CurUninstallStep = usUninstall then
  begin
    CfgDir := ExpandConstant('{userappdata}\solarhub');
    DataDir := ExpandConstant('{app}');
    Params := '-NoProfile -ExecutionPolicy Bypass -File "' +
      ExpandConstant('{app}\solarhub-uninstall.ps1') + '" -InstallDir "' + DataDir + '"';
    if SuppressibleMsgBox(FmtMessage(CustomMessage('RemoveData'), [CfgDir, DataDir]),
         mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then
      Params := Params + ' -RemoveData';
    Exec(PowerShellExe(), Params, '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  end;
end;
