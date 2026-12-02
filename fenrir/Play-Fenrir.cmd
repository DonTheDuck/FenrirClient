@echo off
rem Double-click to start Fenrir Client. Runs Play-Fenrir.ps1 beside this file.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0Play-Fenrir.ps1" %*
