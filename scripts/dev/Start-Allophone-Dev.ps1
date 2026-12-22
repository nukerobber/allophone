<#
.SYNOPSIS
    One-click full-stack developer launcher for Allophone.
    Verifies toolchains, installs frontend deps if needed, optionally runs tests,
    starts the Rust Control Plane + Python trainer worker, and runs `cargo tauri dev`.
    Cleanly stops all background services on exit.
.PARAMETER RepoRoot
    Path to the cloned Allophone repository (auto-detected if run from inside the repo).
.PARAMETER RunTests
    Run `cargo test --workspace` and `npm run check` before starting.
.PARAMETER SkipWorker
    Do not start the Python trainer worker.
.PARAMETER RealTraining
    Run worker.py without `--dry-run` (for real PyTorch PEFT LoRA training).
#>
param(
    [string]$RepoRoot = "",
    [switch]$RunTests,
    [switch]$SkipWorker,
    [switch]$RealTraining,
    [string]$BindAddr = "127.0.0.1:8787"
)

$ErrorActionPreference = "Stop"
$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path

# Ensure Rust/Cargo bin is on PATH even in freshly opened shells.
$CargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
if ((Test-Path $CargoBin) -and ($env:PATH -notlike "*$CargoBin*")) {
    $env:PATH = "$CargoBin;$env:PATH"
}

function Resolve-RepoRoot {
    param([string]$Hint)
    $candidates = @()
    if ($Hint) { $candidates += $Hint }
    $candidates += (Get-Location).Path
    $candidates += $ScriptDir
    $candidates += (Join-Path $ScriptDir "..")
    $candidates += (Join-Path $ScriptDir "..\..")

    foreach ($c in $candidates) {
        $resolved = Resolve-Path $c -ErrorAction SilentlyContinue
        if ($resolved -and (Test-Path (Join-Path $resolved.Path "Cargo.toml")) -and (Test-Path (Join-Path $resolved.Path "apps\desktop\package.json"))) {
            return $resolved.Path
        }
    }
    return $null
}

$Root = Resolve-RepoRoot -Hint $RepoRoot
if (-not $Root) {
    Write-Host "Could not locate the Allophone git repository." -ForegroundColor Red
    Write-Host "Clone the repository first, or pass -RepoRoot <path>:" -ForegroundColor Yellow
    Write-Host "  git clone https://github.com/nukerobber/allophone.git" -ForegroundColor White
    Write-Host "  cd allophone" -ForegroundColor White
    Write-Host "  .\scripts\dev\Start-Allophone-Dev.bat" -ForegroundColor White
    exit 1
}

Write-Host "========================================" -ForegroundColor Cyan
Write-Host "  Allophone — Developer Stack Launcher"   -ForegroundColor Cyan
Write-Host "  Repo: $Root"                            -ForegroundColor Cyan
Write-Host "========================================" -ForegroundColor Cyan
Write-Host ""

