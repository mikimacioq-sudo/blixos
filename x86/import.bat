@echo off
python "%~dp0import.py" %*
if errorlevel 1 exit /b %errorlevel%
