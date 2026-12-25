@echo off
rem TOOLS-CSR.cmd: csr's tools for the PLAY-CSR.cmd folder, all in this window (nothing opens: no Explorer, no editor, no browser).
rem Put it beside PLAY-CSR.cmd and play-csr.ps1.
rem   Shaders   compile now with all threads or with two spare; compile everything again (bin\prepared.id set aside)
rem   Logs      live log tail of the newest session (all lines, or only warnings and errors); a log zip (logs, settings, build facts;
rem             no saves) in log-zips\
rem   Saves     a save backup now; put a backup back (it takes a fresh backup of what is there first)
rem   Other     header + pre-flight checks only (starts nothing); the last runs (play-history.log)
setlocal EnableExtensions
set "ROOT=%~dp0"
if "%ROOT:~-1%"=="\" set "ROOT=%ROOT:~0,-1%"
set "BIN=%ROOT%\bin"
set "HELPER=%ROOT%\play-csr.ps1"
if not exist "%HELPER%" (echo csr: play-csr.ps1 is not beside this file ^(copy it from tools\^). & pause & exit /b 1)
set "COMMON=-Root "%ROOT%" -Bin "%BIN%" -LogDir "%ROOT%\logs" -DataDir "%ROOT%\data" -BackupDir "%ROOT%\save-backups""

:menu
set "RUNNING=no"
tasklist /FI "IMAGENAME eq csr.exe" 2>nul | find /I "csr.exe" >nul && set "RUNNING=YES"
title csr - tools
cls
echo.
echo  ==============================================================================================
echo   csr tools   %ROOT%     game running: %RUNNING%
echo  ==============================================================================================
echo.
echo   Shaders
echo     1   Compile now, all %NUMBER_OF_PROCESSORS% threads      ^(fastest; the PC is busy meanwhile^)
echo     2   Compile now, two threads spare  ^(slower; the PC stays usable^)
echo     3   Compile everything again        ^(sets bin\prepared.id aside, then 1^)
echo   Logs
echo     4   Live log tail, all lines        ^(newest session; q or Esc ends^)
echo     5   Live log tail, warnings + errors
echo     6   Make a log zip                  ^(logs, settings, build facts; no saves^)
echo   Saves
echo     7   Make a save backup now
echo     8   Put a save backup back          ^(takes a fresh backup of what is there first^)
echo   Other
echo     9   Header and pre-flight checks only ^(starts nothing^)
echo    10   The last runs                   ^(play-history.log^)
echo.
echo     0   Quit
echo.
set "PICK="
set /p "PICK=  Choose: "
if "%PICK%"=="0" exit /b 0
if "%PICK%"=="1" goto pre_all
if "%PICK%"=="2" goto pre_spare
if "%PICK%"=="3" goto pre_again
if "%PICK%"=="4" goto tail_all
if "%PICK%"=="5" goto tail_problems
if "%PICK%"=="6" goto zip
if "%PICK%"=="7" goto backup
if "%PICK%"=="8" goto restore
if "%PICK%"=="9" goto check
if "%PICK%"=="10" goto history
goto menu

:pre_all
if "%RUNNING%"=="YES" goto busy
setlocal & set "CSR_COMPILE_THREADS=%NUMBER_OF_PROCESSORS%"
call "%ROOT%\PLAY-CSR.cmd" prepare
endlocal
goto back
:pre_spare
if "%RUNNING%"=="YES" goto busy
setlocal & set "CSR_COMPILE_THREADS=1"
call "%ROOT%\PLAY-CSR.cmd" prepare
endlocal
goto back
:pre_again
if "%RUNNING%"=="YES" goto busy
if exist "%BIN%\prepared.id" move /y "%BIN%\prepared.id" "%BIN%\prepared.id.old" >nul && echo csr: bin\prepared.id set aside as prepared.id.old.
goto pre_all

:tail_all
set "FILTER=all"
goto tail
:tail_problems
set "FILTER=problems"
:tail
set "NEWEST="
for /f "delims=" %%f in ('dir /b /o-d "%ROOT%\logs\session-*.log" 2^>nul ^| findstr /v /i "prepare"') do if not defined NEWEST set "NEWEST=%%f"
if not defined NEWEST (echo csr: no session log yet in %ROOT%\logs. & goto back)
powershell -NoProfile -ExecutionPolicy Bypass -File "%HELPER%" -Step tail %COMMON% -Log "%ROOT%\logs\%NEWEST%" -Filter %FILTER%
goto back

:zip
powershell -NoProfile -ExecutionPolicy Bypass -File "%HELPER%" -Step zip %COMMON%
goto back
:backup
powershell -NoProfile -ExecutionPolicy Bypass -File "%HELPER%" -Step backup %COMMON% -Mode manual
goto back
:restore
if "%RUNNING%"=="YES" goto busy
powershell -NoProfile -ExecutionPolicy Bypass -File "%HELPER%" -Step restore %COMMON%
goto back
:check
call "%ROOT%\PLAY-CSR.cmd" check
goto back
:history
powershell -NoProfile -ExecutionPolicy Bypass -File "%HELPER%" -Step history %COMMON%
goto back

:busy
echo.
echo csr: the game ^(csr.exe^) is running: close it first.
:back
echo.
pause
goto menu
