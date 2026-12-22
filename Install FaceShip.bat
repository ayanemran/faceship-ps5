@echo off
title FaceShip for PS5
wsl.exe -d Ubuntu-24.04 -- true >nul 2>&1
if errorlevel 1 (
  echo FaceShip is built inside Ubuntu 24.04, which Windows can run by itself ^(WSL^).
  echo It is not on this PC yet. Press a key to have Windows install it, or close this window.
  pause >nul
  wsl.exe --install -d Ubuntu-24.04
  echo.
  echo When Ubuntu has asked for a name and a password, close it and open this file again.
  echo If Windows asks for a restart, restart first.
  pause
  exit /b
)
wsl.exe -d Ubuntu-24.04 --cd "%~dp0." -- bash ./install.sh
pause
