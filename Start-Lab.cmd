@echo off
setlocal
cd /d "%~dp0"
node tools\lab\main.mjs --launch --open
if errorlevel 1 pause
