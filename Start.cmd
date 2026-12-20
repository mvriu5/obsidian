@echo off
title OBSIDIAN  -  Practice Server  /  0.27
cd /d "%~dp0"
if exist "obsidian-0.27.exe" (
  obsidian-0.27.exe
) else (
  cargo run --locked
)
if errorlevel 1 pause
