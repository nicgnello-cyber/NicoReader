; L'installer di NicoHub per Windows (Inno Setup 6.3 o piu' recente).
;
; Lo compila pacchetto.ps1 dopo lo zip di NicoHub, dalla cartella dist\NicoHub:
;   ISCC /DVersione=0.7.1 /DArch=x64 installer\nicohub.iss
; e ne esce dist\NicoHub-<versione>-windows-<arch>-setup.exe.
;
; Cosa fa:
;   - installa per l'utente (in %LOCALAPPDATA%\Programs, senza chiedere di
;     essere amministratore); dal primo passo si puo' scegliere "per tutti"
;   - NicoHub nel menu Start, e sul desktop se lo si chiede
;   - NicoHub arriva senza app: le installa lui, ognuna in
;     %LOCALAPPDATA%\NicoHub\app (vedi crates\nicohub\src\installate.rs)
;   - il disinstallatore toglie NicoHub e le app che ha installato; le
;     impostazioni, i progressi di lettura e l'aspetto scelto restano (sono
;     dell'utente, non del programma)

#ifndef Versione
  #error "manca /DVersione=..."
#endif
#ifndef Arch
  #define Arch "x64"
#endif
#ifndef Sorgente
  #define Sorgente "..\dist\NicoHub"
#endif

[Setup]
; lo stesso per x64 e ARM64: e' lo stesso programma, un aggiornamento
; sostituisce l'altro
AppId={{157F76EC-A57D-401B-B473-713AB9106A10}
AppName=NicoHub
AppVersion={#Versione}
AppVerName=NicoHub {#Versione}
AppPublisherURL=https://github.com/nicgnello-cyber/NicoReader
DefaultDirName={autopf}\NicoHub
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
#if Arch == "arm64"
ArchitecturesAllowed=arm64
ArchitecturesInstallIn64BitMode=arm64
#else
; anche su un PC ARM, dove Windows lo esegue emulato (meglio pero' la ARM64)
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
#endif
MinVersion=10.0
OutputDir=..\dist
OutputBaseFilename=NicoHub-{#Versione}-windows-{#Arch}-setup
SetupIconFile=..\crates\nicohub\risorse\nicohub.ico
UninstallDisplayIcon={app}\NicoHub.exe
UninstallDisplayName=NicoHub
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
; aggiornando, NicoHub aperto si chiude da solo
CloseApplications=yes

[Languages]
Name: "it"; MessagesFile: "compiler:Languages\Italian.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktop"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#Sorgente}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\NicoHub"; Filename: "{app}\NicoHub.exe"
Name: "{autodesktop}\NicoHub"; Filename: "{app}\NicoHub.exe"; Tasks: desktop

[Run]
Filename: "{app}\NicoHub.exe"; Description: "{cm:LaunchProgram,NicoHub}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; le app installate da NicoHub (e i loro scaricamenti a meta')
Type: filesandordirs; Name: "{localappdata}\NicoHub\app"
Type: dirifempty; Name: "{localappdata}\NicoHub"
