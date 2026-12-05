@echo off
setlocal
pushd "%~dp0" || exit /b 1

rem Keep the output path predictable, even with a custom Cargo target dir.
set "CARGO_TARGET_DIR=%CD%\target"
set "DLL=target\x86_64-pc-windows-msvc\release\dxgi.dll"

echo Building VC Menu VI (Windows x64, release)...
cargo +stable build --release --target x86_64-pc-windows-msvc
if errorlevel 1 goto :failed

if not exist "%DLL%" goto :failed
copy /Y "%DLL%" "dxgi.dll" >nul
if errorlevel 1 goto :failed

echo Build complete: "%CD%\dxgi.dll"
popd
pause
exit /b 0

:failed
echo Build or DLL copy failed. Do not use any existing root DLL as a new build. 1>&2
popd
pause
exit /b 1
