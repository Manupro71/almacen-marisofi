# Script de actualización segura para Almacén Marisofi
# Respalda la base de datos antes de aplicar cambios y recompilar
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"

Write-Host "=== Actualización de Almacén Marisofi ===" -ForegroundColor Cyan

# 1. Respaldo automático de seguridad
$dbPath = Join-Path $PSScriptRoot "data\marisofi.db"
if (Test-Path $dbPath) {
    $backupsDir = Join-Path $PSScriptRoot "backups"
    New-Item -ItemType Directory -Force -Path $backupsDir | Out-Null
    $stamp = Get-Date -Format "yyyyMMdd_HHmmss"
    $dest = Join-Path $backupsDir "marisofi_pre_update_$stamp.db"
    Copy-Item $dbPath $dest
    Write-Host "[1/4] Respaldo de seguridad creado: $dest" -ForegroundColor Green
} else {
    Write-Host "[1/4] Sin base de datos previa; se inicializará al arrancar." -ForegroundColor Gray
}

# 2. Actualizar código si existe repositorio remoto configurado
$remote = git remote 2>$null
if ($remote) {
    Write-Host "[2/4] Descargando últimos cambios desde Git..." -ForegroundColor Yellow
    git pull --ff-only
} else {
    Write-Host "[2/4] Usando cambios locales del proyecto." -ForegroundColor Gray
}

# 3. Ejecutar pruebas automatizadas
Write-Host "[3/4] Ejecutando pruebas del sistema..." -ForegroundColor Yellow
cargo test
if ($LASTEXITCODE -ne 0) { throw "Las pruebas fallaron. No se sobrescribió el ejecutable." }

# 4. Compilar binario optimizado
Write-Host "[4/4] Compilando nueva versión en modo Release..." -ForegroundColor Yellow
cargo build --release
if ($LASTEXITCODE -ne 0) { throw "Error compilando la nueva versión." }

Write-Host "Actualización completada con éxito. Ejecuta .\iniciar.ps1 para iniciar el sistema." -ForegroundColor Green
