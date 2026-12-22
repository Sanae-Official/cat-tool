@echo off
setlocal EnableExtensions

echo ================================================
echo   cat-tool - One-Click Uninstaller
echo ================================================
echo.

set "INSTALL_DIR=%LOCALAPPDATA%\cat-tool"

powershell -NoProfile -ExecutionPolicy Bypass -Command ^
  "$d = $env:LOCALAPPDATA + '\cat-tool';" ^
  "$p = [Environment]::GetEnvironmentVariable('Path', 'User');" ^
  "if ($p) {" ^
  "  $parts = $p -split ';' | Where-Object { $_ -ne '' -and $_ -ne $d };" ^
  "  [Environment]::SetEnvironmentVariable('Path', ($parts -join ';'), 'User');" ^
  "  Write-Host '[PATH] Removed from User PATH:' $d" ^
  "}"

if exist "%INSTALL_DIR%" (
    rmdir /S /Q "%INSTALL_DIR%"
    echo [DONE] Removed folder: %INSTALL_DIR%
) else (
    echo [INFO] Folder not found: %INSTALL_DIR%
)

echo.
pause
