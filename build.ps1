param([string]$Iscc = "ISCC.exe")
$ErrorActionPreference = "Stop"
Push-Location $PSScriptRoot
try {
    cargo build --locked --release
    if ($LASTEXITCODE) { throw "Cargo build failed" }
    & $Iscc setup.iss
    if ($LASTEXITCODE) { throw "Installer build failed" }
    Get-FileHash target/installer/PauseList-Setup.exe
} finally {
    Pop-Location
}
