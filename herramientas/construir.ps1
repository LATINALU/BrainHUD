# Compila BrainHUD en modo release y deja el binario en bin\ (donde lo buscan el plugin, los hooks y el MCP).
$ErrorActionPreference = 'Stop'
$raiz = Split-Path -Parent $PSScriptRoot
Push-Location $raiz
try {
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build falló" }
    Copy-Item -Force "target\release\brainhud.exe" "bin\brainhud.exe"
    Write-Host "Listo: bin\brainhud.exe"
} finally {
    Pop-Location
}
