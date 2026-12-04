@echo off
setlocal
pushd "%~dp0" || exit /b 1

rem Separate Cargo directory: never overwrite the ordinary DXGI proxy.
set "CARGO_TARGET_DIR=%CD%\target-hosted"
set "DLL=target-hosted\x86_64-pc-windows-msvc\release\dxgi.dll"

echo Building VC Menu VI hosted mod (experimental Windows x64)...
cargo +stable build --release --target x86_64-pc-windows-msvc --features hosted-mod
if errorlevel 1 goto :failed

if not exist "%DLL%" goto :failed
copy /Y "%DLL%" "vc-menu-vi.dll" >nul
if errorlevel 1 goto :failed

echo Build complete: "%CD%\vc-menu-vi.dll"
popd
exit /b 0

:failed
echo Build or DLL copy failed. Do not use any existing root DLL as a new build. 1>&2
popd
exit /b 1
