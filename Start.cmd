@echo off
cd /d "%~dp0"
if exist "obsidian-0.8.exe" (
  obsidian-0.8.exe
) else (
  cargo run --locked
)
if errorlevel 1 pause
