# Script de respaldo manual de la base de datos SQLite
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

$dbPath = Join-Path $PSScriptRoot "data\marisofi.db"
if (-not (Test-Path $dbPath)) {
    Write-Host "Aún no existe data\marisofi.db. Inicia el sistema primero." -ForegroundColor Yellow
    exit 0
}

$backupsDir = Join-Path $PSScriptRoot "backups"
New-Item -ItemType Directory -Force -Path $backupsDir | Out-Null
$stamp = Get-Date -Format "yyyyMMdd_HHmmss"
$dest = Join-Path $backupsDir "marisofi_manual_$stamp.db"
Copy-Item $dbPath $dest
Write-Host "Respaldo guardado en: $dest" -ForegroundColor Green
