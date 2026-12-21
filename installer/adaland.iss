; Installer of Adaland. Built by scripts\package.ps1 with Inno Setup 6:
;   ISCC.exe /DVersion=1.0.0 /DSource=<folder with adaland.exe> installer\adaland.iss
; Installs for the current user only: no administrator rights.

#ifndef Version
  #error Give the version: /DVersion=x.y.z
#endif
#ifndef Source
  #define Source "..\target\release"
#endif

[Setup]
AppId={{6F1A3C52-8D2E-4B7A-9E31-0A4D5C7B2E19}
AppName=Adaland
AppVersion={#Version}
AppVerName=Adaland {#Version}
AppPublisher=TheNaymin
AppPublisherURL=https://github.com/TheNaymin/Adaland
DefaultDirName={localappdata}\Programs\Adaland
DefaultGroupName=Adaland
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
; The island holds this mutex while it runs: setup and uninstall ask to close it.
AppMutex=Adaland
CloseApplications=yes
RestartApplications=no
OutputDir=..\dist
OutputBaseFilename=Adaland-Setup-{#Version}
SetupIconFile=..\assets\brand\icon\adaland.ico
LicenseFile=..\LICENSE
UninstallDisplayIcon={app}\adaland.exe
UninstallDisplayName=Adaland
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes

[Languages]
Name: "tr"; MessagesFile: "compiler:Languages\Turkish.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
tr.StartNow=Adaland'ı başlat
en.StartNow=Start Adaland
tr.Settings=Adaland ayarları
en.Settings=Adaland settings

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#Source}\adaland.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Adaland"; Filename: "{app}\adaland.exe"
Name: "{group}\{cm:Settings}"; Filename: "{app}\adaland.exe"; Parameters: "--settings"
Name: "{userdesktop}\Adaland"; Filename: "{app}\adaland.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\adaland.exe"; Description: "{cm:StartNow}"; Flags: nowait postinstall skipifsilent

[Registry]
; The app writes this value when "Start with Windows" is on. It must not outlive the app.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Adaland"; Flags: uninsdeletevalue dontcreatekey

; Settings and records in %USERPROFILE%\.config\adaland stay: a new install finds them again.
