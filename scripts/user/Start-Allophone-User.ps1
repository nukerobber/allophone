<#
.SYNOPSIS
    One-click launcher for Allophone end users (Windows).
    Starts the local self-hosted Control Plane, optional Python trainer worker,
    and launches the installed Allophone desktop application.
#>
param(
    [switch]$RealTraining,
    [switch]$NoDesktop,
    [string]$BindAddr = "127.0.0.1:8787"
)

$ErrorActionPreference = "Stop"
$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path

Write-Host "========================================" -ForegroundColor Cyan
Write-Host "  Allophone — Personal Voice Access"      -ForegroundColor Cyan
Write-Host "  End-User One-Click Launcher"            -ForegroundColor Cyan
Write-Host "========================================" -ForegroundColor Cyan
Write-Host ""

$StartedProcs = @()

function Stop-ManagedProcesses {
    Write-Host ""
    Write-Host "Stopping background Allophone services..." -ForegroundColor Yellow
    foreach ($p in $StartedProcs) {
        if ($p -and -not $p.HasExited) {
            try { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue } catch {}
        }
    }
    Write-Host "All background services stopped cleanly." -ForegroundColor Green
}

try {
    # 1. Locate allophone-control-plane.exe (bundled beside script or in repo target/release)
    $ControlPlaneCandidates = @(
        (Join-Path $ScriptDir "allophone-control-plane.exe"),
        (Join-Path $ScriptDir "allophone-control-plane_0.1.0_windows-x64.exe"),
        (Join-Path $ScriptDir "..\..\target\release\allophone-control-plane.exe")
    )
    $ControlPlaneExe = $ControlPlaneCandidates | Where-Object { Test-Path $_ } | Select-Object -First 1

    if (-not $ControlPlaneExe) {
        throw "Could not find allophone-control-plane.exe next to this script. Download Allophone_0.1.0_User_SelfHost_Kit.zip from GitHub Releases."
    }

    Write-Host "[1/3] Starting local Control Plane on http://$BindAddr ..." -ForegroundColor White
    $env:ALLOPHONE_BIND = $BindAddr
    $cpProc = Start-Process -FilePath $ControlPlaneExe -WorkingDirectory $ScriptDir -PassThru -WindowStyle Minimized
    $StartedProcs += $cpProc

    # Wait briefly for /health to come up
    $healthy = $false
    for ($i = 0; $i -lt 15; $i++) {
        Start-Sleep -Milliseconds 400
        try {
            $resp = Invoke-RestMethod -Uri "http://$BindAddr/health" -TimeoutSec 2
            if ($resp.status -eq "ok") {
                $healthy = $true
                break
            }
        } catch {}
    }

    if ($healthy) {
        Write-Host "      Control Plane is ready at http://$BindAddr" -ForegroundColor Green
    } else {
        Write-Host "      Control Plane started (still initializing on http://$BindAddr)." -ForegroundColor Yellow
    }

    # 2. Start Python trainer worker (optional if Python is installed)
    $WorkerCandidates = @(
        (Join-Path $ScriptDir "worker.py"),
        (Join-Path $ScriptDir "..\..\workers\whisper-trainer\worker.py")
    )
    $WorkerPy = $WorkerCandidates | Where-Object { Test-Path $_ } | Select-Object -First 1
    $PythonCmd = Get-Command python -ErrorAction SilentlyContinue

    if ($WorkerPy -and $PythonCmd) {
        $workerArgs = @("`"$WorkerPy`"")
        if (-not $RealTraining) {
            $workerArgs += "--dry-run"
        }
        $modeText = if ($RealTraining) { "Real LoRA GPU/CPU Training" } else { "Dry-Run Verification Mode" }
        Write-Host "[2/3] Starting Whisper trainer worker ($modeText)..." -ForegroundColor White
        $env:ALLOPHONE_CONTROL_PLANE = "http://$BindAddr"
        $workerProc = Start-Process -FilePath $PythonCmd.Source -ArgumentList $workerArgs -WorkingDirectory $ScriptDir -PassThru -WindowStyle Minimized
        $StartedProcs += $workerProc
        Write-Host "      Trainer worker running (PID $($workerProc.Id))." -ForegroundColor Green
    } else {
        Write-Host "[2/3] Python 3 not found — skipping optional v0.2 trainer worker." -ForegroundColor Yellow
        Write-Host "      (v0.1 Voice Commands and the Control Plane work normally without Python.)" -ForegroundColor DarkGray
    }

    # 3. Launch installed Allophone desktop application
    if (-not $NoDesktop) {
        $DesktopCandidates = @(
            (Join-Path $env:LOCALAPPDATA "Allophone\allophone-desktop.exe"),
            (Join-Path $env:ProgramFiles "Allophone\allophone-desktop.exe"),
            (Join-Path $ScriptDir "allophone-desktop.exe"),
            (Join-Path $ScriptDir "..\..\target\release\allophone-desktop.exe")
        )
        $DesktopExe = $DesktopCandidates | Where-Object { Test-Path $_ } | Select-Object -First 1

        if ($DesktopExe) {
            Write-Host "[3/3] Launching Allophone Desktop..." -ForegroundColor White
            Start-Process -FilePath $DesktopExe | Out-Null
            Write-Host "      Allophone Desktop launched." -ForegroundColor Green
        } else {
            Write-Host "[3/3] Allophone Desktop is not installed yet." -ForegroundColor Yellow
            Write-Host "      Install Allophone_0.1.0_x64-setup.exe from the GitHub Release, then open Allophone from the Start Menu." -ForegroundColor Yellow
        }
    }

    Write-Host ""
    Write-Host "Allophone local services are running." -ForegroundColor Cyan
    Write-Host "Press ENTER in this window when you are done to stop the Control Plane and Worker." -ForegroundColor White
    Read-Host | Out-Null
}
finally {
    Stop-ManagedProcesses
}
