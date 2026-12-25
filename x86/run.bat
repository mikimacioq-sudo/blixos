@echo off
if not exist "%~dp0blix-os.img" (
    python "%~dp0build.py"
    if errorlevel 1 exit /b %errorlevel%
)
"C:\Program Files\Oracle\VirtualBox\VBoxManage.exe" startvm "Blix OS"
if errorlevel 1 (
    echo.
    echo Blad uruchamiania VirtualBox. Nacisnij dowolny klawisz...
    pause >nul
)
