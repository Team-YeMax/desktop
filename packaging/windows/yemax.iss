; YeMax Desktop - Inno Setup script (Inno Setup 6.3+, tested with 6.5)
;
; Recommended: run packaging\windows\build-installer.ps1 which sets the
; YEMAX_* environment variables below.
;
; Manual build (from packaging\windows):
;   set YEMAX_VERSION=0.1.0
;   set YEMAX_BUILD_DIR=..\..\target\release
;   set YEMAX_DIST_DIR=..\..\dist
;   set YEMAX_WEBVIEW2_BOOTSTRAPPER=redist\MicrosoftEdgeWebview2Setup.exe  (optional)
;   "C:\Program Files (x86)\Inno Setup 6\ISCC.exe" yemax.iss

#ifndef AppName
  #define AppName "YeMax"
#endif

#define EnvVersion GetEnv("YEMAX_VERSION")
#if EnvVersion == ""
  #define AppVersion "0.1.0"
#else
  #define AppVersion EnvVersion
#endif

#define EnvBuildDir GetEnv("YEMAX_BUILD_DIR")
#if EnvBuildDir == ""
  #define BuildDir "..\..\target\release"
#else
  #define BuildDir EnvBuildDir
#endif

#define EnvDistDir GetEnv("YEMAX_DIST_DIR")
#if EnvDistDir == ""
  #define OutDir "..\..\dist"
#else
  #define OutDir EnvDistDir
#endif

#define EnvWv2 GetEnv("YEMAX_WEBVIEW2_BOOTSTRAPPER")
#if EnvWv2 != ""
  #define HaveWv2Bootstrapper
#endif

[Setup]
; Stable application ID: must never change between versions.
AppId={{9C3D4A8E-6F2B-4E1A-9B7C-2D5F8A1E3C40}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=YeMax
AppPublisherURL=https://web.max.ru
AppSupportURL=https://web.max.ru
VersionInfoVersion={#AppVersion}
VersionInfoTextVersion={#AppVersion}
VersionInfoProductVersion={#AppVersion}
VersionInfoProductName={#AppName}
VersionInfoDescription=YeMax Desktop Setup
VersionInfoCompany=YeMax
DefaultDirName={autopf}\YeMax
DefaultGroupName=YeMax
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog commandline
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutDir}
OutputBaseFilename=YeMax-{#AppVersion}-windows-x64-setup
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\yemax.exe
UninstallDisplayName={#AppName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ShowLanguageDialog=auto

[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#BuildDir}\yemax.exe"; DestDir: "{app}"; Flags: ignoreversion
#if EnvWv2 != ""
Source: "{#EnvWv2}"; DestDir: "{tmp}"; DestName: "MicrosoftEdgeWebview2Setup.exe"; Flags: dontcopy
#endif

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\yemax.exe"; IconFilename: "{app}\yemax.exe"
Name: "{group}\{cm:UninstallProgram,{#AppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\yemax.exe"; IconFilename: "{app}\yemax.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\yemax.exe"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent

[Code]
const
  WebView2ClientKey = 'Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';

function IsWebView2RuntimeInstalled: Boolean;
var
  Version: String;
begin
  Result := False;
  if RegQueryStringValue(HKCU, 'Software\' + WebView2ClientKey, 'pv', Version) then
    if (Version <> '') and (Version <> '0.0.0.0') then
      Result := True;
  if not Result then
    if RegQueryStringValue(HKLM32, 'SOFTWARE\' + WebView2ClientKey, 'pv', Version) then
      if (Version <> '') and (Version <> '0.0.0.0') then
        Result := True;
  if not Result then
    if RegQueryStringValue(HKLM64, 'SOFTWARE\WOW6432Node\' + WebView2ClientKey, 'pv', Version) then
      if (Version <> '') and (Version <> '0.0.0.0') then
        Result := True;
  if not Result then
    if RegQueryStringValue(HKLM64, 'SOFTWARE\' + WebView2ClientKey, 'pv', Version) then
      if (Version <> '') and (Version <> '0.0.0.0') then
        Result := True;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ResultCode: Integer;
begin
  Result := '';
  if IsWebView2RuntimeInstalled then
    Exit;

#ifdef HaveWv2Bootstrapper
  ExtractTemporaryFile('MicrosoftEdgeWebview2Setup.exe');
  if not Exec(ExpandConstant('{tmp}\MicrosoftEdgeWebview2Setup.exe'), '/silent /install', '', SW_HIDE, ewWaitUntilTerminated, ResultCode) then
  begin
    Result := 'Не удалось запустить установщик Microsoft Edge WebView2 Runtime (код ошибки: ' + IntToStr(ResultCode) + ').' + #13#10 +
              'Установите WebView2 Runtime вручную: https://developer.microsoft.com/microsoft-edge/webview2/';
    Exit;
  end;
  if not IsWebView2RuntimeInstalled then
  begin
    Result := 'Не удалось установить Microsoft Edge WebView2 Runtime (код: ' + IntToStr(ResultCode) + ').' + #13#10 +
              'Установите его вручную: https://developer.microsoft.com/microsoft-edge/webview2/';
    Exit;
  end;
#else
  ShellExec('open', 'https://go.microsoft.com/fwlink/p/?LinkId=2124703', '', '', SW_SHOWNORMAL, ewNoWait, ResultCode);
  Result := 'Для работы YeMax требуется Microsoft Edge WebView2 Runtime.' + #13#10 +
            'Открыта страница загрузки. Установите WebView2 Runtime и запустите установщик снова.';
#endif
end;
