; Fadda installer. Default inputs match the Windows x64 MSVC CI job.
; See RELEASE.md for the unsigned QA and externally signed modes.
#ifndef FaddaVersion
  #define FaddaVersion "2.0.0"
#endif
#if VER < EncodeVer(6,7,1)
  #error Inno Setup 6.7.1 or later is required for this hash-verified package.
#endif
; Registry notice stage must be prepared and verified by scripts/native_notice_stage.ps1.
; The compiler verifies actual source bytes during packaging, not just a pre-check.
#ifndef FaddaNoticeRoot
  #error Required FaddaNoticeRoot from a verified native notice stage is missing.
#endif
#ifndef FaddaBuildReceipt
  #error Required FaddaBuildReceipt from a verified native notice stage is missing.
#endif
#ifndef FaddaBuildReceiptSHA256
  #error Required FaddaBuildReceiptSHA256 is missing.
#endif
#if GetSHA256OfFile(FaddaBuildReceipt) != FaddaBuildReceiptSHA256
  #error Fadda build receipt SHA-256 mismatch.
#endif
#if ReadIni(FaddaBuildReceipt, "Build", "Schema", "") != "fadda-native-notice-stage-v1"
  #error Unsupported Fadda native build receipt.
#endif
#if ReadIni(FaddaBuildReceipt, "Build", "Target", "") != "x86_64-pc-windows-msvc"
  #error Fadda notice inventory is pinned to native x64 MSVC.
#endif
#if ReadIni(FaddaBuildReceipt, "Build", "LockSHA256", "") != "bfc0a214ce87156b8ed62822be1bb2c0140c389a9e68f39f3e4e1e083f9ca7e7"
  #error Fadda Cargo.lock notice pin mismatch.
#endif
#define FaddaVerifiedBuildSHA256 ReadIni(FaddaBuildReceipt, "Build", "NativeSHA256", "")
#define FaddaVerifiedIndexSHA256 ReadIni(FaddaBuildReceipt, "Build", "NoticeIndexSHA256", "")
#ifdef FaddaRelease
  #ifndef FaddaSourceExe
    #error An explicitly signed payload copy is required in release mode.
  #endif
  #ifndef FaddaSignedPayloadSHA256
    #error The verified final signed payload SHA-256 is required in release mode.
  #endif
  #define FaddaVerifiedPayloadSHA256 FaddaSignedPayloadSHA256
#else
  #define FaddaVerifiedPayloadSHA256 FaddaVerifiedBuildSHA256
  #ifndef FaddaSourceExe
    #define FaddaSourceExe FaddaNoticeRoot + "\fadda.exe"
  #endif
#endif
#ifndef FaddaArchitecture
  #define FaddaArchitecture "x64os"
