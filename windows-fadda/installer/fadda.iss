; Fadda installer. Default inputs match the Windows x64 MSVC CI job.
; See RELEASE.md for the unsigned QA and externally signed modes.
#ifndef FaddaVersion
  #define FaddaVersion "2.0.0"
#endif
#ifndef FaddaSourceExe
  #define FaddaSourceExe "..\target\release\fadda.exe"
#endif
#ifndef FaddaArchitecture
  #define FaddaArchitecture "x64os"
#endif

[Setup]
; Keep the original AppName, which is also the implicit AppId.
AppName=Fadda (فضّي)
AppVersion={#FaddaVersion}
VersionInfoVersion={#FaddaVersion}
DefaultDirName=G:\Fadda
DefaultGroupName=Fadda
DisableDirPage=no
AllowNetworkDrive=no
AllowUNCPath=no
Compression=lzma2
SolidCompression=yes
PrivilegesRequired=lowest
ArchitecturesAllowed={#FaddaArchitecture}
ArchitecturesInstallIn64BitMode={#FaddaArchitecture}
#ifdef FaddaRelease
OutputBaseFilename=Fadda-Setup-{#FaddaVersion}-{#FaddaArchitecture}
SignTool=FaddaReleaseSign
SignedUninstaller=yes
#else
OutputBaseFilename=Fadda-Setup-{#FaddaVersion}-{#FaddaArchitecture}-UNSIGNED
#ifdef FaddaHostedInternalQA
VersionInfoDescription=Fadda Setup (Internal QA)
#endif
#endif

[Languages]
Name: "ar"; MessagesFile: "compiler:Languages\Arabic.isl"
Name: "default"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
ar.FaddaInvalidDestination=اختر قرصًا محليًا قابلًا للكتابة غير القرص (C:) لتثبيت فضّي.
default.FaddaInvalidDestination=Choose a writable local drive other than C: for Fadda.
ar.FaddaUnavailableDestination=القرص المحدد غير متاح. اختر قرصًا محليًا موجودًا غير القرص (C:).
default.FaddaUnavailableDestination=That drive is not available. Choose an existing local drive other than C:.

[Files]
#ifdef FaddaRelease
Source: "{#FaddaSourceExe}"; DestDir: "{app}"; DestName: "fadda.exe"; Flags: ignoreversion signcheck
#else
Source: "{#FaddaSourceExe}"; DestDir: "{app}"; DestName: "fadda.exe"; Flags: ignoreversion
#endif

[Icons]
Name: "{group}\فضّي — نضّف جهازك بأمان"; Filename: "{app}\fadda.exe"
Name: "{userdesktop}\فضّي"; Filename: "{app}\fadda.exe"

[Code]
function DestinationError(const Destination: String): String;
var
  Drive: String;
begin
  Result := '';
  Drive := Uppercase(ExtractFileDrive(Destination));
  if (Length(Drive) <> 2) or (Drive = 'C:') then
    Result := CustomMessage('FaddaInvalidDestination')
  else if not DirExists(Drive + '\') then
    Result := CustomMessage('FaddaUnavailableDestination');
end;

function NextButtonClick(CurPageID: Integer): Boolean;
var
  ErrorText: String;
begin
  Result := True;
  if CurPageID = wpSelectDir then
  begin
    ErrorText := DestinationError(WizardDirValue);
    if ErrorText <> '' then
    begin
      Log(ErrorText);
      if not WizardSilent then
        MsgBox(ErrorText, mbError, MB_OK);
      Result := False;
    end;
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := DestinationError(WizardDirValue);
end;
