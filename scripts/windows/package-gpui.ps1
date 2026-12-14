param(
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path "packaging/windows/runtime/pdfium.dll")) {
    & "$PSScriptRoot/fetch-pdfium.ps1"
}

if (-not $SkipBuild) {
    cargo build --release --locked --manifest-path src-gpui/Cargo.toml
    cargo build --release --locked --manifest-path cli/Cargo.toml
}

New-Item -ItemType Directory -Force -Path "dist-windows" | Out-Null
if (Get-Command makensis -ErrorAction SilentlyContinue) {
    makensis packaging/windows/graphite.nsi
} else {
    Write-Warning "makensis not found in PATH; built binaries are available under their Cargo target directories."
}
