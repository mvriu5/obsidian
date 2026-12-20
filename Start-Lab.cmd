@echo off
setlocal
cd /d "%~dp0"
node tools\lab\main.mjs --launch --dashboard --open
if errorlevel 1 pause
