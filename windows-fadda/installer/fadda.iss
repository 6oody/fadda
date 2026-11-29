; Inno Setup Script for Fadda (فضّي)
; Default installs to G:\Fadda if G: exists so C: is never burdened when critically full.
[Setup]
AppName=Fadda (فضّي)
AppVersion=1.0.0
DefaultDirName=G:\Fadda
DefaultGroupName=Fadda
OutputBaseFilename=Fadda-Setup-1.0.0
Compression=lzma2
SolidCompression=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64

[Files]
Source: "..\target\x86_64-pc-windows-gnu\release\fadda.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\فضّي — نضّف جهازك بأمان"; Filename: "{app}\fadda.exe"
Name: "{userdesktop}\فضّي"; Filename: "{app}\fadda.exe"
