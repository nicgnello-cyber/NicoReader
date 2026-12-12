# I pacchetti da distribuire di NicoHub, NicoReader e NicoVideo, per Windows.
#
# Uso (nella cartella rust):
#   powershell -ExecutionPolicy Bypass -File pacchetto.ps1 [-App nicohub|nicoreader|nicovideo] [-SenzaProve] [-Arch x64|arm64]
#
# Senza -App, tutte. Ognuna ha la sua versione: NicoHub e NicoVideo quella del
# loro Cargo.toml (crates\nicohub, crates\nicovideo), NicoReader quella del
# workspace (Cargo.toml).
#
# Senza -Arch, per l'architettura del PC su cui gira. -Arch arm64 fa la
# versione per Windows su ARM (Snapdragon X, Surface Pro e simili): da un PC
# x64 si compila lo stesso, ma servono gli strumenti ARM64 di Visual Studio
# ("MSVC ... ARM64 build tools") e `rustup target add aarch64-pc-windows-msvc`,
# e le prove girano solo su un PC ARM. Per arm64 nasm non serve.
#
# Fa, in ordine:
#   1. le prove (cargo test --workspace), se non si dice -SenzaProve
#   2. NicoHub: dist\NicoHub\ (NicoHub.exe e licenze\),
#      dist\NicoHub-<versione>-windows-<arch>.zip e l'installer
#      dist\NicoHub-<versione>-windows-<arch>-setup.exe (installer\nicohub.iss),
#      se c'e' Inno Setup 6 (jrsoftware.org, o `winget install
#      JRSoftware.InnoSetup`; senza, lo dice e si ferma allo zip)
#   3. NicoReader: pdfium per ARM64 in vendor\pdfium\win-arm64, se manca (dal
#      pacchetto di pdfium-binaries della stessa versione di quella x64,
#      controllato con SHA-256; quella x64 sta gia' nel repository);
#      dist\NicoReader\ (NicoReader.exe, pdfium.dll per i PDF e licenze\) e
#      dist\NicoReader-<versione>-windows-<arch>.zip, che installa NicoHub
#   4. NicoVideo: dist\NicoVideo\ (NicoVideo.exe, le librerie di FFmpeg e
#      licenze\) e dist\NicoVideo-<versione>-windows-<arch>.zip, che installa
#      NicoHub. FFmpeg per Windows si fa da Linux (./ffmpeg.sh windows-x64, o
#      windows-arm64: con WSL, o lo fa la CI) in vendor\ffmpeg\windows-<arch>
#
# L'ingranditore AI sta gia' dentro l'eseguibile (i pesi, circa 1,2 MB): non serve
# scaricare niente.
param(
    [ValidateSet("", "nicohub", "nicoreader", "nicovideo")][string]$App = "",
    [switch]$SenzaProve,
    [ValidateSet("", "x64", "arm64")][string]$Arch = ""
)
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

# senza -Arch, quella di questo PC
$qui = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") { "arm64" } else { "x64" }
if (-not $Arch) { $Arch = $qui }
$triple = if ($Arch -eq "arm64") { "aarch64-pc-windows-msvc" } else { "x86_64-pc-windows-msvc" }
if ($Arch -eq $qui) {
    $build = @()
    $release = "target\release"
} else {
    $build = @("--target", $triple)
    $release = "target\$triple\release"
}

