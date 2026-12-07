param(
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $PSScriptRoot
$DistDir = Join-Path $Root "dist\muos_pkg"
$AppDir = Join-Path $DistDir "IController"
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
# Ensure LF line endings for Linux/muOS regardless of Windows git/editor settings
foreach ($f in @("mux_launch.sh", "mux_launch.ini")) {
    $p = Join-Path $AppDir $f
    $txt = [System.IO.File]::ReadAllText($p).Replace("`r`n", "`n")
    [System.IO.File]::WriteAllText($p, $txt, (New-Object System.Text.UTF8Encoding($false)))
}

$HandheldBin = Join-Path $Root "target\aarch64-unknown-linux-musl\release\ic-handheld"
if (Test-Path $HandheldBin) {
    Copy-Item $HandheldBin (Join-Path $BinDir "ic-handheld")
} else {
    Write-Warning "ic-handheld binary not found at $HandheldBin (use without -SkipBuild after installing zig/rust)."
}

if (Test-Path $OutMuxApp) { Remove-Item -Force $OutMuxApp }
$ZipTemp = "$OutMuxApp.zip"
if (Test-Path $ZipTemp) { Remove-Item -Force $ZipTemp }
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [System.IO.Compression.ZipFile]::Open($ZipTemp, [System.IO.Compression.ZipArchiveMode]::Create)
try {
    Get-ChildItem -Path $AppDir -Recurse -File | ForEach-Object {
        $relPath = $_.FullName.Substring($DistDir.Length + 1).Replace('\', '/')
        [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $_.FullName, $relPath, [System.IO.Compression.CompressionLevel]::NoCompression) | Out-Null
    }
} finally {
    $zip.Dispose()
}
Move-Item $ZipTemp $OutMuxApp

Write-Host "Packaged muOS app: $OutMuxApp" -ForegroundColor Green
