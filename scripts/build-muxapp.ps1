param(
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $PSScriptRoot
$DistDir = Join-Path $Root "dist\muos_pkg"
$AppDir = Join-Path $DistDir "MUOS\application\IController"
$BinDir = Join-Path $AppDir "bin"
$OutMuxApp = Join-Path $Root "dist\IController.muxapp"

if (-not $SkipBuild) {
    Write-Host "Building ic-handheld for aarch64-unknown-linux-musl..." -ForegroundColor Cyan
    cargo zigbuild --release --target aarch64-unknown-linux-musl -p ic-handheld
    if ($LASTEXITCODE -ne 0) { throw "Build failed." }

    Write-Host "Building ic-pc for Windows..." -ForegroundColor Cyan
    cargo build --release -p ic-pc
    if ($LASTEXITCODE -ne 0) { throw "PC build failed." }
}

if (Test-Path $DistDir) { Remove-Item -Recurse -Force $DistDir }
New-Item -ItemType Directory -Force -Path $BinDir | Out-Null

Copy-Item (Join-Path $Root "packaging\muos\mux_launch.sh") $AppDir
Copy-Item (Join-Path $Root "packaging\muos\mux_launch.ini") $AppDir

$HandheldBin = Join-Path $Root "target\aarch64-unknown-linux-musl\release\ic-handheld"
if (Test-Path $HandheldBin) {
    Copy-Item $HandheldBin (Join-Path $BinDir "ic-handheld")
} else {
    Write-Warning "ic-handheld binary not found at $HandheldBin (use without -SkipBuild after installing zig/rust)."
}

if (Test-Path $OutMuxApp) { Remove-Item -Force $OutMuxApp }
$ZipTemp = "$OutMuxApp.zip"
Compress-Archive -Path (Join-Path $DistDir "MUOS") -DestinationPath $ZipTemp -CompressionLevel NoCompression
Move-Item $ZipTemp $OutMuxApp

Write-Host "Packaged muOS app: $OutMuxApp" -ForegroundColor Green
