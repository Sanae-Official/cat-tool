@echo off
setlocal EnableExtensions

echo ================================================
echo   cat-tool v0.1.0 - One-Click Installer (Win64)
echo ================================================
echo.

set "SRC_DIR=%~dp0"
set "SRC_EXE=%SRC_DIR%cat-tool.exe"
if not exist "%SRC_EXE%" (
    if exist "%SRC_DIR%target\release\cat-tool.exe" (
        set "SRC_EXE=%SRC_DIR%target\release\cat-tool.exe"
    ) else (
        echo [ERROR] cat-tool.exe not found next to install.bat.
        echo Please download the release zip or run 'cargo build --release' first.
        pause
        exit /b 1
    )
)

set "INSTALL_DIR=%LOCALAPPDATA%\cat-tool"
if not exist "%INSTALL_DIR%" mkdir "%INSTALL_DIR%"

copy /Y "%SRC_EXE%" "%INSTALL_DIR%\cat-tool.exe" >nul
if errorlevel 1 (
    echo [ERROR] Failed to copy cat-tool.exe to %INSTALL_DIR%
    pause
    exit /b 1
)

if exist "%SRC_DIR%PROMPT_FOR_YOUR_CAT.md" copy /Y "%SRC_DIR%PROMPT_FOR_YOUR_CAT.md" "%INSTALL_DIR%\PROMPT_FOR_YOUR_CAT.md" >nul
if exist "%SRC_DIR%mcp-config.example.json" copy /Y "%SRC_DIR%mcp-config.example.json" "%INSTALL_DIR%\mcp-config.example.json" >nul
if exist "%SRC_DIR%register_mcp.py" copy /Y "%SRC_DIR%register_mcp.py" "%INSTALL_DIR%\register_mcp.py" >nul

powershell -NoProfile -ExecutionPolicy Bypass -Command ^
  "$d = $env:LOCALAPPDATA + '\cat-tool';" ^
  "$p = [Environment]::GetEnvironmentVariable('Path', 'User');" ^
  "if (-not $p) { $p = '' };" ^
  "$parts = $p -split ';' | Where-Object { $_ -ne '' };" ^
  "if ($parts -notcontains $d) {" ^
  "  [Environment]::SetEnvironmentVariable('Path', (($parts + $d) -join ';'), 'User');" ^
  "  Write-Host '[PATH] Added to User PATH:' $d" ^
  "} else {" ^
  "  Write-Host '[PATH] Already in User PATH:' $d" ^
  "}"

echo.
echo [VERIFY] Checking installed binary:
"%INSTALL_DIR%\cat-tool.exe" --version
echo.
echo [DONE] cat-tool installed to: %INSTALL_DIR%\cat-tool.exe
echo [TIP]  Open a new terminal and run: cat-tool --help
echo [TIP]  Want your AI assistant to use it? Paste PROMPT_FOR_YOUR_CAT.md!
echo.
pause
