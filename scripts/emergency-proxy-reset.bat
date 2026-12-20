@echo off
setlocal
echo NetShieldWin Notfall-Proxy-Reset wird ausgefuehrt...
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0emergency-proxy-reset.ps1"
if errorlevel 1 (
    echo FEHLER beim Zuruecksetzen des Systemproxys.
    pause
    exit /b 1
)
echo Fertig! Browser sollten sofort wieder Internetzugang haben.
pause
