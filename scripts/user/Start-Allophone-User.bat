@echo off
title Allophone — User Launcher
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0Start-Allophone-User.ps1" %*
if errorlevel 1 (
    echo.
    echo Allophone exited with an error. Press any key to close...
    pause >nul
)
