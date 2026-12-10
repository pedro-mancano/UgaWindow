param(
    [string]$OutDir = "dist/UgaWindow-tauri",
    [string]$CopilotBin = ""
)

$ErrorActionPreference = "Stop"

# Ensure toolchains are on PATH if installed in standard user locations
$env:Path = "C:\Users\pedro\.cargo\bin;C:\Users\pedro\.bun\bin;C:\Users\pedro\AppData\Local\GitHubCopilotCLI;C:\Program Files\nodejs;$env:Path"

Write-Host "[1/5] Building Vue 3 + Tailwind frontend (ui/)..."
Push-Location ui
try {
    bun x vue-tsc --noEmit
    if ($LASTEXITCODE -ne 0) { throw "vue-tsc failed" }
    bun run build
    if ($LASTEXITCODE -ne 0) { throw "vite build failed" }
} finally {
    Pop-Location
}

Write-Host "[2/5] Building UgaWindow Tauri portable release binary (+crt-static, custom-protocol)..."
cargo build --release --manifest-path src-tauri/Cargo.toml --features custom-protocol
if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed" }

$exeSource = "src-tauri/target/release/UgaWindow.exe"
if (-not (Test-Path $exeSource)) {
    throw "Expected binary not found at $exeSource"
}

Write-Host "[3/5] Assembling portable folder at $OutDir..."
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
New-Item -ItemType Directory -Force -Path "$OutDir/bin" | Out-Null
New-Item -ItemType Directory -Force -Path "$OutDir/data" | Out-Null
New-Item -ItemType Directory -Force -Path "$OutDir/data/logs" | Out-Null
New-Item -ItemType Directory -Force -Path "$OutDir/data/webview2" | Out-Null

Copy-Item $exeSource "$OutDir/UgaWindow.exe" -Force

# Locate copilot.exe sidecar
$resolvedCopilot = $null
if ($CopilotBin -and (Test-Path $CopilotBin)) {
    $resolvedCopilot = $CopilotBin
} elseif (Test-Path "dist/UgaWindow/bin/copilot.exe") {
    $resolvedCopilot = "dist/UgaWindow/bin/copilot.exe"
} else {
    $cmd = Get-Command copilot -ErrorAction SilentlyContinue
    if ($cmd) { $resolvedCopilot = $cmd.Source }
}

if ($resolvedCopilot) {
    Copy-Item $resolvedCopilot "$OutDir/bin/copilot.exe" -Force
    Write-Host "Copied Copilot CLI sidecar from: $resolvedCopilot"
} else {
    Write-Warning "copilot.exe not found automatically. Copy copilot.exe into $OutDir/bin/copilot.exe before distributing."
}

Write-Host "[4/5] Checking CRT / DLL imports..."
$dumpbin = Get-Command dumpbin -ErrorAction SilentlyContinue
if ($dumpbin) {
    $imports = & dumpbin /IMPORTS "$OutDir/UgaWindow.exe" 2>&1
    if ($imports -match "VCRUNTIME140") {
        Write-Warning "VCRUNTIME140 import detected in UgaWindow.exe! Check .cargo/config.toml +crt-static."
    } else {
        Write-Host "Static CRT verified (no VCRUNTIME140 dynamic dependency)."
    }
} else {
    Write-Host "dumpbin not on PATH; skipping DLL import check."
}

Write-Host "[5/5] Portable Tauri package ready at: $OutDir"
Get-ChildItem $OutDir | Format-Table Name, Length, LastWriteTime
