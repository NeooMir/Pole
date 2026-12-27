@echo off
setlocal
set "CLANG64=C:\Users\harep\scoop\apps\msys2\current\clang64"
set "PATH=%CLANG64%\bin;%PATH%"
set "XDG_DATA_DIRS=%CLANG64%\share"
set "GSETTINGS_SCHEMA_DIR=%CLANG64%\share\glib-2.0\schemas"
cd /d "%~dp0"
if exist "target\release\pole.exe" (
    start "" "target\release\pole.exe" %*
) else (
    start "" "target\debug\pole.exe" %*
)