# La versione nel Cargo.toml dato: la prima riga "version = ...".
function Versione([string]$toml) {
    (Select-String -Path $toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
}

# Lo zip della cartella `$cartella`, e quanto pesa.
function Zip([string]$cartella, [string]$zip) {
    Remove-Item $zip -ErrorAction SilentlyContinue
    Compress-Archive -Path "$cartella\*" -DestinationPath $zip -CompressionLevel Optimal
    [math]::Round((Get-Item $zip).Length / 1MB, 1)
}

# NicoHub: senza app (le installa lui), lo zip e l'installer.
function PacchettoHub {
    cargo build --release -p nicohub @build
    if ($LASTEXITCODE -ne 0) { throw "compilazione di NicoHub fallita (exit $LASTEXITCODE)" }
    $versione = Versione "crates\nicohub\Cargo.toml"
    $dist = "dist\NicoHub"
    Remove-Item $dist -Recurse -Force -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force "$dist\licenze" | Out-Null
    Copy-Item "$release\nicohub.exe" "$dist\NicoHub.exe"
    Copy-Item "crates\fumetto-render\caratteri\OFL-*.txt" "$dist\licenze\"
    Copy-Item "..\LICENSE-MIT" "$dist\licenze\NicoHub-LICENSE-MIT.txt"
    Copy-Item "..\LICENSE-APACHE" "$dist\licenze\NicoHub-LICENSE-APACHE.txt"
    $librerie = cargo run -q -p fumetto-strumenti -- licenze-hub $versione "$dist\licenze\terze-parti.txt" $triple
    if ($LASTEXITCODE -ne 0) { throw "licenze di NicoHub non scritte (exit $LASTEXITCODE)" }
    $zip = "dist\NicoHub-$versione-windows-$Arch.zip"
    $z = Zip $dist $zip
    Write-Host "NicoHub -> $zip  ($z MB da scaricare, $librerie librerie nelle licenze)" -ForegroundColor Green

    $iscc = @(
        (Get-Command iscc -ErrorAction SilentlyContinue).Source,
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    ) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
    if (-not $iscc) {
        Write-Host "Installer: manca Inno Setup 6, resta solo lo zip" -ForegroundColor Yellow
        return
    }
    & $iscc /Q "/DVersione=$versione" "/DArch=$Arch" installer\nicohub.iss
    if ($LASTEXITCODE -ne 0) { throw "installer di NicoHub fallito (exit $LASTEXITCODE)" }
    $setup = "dist\NicoHub-$versione-windows-$Arch-setup.exe"
    $i = [math]::Round((Get-Item $setup).Length / 1MB, 1)
    Write-Host "Installer -> $setup  ($i MB da scaricare)" -ForegroundColor Green
}

# NicoReader: la cartella con pdfium e lo zip, che installa NicoHub.
function PacchettoReader {
    $pdfium = "vendor\pdfium\win-$Arch"
    if ($Arch -eq "arm64" -and -not (Test-Path "$pdfium\bin\pdfium.dll")) {
        $versione_pdfium = (Select-String -Path "vendor\pdfium\win-x64\VERSION" -Pattern '^BUILD=(.+)').Matches[0].Groups[1].Value
        $tgz = Join-Path $env:TEMP "pdfium-win-arm64.tgz"
        Invoke-WebRequest -UseBasicParsing -OutFile $tgz `
            "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F$versione_pdfium/pdfium-win-arm64.tgz"
        $impronta = (Get-FileHash $tgz -Algorithm SHA256).Hash.ToLower()
        if ($impronta -ne "5d04b6d0281e78613ef836dea2e0fefe6831f3ae92b3573e8fdf55330de67d3d") {
            Remove-Item $tgz
            throw "pdfium-win-arm64.tgz non e' il file atteso"
        }
        Remove-Item $pdfium -Recurse -Force -ErrorAction SilentlyContinue
        New-Item -ItemType Directory -Force $pdfium | Out-Null
        tar -xzf $tgz -C $pdfium LICENSE VERSION licenses bin/pdfium.dll
        if ($LASTEXITCODE -ne 0) { throw "pdfium: estrazione fallita" }
        Remove-Item $tgz
    }

    cargo build --release -p fumetto @build
    if ($LASTEXITCODE -ne 0) { throw "compilazione di NicoReader fallita (exit $LASTEXITCODE)" }
    $versione = Versione "Cargo.toml"
    $dist = "dist\NicoReader"
    Remove-Item $dist -Recurse -Force -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force "$dist\licenze\pdfium" | Out-Null
    Copy-Item "$release\fumetto.exe" "$dist\NicoReader.exe"
    Copy-Item "$pdfium\bin\pdfium.dll" $dist
    Copy-Item "$pdfium\LICENSE" "$dist\licenze\pdfium\LICENSE.txt"
    Copy-Item "$pdfium\licenses\*" "$dist\licenze\pdfium\"
    Copy-Item "crates\fumetto-render\caratteri\OFL-*.txt" "$dist\licenze\"
    # i pesi di Real-ESRGAN, dentro l'eseguibile
    Copy-Item "crates\fumetto-render\modelli\LICENSE-Real-ESRGAN.txt" "$dist\licenze\"
    # la licenza di NicoReader stesso
    Copy-Item "..\LICENSE-MIT" "$dist\licenze\NicoReader-LICENSE-MIT.txt"
    Copy-Item "..\LICENSE-APACHE" "$dist\licenze\NicoReader-LICENSE-APACHE.txt"
    # le licenze delle librerie Rust (e di quelle in C e C++ che contengono):
    # per ogni pacchetto che finisce nell'eseguibile, nome, versione, licenza
    # dichiarata e i testi di licenza che il pacchetto porta con se'
    $librerie = cargo run -q -p fumetto-strumenti -- licenze $versione "$dist\licenze\terze-parti.txt" $triple
    if ($LASTEXITCODE -ne 0) { throw "licenze delle librerie non scritte (exit $LASTEXITCODE)" }
    $mb = [math]::Round(((Get-ChildItem $dist -Recurse -File | Measure-Object Length -Sum).Sum / 1MB), 1)
    Write-Host ""
    Write-Host "Fatto -> $dist\NicoReader.exe  ($mb MB, $librerie librerie nelle licenze)" -ForegroundColor Green
    $zip = "dist\NicoReader-$versione-windows-$Arch.zip"
    $z = Zip $dist $zip
    Write-Host "Pacchetto -> $zip  ($z MB da scaricare)" -ForegroundColor Green
}

# NicoVideo: le librerie di FFmpeg accanto all'eseguibile, con la loro
# licenza (LGPL) e da dove viene il sorgente.
function PacchettoVideo {
    $ffmpeg = "vendor\ffmpeg\windows-$Arch"
    if (-not (Test-Path "$ffmpeg\bin\avcodec-*.dll")) {
        throw "manca FFmpeg in $ffmpeg (da Linux: ./ffmpeg.sh windows-$Arch)"
    }
    cargo build --release -p nicovideo @build
    if ($LASTEXITCODE -ne 0) { throw "compilazione di NicoVideo fallita (exit $LASTEXITCODE)" }
    $versione = Versione "crates\nicovideo\Cargo.toml"
    $dist = "dist\NicoVideo"
    Remove-Item $dist -Recurse -Force -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force "$dist\licenze\ffmpeg" | Out-Null
    Copy-Item "$release\nicovideo.exe" "$dist\NicoVideo.exe"
    Copy-Item "$ffmpeg\bin\*.dll" $dist
    Copy-Item "$ffmpeg\LICENSE.txt" "$dist\licenze\ffmpeg\LICENSE.txt"
    Copy-Item "$ffmpeg\VERSION" "$dist\licenze\ffmpeg\VERSION.txt"
    Copy-Item "crates\fumetto-render\caratteri\OFL-*.txt" "$dist\licenze\"
    Copy-Item "..\LICENSE-MIT" "$dist\licenze\NicoVideo-LICENSE-MIT.txt"
    Copy-Item "..\LICENSE-APACHE" "$dist\licenze\NicoVideo-LICENSE-APACHE.txt"
    $librerie = cargo run -q -p fumetto-strumenti -- licenze-video $versione "$dist\licenze\terze-parti.txt" $triple
    if ($LASTEXITCODE -ne 0) { throw "licenze di NicoVideo non scritte (exit $LASTEXITCODE)" }
    $mb = [math]::Round(((Get-ChildItem $dist -Recurse -File | Measure-Object Length -Sum).Sum / 1MB), 1)
    Write-Host ""
    Write-Host "Fatto -> $dist\NicoVideo.exe  ($mb MB, $librerie librerie nelle licenze)" -ForegroundColor Green
    $zip = "dist\NicoVideo-$versione-windows-$Arch.zip"
    $z = Zip $dist $zip
    Write-Host "Pacchetto -> $zip  ($z MB da scaricare)" -ForegroundColor Green
}

# le prove si possono fare solo su un PC della stessa architettura
if (-not $SenzaProve -and $qui -eq $Arch) {
    cargo test --workspace --quiet
    if ($LASTEXITCODE -ne 0) { throw "le prove non passano" }
}
if ($App -in "", "nicohub") { PacchettoHub }
if ($App -in "", "nicoreader") { PacchettoReader }
if ($App -in "", "nicovideo") { PacchettoVideo }
