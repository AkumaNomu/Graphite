param(
    [string]$OutDir = "packaging/windows/runtime"
)

$ErrorActionPreference = "Stop"

$ExpectedSha256 = "73cc0de638ac2095e7445bf56a38200a5b7c7ca0e9f4ba144598f2457377ac08"
$Url = "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F7881/pdfium-win-x64.tgz"

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$ArchivePath = Join-Path $OutDir "pdfium-win-x64.tgz"

Write-Host "Downloading PDFium chromium/7881..."
Invoke-WebRequest -Uri $Url -OutFile $ArchivePath

$ActualHash = (Get-FileHash -LiteralPath $ArchivePath -Algorithm SHA256).Hash.ToLowerInvariant()
if ($ActualHash -ne $ExpectedSha256) {
    Remove-Item -LiteralPath $ArchivePath -Force
    throw "PDFium SHA-256 mismatch! Expected $ExpectedSha256, got $ActualHash"
}

Write-Host "Verified SHA-256: $ActualHash"
$ExtractDir = Join-Path $OutDir "_extract"
if (Test-Path $ExtractDir) { Remove-Item -Recurse -Force $ExtractDir }
New-Item -ItemType Directory -Force -Path $ExtractDir | Out-Null

tar -xzf $ArchivePath -C $ExtractDir
Copy-Item -LiteralPath (Join-Path $ExtractDir "bin/pdfium.dll") -Destination (Join-Path $OutDir "pdfium.dll") -Force
if (Test-Path (Join-Path $ExtractDir "LICENSE")) {
    Copy-Item -LiteralPath (Join-Path $ExtractDir "LICENSE") -Destination (Join-Path $OutDir "PDFIUM-LICENSE.txt") -Force
}

Remove-Item -Recurse -Force $ExtractDir
Remove-Item -LiteralPath $ArchivePath -Force
Write-Host "Staged pdfium.dll and license in $OutDir"
