@echo off
rem ==============================================================================================================================
rem  PLAY-CSR.cmd - csr daily start in the PLAY-script style
rem ==============================================================================================================================
rem  Put this file in the csr folder (beside bin\), with play-csr.ps1, play-progress.ps1 and TOOLS-CSR.cmd from tools\ beside it.
rem  Your own values (game folder, build folder, pad mapping) go in play-local.cmd beside it; see tools\play-local.example.cmd.
rem  Nothing here is a csr default: csr's defaults are a Series S/X preset with frame generation off; the lines under
rem  "your profile" are your daily choices on top of it.
rem
rem    PLAY-CSR.cmd           checks, puts the build in bin\, compiles every pipeline first when the build, its pack or the D3D12
rem                           runtime is new, backs up the saves, starts the game, waits for it and says how the run ended.
rem    PLAY-CSR.cmd prepare   compiles only and ends (the title does not run).
rem    PLAY-CSR.cmd check     header, checks and settings only; starts nothing.
rem    TOOLS-CSR.cmd          precompile (all threads or two spare), log tail, log zip, save backup and restore, the last runs.
rem
rem  A start, in order:
rem    1. header: build, short hashes of the program files, the pack's card kind and key, card + driver (Windows/WMI), CPU/RAM/Windows
rem    2. pre-flight: files, game folder, D3D12 Agility SDK, FSR/XeSS DLLs (and what settings.ini asks of them), compiled state
rem       (bin\prepared.id), another copy or build running, AnyDesk/Parsec, Developer Mode on AMD, an administrator window, free
rem       disk/RAM, the AMD shader cache's size, the last run's device-loss note (logs\safe-start.note, logs\gpu-lost.marker)
rem    3. the settings.ini rows that apply (picture, frame generation; which switch wins over a row) and the switches of this start
rem    4. compile, when needed, with live progress (play-progress.ps1): the game starts only when every pipeline is compiled
rem    5. a fresh backup of the saves + settings (save-backups\csr-<date>-<time>, the newest 10 kept)
rem    6. play: THIS WINDOW WAITS for the game (leave it open: it writes the report)
rem    7. report: time played, exit code, device loss / gpu-lost.marker / safe-start.note, Windows' Application Error record, the
rem       display driver's, crash dumps, fps and frame generation counters, the last ERROR lines, where the logs are; one line per
rem       run in play-history.log. The window waits for a key only when something went wrong; else it closes after 15 s.
setlocal EnableExtensions
set "ROOT=%~dp0"
if "%ROOT:~-1%"=="\" set "ROOT=%ROOT:~0,-1%"
set "BIN=%ROOT%\bin"
set "HELPER=%ROOT%\play-csr.ps1"
set "PROGRESS=%ROOT%\play-progress.ps1"
set "LABEL=csr"
if exist "%ROOT%\play-local.cmd" call "%ROOT%\play-local.cmd"
if not defined CSR_GAME_DIR (echo csr: set CSR_GAME_DIR in play-local.cmd ^(the folder of your game files^). & pause & exit /b 1)
rem Compile threads: 1 = all but two (the PC stays usable), as before; a number = that many (CSR_COMPILE_THREADS in play-local.cmd).
if not defined CSR_COMPILE_THREADS set "CSR_COMPILE_THREADS=1"

set "MODE=play"
if /I "%~1"=="prepare" set "MODE=prepare"
if /I "%~1"=="check" set "MODE=check"
title csr - %MODE%

if /I "%MODE%"=="check" goto running_ok
tasklist /FI "IMAGENAME eq csr.exe" 2>nul | find /I "csr.exe" >nul && (echo csr: the game is already running. Close it first. & pause & exit /b 1)
tasklist /FI "IMAGENAME eq csr.exe" 2>nul | find /I "csr.exe" >nul && (echo csr: another build of the engine is running. Close it first. & pause & exit /b 1)

