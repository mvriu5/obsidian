@echo off
title OBSIDIAN  -  Online Test  /  0.30
setlocal
cd /d "%~dp0online-test" || exit /b 1
set "OBSIDIAN_VELOCITY_SECRET="
echo Obsidian - lokaler Kontotest 127.0.0.1:25566
echo Nutze einen angemeldeten Java-Client. Beenden mit obsidian stop.
"..\obsidian-0.30.exe"
if errorlevel 1 pause
