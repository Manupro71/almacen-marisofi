# Script de inicio rápido para Almacén Marisofi
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
$binPath = Join-Path $PSScriptRoot "target\release\marisofi-inventario.exe"

if (-not (Test-Path $binPath)) {
    Write-Host "Compilando Almacén Marisofi en modo optimizado (Release)..." -ForegroundColor Yellow
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "Error compilando el proyecto Rust" }
}

if (-not $env:PORT) { $env:PORT = "8080" }
Write-Host "Iniciando servidor de Almacén Marisofi en puerto $($env:PORT)..." -ForegroundColor Green
& $binPath
