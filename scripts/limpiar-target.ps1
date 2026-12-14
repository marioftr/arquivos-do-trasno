# Limpa de `target/` o que non se tocou en 3 días (cargo-sweep), para que non medre sen fin.
# Instalación (unha vez): cargo install cargo-sweep
param([int]$Dias = 3)

$ErrorActionPreference = "Stop"
$raiz = Split-Path -Parent $PSScriptRoot
Set-Location $raiz

cargo sweep --version *> $null
if ($LASTEXITCODE -ne 0) {
    Write-Error "Falta cargo-sweep. Instálao con: cargo install cargo-sweep"
    exit 1
}

cargo sweep --time $Dias
