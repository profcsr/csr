@echo off
rem Your own values for PLAY-CSR.cmd (and TOOLS-CSR.cmd): copy this file as play-local.cmd beside PLAY-CSR.cmd (it stays out of the
rem repository) and fill it in. The csr folder then holds: bin\, PLAY-CSR.cmd, TOOLS-CSR.cmd, play-csr.ps1, play-progress.ps1,
rem play-local.cmd; data\, cache\, logs\, save-backups\ and log-zips\ are made by the first start.
rem
rem The folder of your game files (the one with MicrosoftGame.Config):
set "CSR_GAME_DIR=X:\path\to\your\game"
rem
rem Optional: a folder with a new build (csr_native.dll, and csr-native.exe / csr-starter.exe / csr-pack.exe when there) that
rem PLAY-CSR.cmd copies into bin\ first (always to the same place: the driver keeps compiled work by the program's path):
rem set "CSR_BUILD_DIR=X:\path\to\build"
rem
rem Optional: threads for the shader compile before play. 1 = all but two (the default: the PC stays usable); a number = that many,
rem for example all of a 12-thread CPU (faster, the PC is busy meanwhile). TOOLS-CSR.cmd offers both for a compile by hand.
rem set "CSR_COMPILE_THREADS=12"
rem
rem Optional, a pad read through SDL3: the folder of its SDL3.dll, and the pad's mapping.
rem Example: a third-party pad in Switch mode (USB 057E:2009), bottom button = confirm (A/B and X/Y swapped from that layout):
rem set "CSR_SDL_DIR=X:\path\to\folder\with\SDL3"
rem set "SDL_GAMECONTROLLERCONFIG=0300fde27e0500000920000033036803,Nintendo Switch Pro Controller,a:b1,b:b0,x:b3,y:b2,back:b4,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,dpup:h0.1,guide:b5,leftshoulder:b9,leftstick:b7,lefttrigger:a4,leftx:a0,lefty:a1,rightshoulder:b10,rightstick:b8,righttrigger:a5,rightx:a2,righty:a3,start:b6,misc1:b11,crc:e2fd,"