#endif
#if FaddaArchitecture != "x64os"
  #error The verified registry notice inventory is x64os only; review another build separately.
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
Source: "{#FaddaSourceExe}"; DestDir: "{app}"; DestName: "fadda.exe"; Flags: ignoreversion signcheck; Hash: "{#FaddaVerifiedPayloadSHA256}"
#else
Source: "{#FaddaSourceExe}"; DestDir: "{app}"; DestName: "fadda.exe"; Flags: ignoreversion; Hash: "{#FaddaVerifiedPayloadSHA256}"
#endif
Source: "{#FaddaNoticeRoot}\THIRD_PARTY_NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion; Hash: "{#FaddaVerifiedIndexSHA256}"
Source: "{#FaddaNoticeRoot}\licenses\proc-macro2-1.0.107\LICENSE-APACHE"; DestDir: "{app}\licenses\proc-macro2-1.0.107"; Flags: ignoreversion; Hash: "62c7a1e35f56406896d7aa7ca52d0cc0d272ac022b5d2796e7d6905db8a3636a"
Source: "{#FaddaNoticeRoot}\licenses\proc-macro2-1.0.107\LICENSE-MIT"; DestDir: "{app}\licenses\proc-macro2-1.0.107"; Flags: ignoreversion; Hash: "23f18e03dc49df91622fe2a76176497404e46ced8a715d9d2b67a7446571cca3"
Source: "{#FaddaNoticeRoot}\licenses\quote-1.0.47\LICENSE-APACHE"; DestDir: "{app}\licenses\quote-1.0.47"; Flags: ignoreversion; Hash: "62c7a1e35f56406896d7aa7ca52d0cc0d272ac022b5d2796e7d6905db8a3636a"
Source: "{#FaddaNoticeRoot}\licenses\quote-1.0.47\LICENSE-MIT"; DestDir: "{app}\licenses\quote-1.0.47"; Flags: ignoreversion; Hash: "23f18e03dc49df91622fe2a76176497404e46ced8a715d9d2b67a7446571cca3"
Source: "{#FaddaNoticeRoot}\licenses\syn-2.0.119\LICENSE-APACHE"; DestDir: "{app}\licenses\syn-2.0.119"; Flags: ignoreversion; Hash: "62c7a1e35f56406896d7aa7ca52d0cc0d272ac022b5d2796e7d6905db8a3636a"
Source: "{#FaddaNoticeRoot}\licenses\syn-2.0.119\LICENSE-MIT"; DestDir: "{app}\licenses\syn-2.0.119"; Flags: ignoreversion; Hash: "23f18e03dc49df91622fe2a76176497404e46ced8a715d9d2b67a7446571cca3"
Source: "{#FaddaNoticeRoot}\licenses\unicode-ident-1.0.27\LICENSE-APACHE"; DestDir: "{app}\licenses\unicode-ident-1.0.27"; Flags: ignoreversion; Hash: "62c7a1e35f56406896d7aa7ca52d0cc0d272ac022b5d2796e7d6905db8a3636a"
Source: "{#FaddaNoticeRoot}\licenses\unicode-ident-1.0.27\LICENSE-MIT"; DestDir: "{app}\licenses\unicode-ident-1.0.27"; Flags: ignoreversion; Hash: "23f18e03dc49df91622fe2a76176497404e46ced8a715d9d2b67a7446571cca3"
Source: "{#FaddaNoticeRoot}\licenses\unicode-ident-1.0.27\LICENSE-UNICODE"; DestDir: "{app}\licenses\unicode-ident-1.0.27"; Flags: ignoreversion; Hash: "f7db81051789b729fea528a63ec4c938fdcb93d9d61d97dc8cc2e9df6d47f2a1"
Source: "{#FaddaNoticeRoot}\licenses\windows-0.58.0\license-apache-2.0"; DestDir: "{app}\licenses\windows-0.58.0"; Flags: ignoreversion; Hash: "c16f8dcf1a368b83be78d826ea23de4079fe1b4469a0ab9ee20563f37ff3d44b"
Source: "{#FaddaNoticeRoot}\licenses\windows-0.58.0\license-mit"; DestDir: "{app}\licenses\windows-0.58.0"; Flags: ignoreversion; Hash: "c2cfccb812fe482101a8f04597dfc5a9991a6b2748266c47ac91b6a5aae15383"
Source: "{#FaddaNoticeRoot}\licenses\windows-core-0.58.0\license-apache-2.0"; DestDir: "{app}\licenses\windows-core-0.58.0"; Flags: ignoreversion; Hash: "c16f8dcf1a368b83be78d826ea23de4079fe1b4469a0ab9ee20563f37ff3d44b"
Source: "{#FaddaNoticeRoot}\licenses\windows-core-0.58.0\license-mit"; DestDir: "{app}\licenses\windows-core-0.58.0"; Flags: ignoreversion; Hash: "c2cfccb812fe482101a8f04597dfc5a9991a6b2748266c47ac91b6a5aae15383"
Source: "{#FaddaNoticeRoot}\licenses\windows-implement-0.58.0\license-apache-2.0"; DestDir: "{app}\licenses\windows-implement-0.58.0"; Flags: ignoreversion; Hash: "c16f8dcf1a368b83be78d826ea23de4079fe1b4469a0ab9ee20563f37ff3d44b"
Source: "{#FaddaNoticeRoot}\licenses\windows-implement-0.58.0\license-mit"; DestDir: "{app}\licenses\windows-implement-0.58.0"; Flags: ignoreversion; Hash: "c2cfccb812fe482101a8f04597dfc5a9991a6b2748266c47ac91b6a5aae15383"
Source: "{#FaddaNoticeRoot}\licenses\windows-interface-0.58.0\license-apache-2.0"; DestDir: "{app}\licenses\windows-interface-0.58.0"; Flags: ignoreversion; Hash: "c16f8dcf1a368b83be78d826ea23de4079fe1b4469a0ab9ee20563f37ff3d44b"
Source: "{#FaddaNoticeRoot}\licenses\windows-interface-0.58.0\license-mit"; DestDir: "{app}\licenses\windows-interface-0.58.0"; Flags: ignoreversion; Hash: "c2cfccb812fe482101a8f04597dfc5a9991a6b2748266c47ac91b6a5aae15383"
Source: "{#FaddaNoticeRoot}\licenses\windows-result-0.2.0\license-apache-2.0"; DestDir: "{app}\licenses\windows-result-0.2.0"; Flags: ignoreversion; Hash: "c16f8dcf1a368b83be78d826ea23de4079fe1b4469a0ab9ee20563f37ff3d44b"
Source: "{#FaddaNoticeRoot}\licenses\windows-result-0.2.0\license-mit"; DestDir: "{app}\licenses\windows-result-0.2.0"; Flags: ignoreversion; Hash: "c2cfccb812fe482101a8f04597dfc5a9991a6b2748266c47ac91b6a5aae15383"
Source: "{#FaddaNoticeRoot}\licenses\windows-strings-0.1.0\license-apache-2.0"; DestDir: "{app}\licenses\windows-strings-0.1.0"; Flags: ignoreversion; Hash: "c16f8dcf1a368b83be78d826ea23de4079fe1b4469a0ab9ee20563f37ff3d44b"
Source: "{#FaddaNoticeRoot}\licenses\windows-strings-0.1.0\license-mit"; DestDir: "{app}\licenses\windows-strings-0.1.0"; Flags: ignoreversion; Hash: "c2cfccb812fe482101a8f04597dfc5a9991a6b2748266c47ac91b6a5aae15383"
Source: "{#FaddaNoticeRoot}\licenses\windows-targets-0.52.6\license-apache-2.0"; DestDir: "{app}\licenses\windows-targets-0.52.6"; Flags: ignoreversion; Hash: "c16f8dcf1a368b83be78d826ea23de4079fe1b4469a0ab9ee20563f37ff3d44b"
Source: "{#FaddaNoticeRoot}\licenses\windows-targets-0.52.6\license-mit"; DestDir: "{app}\licenses\windows-targets-0.52.6"; Flags: ignoreversion; Hash: "c2cfccb812fe482101a8f04597dfc5a9991a6b2748266c47ac91b6a5aae15383"
Source: "{#FaddaNoticeRoot}\licenses\windows_x86_64_msvc-0.52.6\license-apache-2.0"; DestDir: "{app}\licenses\windows_x86_64_msvc-0.52.6"; Flags: ignoreversion; Hash: "c16f8dcf1a368b83be78d826ea23de4079fe1b4469a0ab9ee20563f37ff3d44b"
Source: "{#FaddaNoticeRoot}\licenses\windows_x86_64_msvc-0.52.6\license-mit"; DestDir: "{app}\licenses\windows_x86_64_msvc-0.52.6"; Flags: ignoreversion; Hash: "c2cfccb812fe482101a8f04597dfc5a9991a6b2748266c47ac91b6a5aae15383"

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
