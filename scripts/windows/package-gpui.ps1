param(
    [switch]$SkipTauriRollback
)

$ErrorActionPreference = "Stop"

Write-Host "1. Ensuring PDFium runtime is staged..."
if (-not (Test-Path "packaging/windows/runtime/pdfium.dll")) {
    & "$PSScriptRoot/fetch-pdfium.ps1"
}

Write-Host "2. Building locked GPUI release binary..."
cargo build --release --locked --manifest-path src-gpui/Cargo.toml

Write-Host "3. Building CLI release binary..."
cargo build --release --locked --manifest-path cli/Cargo.toml

New-Item -ItemType Directory -Force -Path "dist-windows" | Out-Null

if (Get-Command makensis -ErrorAction SilentlyContinue) {
    Write-Host "4. Building GPUI NSIS installer..."
    makensis packaging/windows/graphite.nsi
} else {
    Write-Warning "makensis not found in PATH; skipping NSIS installer compilation."
}

if (-not $SkipTauriRollback) {
    Write-Host "5. Building Tauri bridge rollback artifact..."
    pnpm tauri build --bundles nsis
}
