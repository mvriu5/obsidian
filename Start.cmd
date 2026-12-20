@echo off
setlocal
if not defined OBSIDIAN_OFFLINE_SKINS set "OBSIDIAN_OFFLINE_SKINS=1"
set "OBSIDIAN_SUPERVISED=1"
title OBSIDIAN  -  Practice Server  /  0.30
cd /d "%~dp0"
:run
if exist "obsidian-0.30.exe" (
  obsidian-0.30.exe
) else (
  cargo run --locked
)
if "%errorlevel%"=="75" goto run
if errorlevel 1 pause
