# XCloudPlayer Windows installer build script
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File .\build.ps1
# Output: NSIS installer in dist-windows with libmpv and ffmpeg runtime files.
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot

Write-Host '[1/2] Building frontend + Tauri release...' -ForegroundColor Cyan
Push-Location $root
npx tauri build
if ($LASTEXITCODE -ne 0) { throw 'Tauri build failed' }
Pop-Location

Write-Host '[2/2] Collecting artifacts...' -ForegroundColor Cyan
$outDir = "$root\dist-windows"
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$nsis = Get-ChildItem "$root\target\release\bundle\nsis\*.exe" | Select-Object -First 1
Copy-Item $nsis.FullName $outDir -Force
Get-FileHash "$outDir\$($nsis.Name)" -Algorithm SHA256 | Format-List
Write-Host "Installer: $outDir\$($nsis.Name)" -ForegroundColor Green
