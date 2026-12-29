[Setup]
AppName=ApAiO - All-in-One Windows Utility
AppVersion=1.0.0
DefaultDirName={autopf}\ApAiO
DefaultGroupName=ApAiO
OutputBaseFilename=ApAiO-Setup-v1.0.0
Compression=lzma2
SolidCompression=yes
PrivilegesRequired=admin

[Files]
Source: "target\release\ApAiO.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\ApAiO"; Filename: "{app}\ApAiO.exe"
Name: "{autodesktop}\ApAiO"; Filename: "{app}\ApAiO.exe"

[Run]
Filename: "{app}\ApAiO.exe"; Description: "Jalankan ApAiO sekarang"; Flags: nowait postinstall skipifsilent shellexec