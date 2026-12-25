@echo off
if not exist "%~dp0target\aarch64-unknown-none\release\blix-os-arm" (
    python "%~dp0build.py"
    if errorlevel 1 exit /b %errorlevel%
)
echo Uruchamianie Blix OS ARM64 w QEMU virt (wyjscie: Ctrl+A, potem X lub komenda poweroff)...
"C:\Program Files\qemu\qemu-system-aarch64.exe" -machine virt -cpu cortex-a53 -m 16M -nographic -kernel "%~dp0target\aarch64-unknown-none\release\blix-os-arm"
