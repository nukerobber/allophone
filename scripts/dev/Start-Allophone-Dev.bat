@echo off
title Allophone — Developer Stack Launcher
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0Start-Allophone-Dev.ps1" %*
if errorlevel 1 (
    echo.
    echo Allophone dev launcher exited with an error. Press any key to close...
    pause >nul
)
