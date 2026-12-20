@echo off
title OBSIDIAN  -  Practice Server  /  0.29
cd /d "%~dp0"
if exist "obsidian-0.29.exe" (
  obsidian-0.29.exe
) else (
  cargo run --locked
)
if errorlevel 1 pause