rem ---- the build: copied to the same place every time (the driver keeps half of what it compiles for the program's path) ----
if defined CSR_BUILD_DIR (
  if not exist "%CSR_BUILD_DIR%\csr_native.dll" (echo csr: CSR_BUILD_DIR has no csr_native.dll: %CSR_BUILD_DIR% & pause & exit /b 1)
  for %%f in (csr_native.dll csr-native.exe csr-starter.exe csr-pack.exe csr.exe) do if exist "%CSR_BUILD_DIR%\%%f" (
    copy /y "%CSR_BUILD_DIR%\%%f" "%BIN%\%%f" >nul || (echo csr: could not put %%f in bin\. & pause & exit /b 1)
  )
)
:running_ok
for %%f in (csr.exe csr_native.dll render.pack D3D12\D3D12Core.dll) do if not exist "%BIN%\%%f" (echo csr: bin\%%f is missing ^(the launcher's Shaders step or csr-starter prepare makes csr.exe and render.pack^). & pause & exit /b 1)

rem ---- folders ----
set "HUSTLER_GAME_DIR=%CSR_GAME_DIR%"
set "HUSTLER_DATA_DIR=%ROOT%\data"
set "HUSTLER_CACHE_DIR=%ROOT%\cache"
set "HUSTLER_PC_RENDER_PACK=%BIN%\render.pack"
if not exist "%ROOT%\logs" mkdir "%ROOT%\logs"
for /f %%t in ('powershell -NoProfile -Command "Get-Date -Format yyyyMMdd-HHmm"') do set "STAMP=%%t"

rem ---- the preset (csr's default) and what is never on ----
set "HUSTLER_CONSOLE=series-x"
set "HUSTLER_RESOLUTION=1920x1080"

rem ---- your profile (your larp daily choices; each line can be deleted on its own) ----
rem pace and picture
set "HUSTLER_FRAME_RATE=30"
set "HUSTLER_DISPLAY_MODE=borderless"
set "HUSTLER_UPSCALER=fsr"
set "HUSTLER_UPSCALER_SCALE=balanced"
set "HUSTLER_ANISO=16"
set "HUSTLER_DRAW_DISTANCE=70%%"
set "HUSTLER_CROWD_DENSITY=75%%"
set "HUSTLER_TRAFFIC_DENSITY=75%%"
set "HUSTLER_NO_VIGNETTE=1"
set "HUSTLER_NO_AIM_VIGNETTE=1"
set "HUSTLER_NO_HEAT_HAZE=1"
rem motion blur off: the game's own option (its settings file in data\, kept from your larp saves), or F1 Motion blur = off once
rem frame generation: XeSS 2x (off is the csr default; delete these two lines for none)
set "HUSTLER_FRAME_GENERATION=2x"
set "HUSTLER_FRAME_GENERATOR=xess"
rem films before the world left out
set "HUSTLER_SKIP_INTRO=1"
rem input: Shift latches the run, both sticks switch first person (keys by their place and the PS5 feel are on by default)
set "LARP_SHIFT_SPRINT_TOGGLE=1"
set "LARP_PAD_FIRST_PERSON=stick_clicks"
rem a pad read through SDL3: CSR_SDL_DIR is the folder of SDL3.dll, SDL_GAMECONTROLLERCONFIG its mapping (both in play-local.cmd)
if defined CSR_SDL_DIR set "HUSTLER_SDL_PATH=%CSR_SDL_DIR%"
rem Crash reports name the command on a device removal (small cost; off by default, on here to see where the card was).
set "HUSTLER_D3D12_DRED=1"

rem ---- 1-3. header, pre-flight checks, the settings that apply; it also writes the compile key ----
set "NOW="
set "KEYFILE=%TEMP%\csr-play-key-%RANDOM%%RANDOM%.txt"
if not exist "%HELPER%" (echo csr: play-csr.ps1 is not beside this file: only the plain checks run. & call :key & goto checked)
powershell -NoProfile -ExecutionPolicy Bypass -File "%HELPER%" -Step check -Root "%ROOT%" -Bin "%BIN%" -LogDir "%ROOT%\logs" -BackupDir "%ROOT%\save-backups" -Label "%LABEL%" -Mode %MODE% -KeyOut "%KEYFILE%"
set "RC=%ERRORLEVEL%"
if "%RC%"=="1" (
  echo.
  echo csr: a pre-flight check FAILED ^(the [FAIL] lines above^): nothing was started.
  del "%KEYFILE%" 2>nul
  pause
  exit /b 1
)
if "%RC%"=="3" (
  choice /C YN /T 30 /D N /M "csr: this window runs as administrator, with an empty driver cache. Start anyway"
  if errorlevel 2 (del "%KEYFILE%" 2>nul & exit /b 1)
)
if "%RC%"=="0" if exist "%KEYFILE%" set /p NOW=<"%KEYFILE%"
if "%RC%"=="3" if exist "%KEYFILE%" set /p NOW=<"%KEYFILE%"
del "%KEYFILE%" 2>nul
if not defined NOW (echo csr: the check script did not finish ^(exit %RC%^): the plain checks run. & call :key)
:checked
if not defined NOW (echo csr: the compile key could not be made. & pause & exit /b 1)
if /I "%MODE%"=="check" exit /b 0

rem ---- 4. never compile in play: every pipeline first, when this build, its pack or the runtime is new ----
rem (bin\prepared.id: SHA-256 of csr.exe, csr_native.dll, render.pack, render.pack.key, render.pipelines, D3D12Core.dll; "none" for one
rem that is not there.)
set "ID=%BIN%\prepared.id"
set "WAS="
if exist "%ID%" set /p WAS=<"%ID%"
if /I "%MODE%"=="prepare" set "WAS=prepare asked"
if not "%WAS%"=="%NOW%" (
  echo.
  echo csr: COMPILING SHADERS before play ^(this build or its pack is new^). The game starts when it is done.
  set "LOG=%ROOT%\logs\session-%STAMP%-prepare.log"
  call :prepare || (echo csr: shader compile did not finish, so the game is not started. Log: %ROOT%\logs\session-%STAMP%-prepare.log & pause & exit /b 1)
  >"%ID%" echo %NOW%
)
if /I "%MODE%"=="prepare" (echo csr: every pipeline is compiled. PLAY-CSR.cmd starts the game without compiling. & exit /b 0)

rem ---- 5. a fresh backup of the saves and settings, right before the start ----
ver >nul
if exist "%HELPER%" powershell -NoProfile -ExecutionPolicy Bypass -File "%HELPER%" -Step backup -Root "%ROOT%" -Bin "%BIN%" -LogDir "%ROOT%\logs" -BackupDir "%ROOT%\save-backups" -Mode play
if errorlevel 1 (
  choice /C YN /M "csr: the save backup did not finish, see above. Start without it"
  if errorlevel 2 exit /b 1
)

rem ---- 6. play: this window waits for the game ----
set "HUSTLER_LOG_FILE=%ROOT%\logs\session-%STAMP%.log"
rem keep the newest 10 sessions
powershell -NoProfile -Command "Get-ChildItem '%ROOT%\logs\session-*.log' | Sort-Object LastWriteTime -Descending | Select-Object -Skip 10 | Remove-Item -ErrorAction SilentlyContinue"
if not exist "%HELPER%" if exist "%ROOT%\logs\safe-start.note" echo csr: the last run lost the card or stood still ^(logs\safe-start.note^); the launcher offers a safe start.
set "STARTED="
for /f "usebackq delims=" %%t in (`powershell -NoProfile -Command "Get-Date -Format o"`) do set "STARTED=%%t"
echo.
echo csr: starting the game. Log: %HUSTLER_LOG_FILE%
echo csr: LEAVE THIS WINDOW OPEN: when the game ends it says how the run went ^(it closes by itself when all went well^).
cd /d "%BIN%"
rem (Started from its own path and waited for: the driver keeps half of what it compiles for the program's path.)
"%BIN%\csr.exe"
set "GAMERC=%ERRORLEVEL%"
cd /d "%ROOT%"

rem ---- 7. report ----
if not exist "%HELPER%" (echo csr: the game ended, exit code %GAMERC%. Log: %HUSTLER_LOG_FILE% & pause & exit /b 0)
powershell -NoProfile -ExecutionPolicy Bypass -File "%HELPER%" -Step report -Kind play -Root "%ROOT%" -Bin "%BIN%" -LogDir "%ROOT%\logs" -BackupDir "%ROOT%\save-backups" -Label "%LABEL%" -Started "%STARTED%" -ExitCode %GAMERC% -Log "%HUSTLER_LOG_FILE%" -NoCopy
if errorlevel 1 (
  echo.
  pause
  endlocal
  exit /b 1
)
echo.
timeout /t 15
endlocal
exit /b 0

rem The plain compile key, when the helper is not there or failed (the same six hashes in the same order, "none" for a missing one).
:key
set "NOW="
for /f "usebackq delims=" %%h in (`powershell -NoProfile -Command "($( '%BIN%\csr.exe','%BIN%\csr_native.dll','%BIN%\render.pack','%BIN%\render.pack.key','%BIN%\render.pipelines','%BIN%\D3D12\D3D12Core.dll' | ForEach-Object { if (Test-Path -LiteralPath $_) { (Get-FileHash -LiteralPath $_ -Algorithm SHA256).Hash } else { 'none' } } ) -join ' ')"`) do set "NOW=%%h"
exit /b 0

:prepare
setlocal
set "HUSTLER_LOG_FILE=%LOG%"
set "HUSTLER_PC_RENDER_COMPILE=%CSR_COMPILE_THREADS%"
set "STARTED="
for /f "usebackq delims=" %%t in (`powershell -NoProfile -Command "Get-Date -Format o"`) do set "STARTED=%%t"
echo csr: compiling with %CSR_COMPILE_THREADS% thread^(s^) ^(1 = all but two^). Log: %LOG%
if exist "%PROGRESS%" start "" /b powershell -NoProfile -ExecutionPolicy Bypass -File "%PROGRESS%" -Log "%LOG%" -Threads "%CSR_COMPILE_THREADS%"
pushd "%BIN%"
"%BIN%\csr.exe"
set "PRC=%ERRORLEVEL%"
popd
rem (A few seconds for the progress line to finish before the next lines.)
ping -n 5 127.0.0.1 >nul
findstr /C:"every pipeline is compiled and there is nothing else to do" "%LOG%" >nul
if errorlevel 1 (
  if exist "%HELPER%" powershell -NoProfile -ExecutionPolicy Bypass -File "%HELPER%" -Step report -Kind prepare -Root "%ROOT%" -Bin "%BIN%" -LogDir "%ROOT%\logs" -BackupDir "%ROOT%\save-backups" -Label "%LABEL%" -Started "%STARTED%" -ExitCode %PRC% -Log "%LOG%" -NoCopy
  endlocal & exit /b 1
)
endlocal & exit /b 0
