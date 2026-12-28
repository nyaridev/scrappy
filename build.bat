@echo off
rem Builds Scrappy for Windows into release\: the installer and the browser extension's zips for Chrome, Brave, Edge
rem and Firefox, for a local try and for the release workflow, which signs the installer (ADR-0044). macOS and Linux are
rem built on GitHub: push a v* tag (.github/workflows/release.yml). Needs Rust, Node, pnpm, Python and NSIS
rem (nsis.sourceforge.io).
setlocal
cd /d "%~dp0"

set "NSIS=%ProgramFiles(x86)%\NSIS\makensis.exe"
if not exist "%NSIS%" (
  echo NSIS isn't installed: get it from nsis.sourceforge.io, then run this again.
  goto :fail
)
python -B scripts\test-installer.py "%NSIS%" || goto :fail
for /f "tokens=2 delims== " %%v in ('findstr /b /c:"version = " Cargo.toml') do set "VERSION=%%~v"

cargo build --locked --release -p scrappy -p scrappy-host --features scrappy/installed || goto :fail
if not exist release mkdir release
"%NSIS%" /V2 /INPUTCHARSET UTF8 "/DVERSION=%VERSION%" "/DPROGRAM=%CD%\target\release\scrappy.exe" ^
  "/DHOST=%CD%\target\release\scrappy-host.exe" "/DOUTPUT=%CD%\release\Scrappy_%VERSION%_x64-setup.exe" ^
  build\installer.nsi || goto :fail

call pnpm install --frozen-lockfile || goto :fail
call pnpm -C extension zip || goto :fail
call pnpm -C extension zip:firefox || goto :fail
copy /y extension\.output\scrappy-extension-%VERSION%-chrome.zip release\ >nul || goto :fail
copy /y extension\.output\scrappy-extension-%VERSION%-firefox.zip release\ >nul || goto :fail

echo.
echo Built in release\:
dir /b release
exit /b 0

:fail
echo Build failed.
if not defined CI pause
exit /b 1