# 1. Prerequisite checks
$missing = @()
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    $missing += "Rust/Cargo  -> winget install Rustlang.Rustup"
}
if (-not (Get-Command node -ErrorAction SilentlyContinue)) {
    $missing += "Node.js 20+ -> winget install OpenJS.NodeJS.LTS"
}
if (-not (Get-Command cargo-tauri -ErrorAction SilentlyContinue)) {
    $missing += "Tauri v2 CLI -> cargo install tauri-cli --version `"^2`""
}

if ($missing.Count -gt 0) {
    Write-Host "Missing developer prerequisites:" -ForegroundColor Red
    foreach ($m in $missing) { Write-Host "  - $m" -ForegroundColor Yellow }
    exit 1
}

$StartedProcs = @()
function Stop-DevServices {
    Write-Host ""
    Write-Host "Shutting down background dev services..." -ForegroundColor Yellow
    foreach ($p in $StartedProcs) {
        if ($p -and -not $p.HasExited) {
            try { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue } catch {}
        }
    }
    Write-Host "All dev services stopped." -ForegroundColor Green
}

Push-Location $Root
try {
    # 2. Install Svelte frontend deps if missing
    $DesktopDir = Join-Path $Root "apps\desktop"
    if (-not (Test-Path (Join-Path $DesktopDir "node_modules"))) {
        Write-Host "[Setup] Installing Svelte frontend dependencies..." -ForegroundColor White
        npm --prefix $DesktopDir install
        if ($LASTEXITCODE -ne 0) { throw "npm install failed." }
    }

    # 3. Optional pre-flight tests
    if ($RunTests) {
        Write-Host "[Test] Running cargo test --workspace..." -ForegroundColor White
        cargo test --workspace
        if ($LASTEXITCODE -ne 0) { throw "cargo test failed." }

        Write-Host "[Test] Running Svelte type/a11y check..." -ForegroundColor White
        npm --prefix $DesktopDir run check
        if ($LASTEXITCODE -ne 0) { throw "svelte-check failed." }
    }

    # 4. Build & start Rust Control Plane in background
    Write-Host "[1/3] Starting Rust Control Plane on http://$BindAddr ..." -ForegroundColor White
    cargo build -p allophone-control-plane
    if ($LASTEXITCODE -ne 0) { throw "Failed to build allophone-control-plane." }

    $ControlPlaneBin = Join-Path $Root "target\debug\allophone-control-plane.exe"
    $env:ALLOPHONE_BIND = $BindAddr
    $cpProc = Start-Process -FilePath $ControlPlaneBin -WorkingDirectory $Root -PassThru -WindowStyle Minimized
    $StartedProcs += $cpProc

    for ($i = 0; $i -lt 15; $i++) {
        Start-Sleep -Milliseconds 350
        try {
            $resp = Invoke-RestMethod -Uri "http://$BindAddr/health" -TimeoutSec 2
            if ($resp.status -eq "ok") { break }
        } catch {}
    }
    Write-Host "      Control Plane ready (PID $($cpProc.Id))." -ForegroundColor Green

    # 5. Start Python trainer worker in background
    if (-not $SkipWorker) {
        $PythonCmd = Get-Command python -ErrorAction SilentlyContinue
        $WorkerPy = Join-Path $Root "workers\whisper-trainer\worker.py"
        if ($PythonCmd -and (Test-Path $WorkerPy)) {
            $workerArgs = @("`"$WorkerPy`"")
            if (-not $RealTraining) { $workerArgs += "--dry-run" }
            $modeLabel = if ($RealTraining) { "real LoRA" } else { "dry-run" }
            Write-Host "[2/3] Starting Python whisper-trainer worker ($modeLabel)..." -ForegroundColor White
            $env:ALLOPHONE_CONTROL_PLANE = "http://$BindAddr"
            $wProc = Start-Process -FilePath $PythonCmd.Source -ArgumentList $workerArgs -WorkingDirectory $Root -PassThru -WindowStyle Minimized
            $StartedProcs += $wProc
            Write-Host "      Trainer worker running (PID $($wProc.Id))." -ForegroundColor Green
        } else {
            Write-Host "[2/3] Python not found — skipping trainer worker." -ForegroundColor Yellow
        }
    } else {
        Write-Host "[2/3] Skipping trainer worker (-SkipWorker)." -ForegroundColor DarkGray
    }

    # 6. Run Tauri v2 Desktop App in foreground
    Write-Host "[3/3] Starting Tauri v2 Desktop App (cargo tauri dev)..." -ForegroundColor White
    Write-Host "      Close Allophone or press Ctrl+C to stop all services." -ForegroundColor DarkGray
    Write-Host ""
    Push-Location $DesktopDir
    try {
        cargo tauri dev
    } finally {
        Pop-Location
    }
}
finally {
    Pop-Location
    Stop-DevServices
}
