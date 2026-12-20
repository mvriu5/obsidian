@echo off
cd /d "%~dp0"
if exist "obsidian-0.9.exe" (
  obsidian-0.9.exe
) else (
  cargo run --locked
)
if errorlevel 1 pause
