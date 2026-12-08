param(
    [string]$CopilotPath = "",
    [string]$OutDir = "dist\UgaWindow"
)

$ErrorActionPreference = "Stop"

$env:Path = "C:\Users\pedro\.cargo\bin;C:\Users\pedro\AppData\Local\GitHubCopilotCLI;$env:Path"

Write-Host "=== [1/4] Compilando UgaWindow em modo release (estatico +crt-static) ===" -ForegroundColor Cyan
cargo build --release
if ($LASTEXITCODE -ne 0) {
    throw "Falha no cargo build --release"
}

$exeSrc = "target\release\UgaWindow.exe"
if (-not (Test-Path $exeSrc)) {
    throw "Executavel nao encontrado em $exeSrc"
}

if ([string]::IsNullOrWhiteSpace($CopilotPath)) {
    $cmd = Get-Command copilot.exe -ErrorAction SilentlyContinue
    if ($cmd) {
        $CopilotPath = $cmd.Source
    } elseif (Test-Path "C:\Users\pedro\AppData\Local\GitHubCopilotCLI\copilot.exe") {
        $CopilotPath = "C:\Users\pedro\AppData\Local\GitHubCopilotCLI\copilot.exe"
    }
}

if ([string]::IsNullOrWhiteSpace($CopilotPath) -or -not (Test-Path $CopilotPath)) {
    throw "Binario copilot.exe nao encontrado. Informe -CopilotPath <caminho>."
}

Write-Host "=== [2/4] Montando pasta portatil em $OutDir ===" -ForegroundColor Cyan
$binDir = Join-Path $OutDir "bin"
$dataDir = Join-Path $OutDir "data"
New-Item -ItemType Directory -Force -Path $OutDir, $binDir, $dataDir | Out-Null

Copy-Item -Force $exeSrc (Join-Path $OutDir "UgaWindow.exe")
Copy-Item -Force $CopilotPath (Join-Path $binDir "copilot.exe")

Write-Host "=== [3/4] Verificando integridade dos arquivos ===" -ForegroundColor Cyan
Get-ChildItem -Recurse $OutDir -Depth 2 | Select-Object FullName, Length | Format-Table -AutoSize

$dumpbin = "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Tools\MSVC\14.39.33519\bin\Hostx64\x64\dumpbin.exe"
if (Test-Path $dumpbin) {
    Write-Host "=== [4/4] Verificando dependencias DLL (CRT estatico) ===" -ForegroundColor Cyan
    $deps = & $dumpbin /dependents (Join-Path $OutDir "UgaWindow.exe")
    $deps | Select-String -Pattern "\.dll"
    $vcrt = $deps | Select-String -Pattern "VCRUNTIME|MSVCP|UCRTBASE"
    if ($vcrt) {
        Write-Warning "Dependencia dinamica detectada: $vcrt"
    } else {
        Write-Host "OK: Zero dependencias dinamicas de VCRUNTIME/MSVCP." -ForegroundColor Green
    }
}

Write-Host "`nPacote portatil pronto em: $OutDir\UgaWindow.exe" -ForegroundColor Green
