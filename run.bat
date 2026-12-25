@echo off
setlocal EnableExtensions
title GpuRoute Launcher
cd /d "%~dp0"

set "PY_CMD="

where python >nul 2>nul
if not errorlevel 1 (
    python -c "import sys; raise SystemExit(0 if sys.version_info >= (3, 9) else 1)" >nul 2>nul
    if not errorlevel 1 set "PY_CMD=python"
)

if not defined PY_CMD (
    where py >nul 2>nul
    if not errorlevel 1 (
        py -3 -c "import sys; raise SystemExit(0 if sys.version_info >= (3, 9) else 1)" >nul 2>nul
        if not errorlevel 1 set "PY_CMD=py -3"
    )
)

if not defined PY_CMD (
    for /d %%D in ("%LOCALAPPDATA%\Programs\Python\Python3*" "C:\Python3*" "%ProgramFiles%\Python3*") do (
        if exist "%%~fD\python.exe" (
            "%%~fD\python.exe" -c "import sys; raise SystemExit(0 if sys.version_info >= (3, 9) else 1)" >nul 2>nul
            if not errorlevel 1 set "PY_CMD=\"%%~fD\python.exe\""
        )
    )
)

if not defined PY_CMD (
    echo [ERROR] Python 3.9+ was not found on this PC.
    echo.
    where winget >nul 2>nul
    if not errorlevel 1 (
        echo Press Y to auto-install Python 3.12 via winget, or any other key to exit.
        choice /c YN /n /m "Install Python 3.12 now? [Y/N]: "
        if errorlevel 2 goto :no_python
        winget install -e --id Python.Python.3.12 --accept-source-agreements --accept-package-agreements
        echo.
        echo Python installation finished. Please close this window and double-click run.bat again.
        pause
        exit /b 0
    )
:no_python
    echo Please download and install Python 3.12 from:
    echo   https://www.python.org/downloads/windows/
    echo IMPORTANT: Check "Add python.exe to PATH" during installation.
    pause
    exit /b 1
)

if not exist ".venv\Scripts\python.exe" (
    echo [1/3] Creating virtual environment...
    %PY_CMD% -m venv .venv
    if errorlevel 1 (
        echo [ERROR] Failed to create .venv.
        pause
        exit /b 1
    )
)

echo [2/3] Installing dependencies (PySide6, psutil)...
".venv\Scripts\python.exe" -m pip install -r requirements.txt -i https://pypi.tuna.tsinghua.edu.cn/simple
if errorlevel 1 (
    echo [WARN] Mirror failed, retrying default PyPI...
    ".venv\Scripts\python.exe" -m pip install -r requirements.txt
    if errorlevel 1 (
        echo [ERROR] Failed to install dependencies. Check your network connection.
        pause
        exit /b 1
    )
)

echo [3/3] Starting GpuRoute...
".venv\Scripts\python.exe" main.py
if errorlevel 1 (
    echo.
    echo [ERROR] GpuRoute exited with an error. Check the output above or gpuroute_error.log.
    pause
)
