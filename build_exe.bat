@echo off
setlocal EnableExtensions
title Build GpuRoute.exe
cd /d "%~dp0"

if not exist ".venv\Scripts\python.exe" (
    echo [ERROR] Run run.bat first to create the virtual environment.
    pause
    exit /b 1
)

".venv\Scripts\python.exe" -m pip install -r requirements-build.txt -i https://pypi.tuna.tsinghua.edu.cn/simple
if errorlevel 1 (
    ".venv\Scripts\python.exe" -m pip install -r requirements-build.txt
    if errorlevel 1 (
        echo [ERROR] Dependency installation failed.
        pause
        exit /b 1
    )
)

set "QT_QPA_PLATFORM=offscreen"
".venv\Scripts\python.exe" -m unittest discover -s tests -v
if errorlevel 1 exit /b 1
".venv\Scripts\python.exe" scripts\smoke_test.py
if errorlevel 1 exit /b 1

".venv\Scripts\pyinstaller.exe" --noconfirm --clean --onefile --windowed --name GpuRoute --icon "assets\icon.ico" --add-data "assets;assets" --hidden-import=PySide6.QtSvg main.py
if errorlevel 1 (
    echo [ERROR] PyInstaller build failed.
    pause
    exit /b 1
)

".venv\Scripts\python.exe" scripts\smoke_test.py dist\GpuRoute.exe
if errorlevel 1 (
    echo [ERROR] Packaged application smoke test failed.
    pause
    exit /b 1
)

echo.
echo Build complete! Output: dist\GpuRoute.exe
pause
