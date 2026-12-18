@echo off
REM Wrapper pour `npm run tauri <args>` : charge l'environnement MSVC
REM (vcvars64) avant d'invoquer le CLI Tauri, afin que cargo trouve cl.exe
REM depuis n'importe quel terminal (PowerShell, cmd, etc.).
REM Chemin BuildTools en priorite (machine de dev), sinon vswhere
REM localise n'importe quelle edition VS2022 (CI GitHub = Enterprise).
set "VCVARS=C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat"
if not exist "%VCVARS%" (
    for /f "usebackq tokens=*" %%i in (`"%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -find VC\Auxiliary\Build\vcvars64.bat 2^>nul`) do set "VCVARS=%%i"
)
if exist "%VCVARS%" (
    call "%VCVARS%" >nul
) else (
    echo [dev-tauri] vcvars64.bat introuvable — poursuite sans env MSVC.
)
cd /d "%~dp0..\.."
REM Secrets de build locaux (gitignore) — ex. credentials OAuth Google
REM injectes via AURALYNE_GOOGLE_CLIENT_ID/_SECRET pour l'exe installe.
if exist "%~dp0..\..\dev-tauri.local.bat" call "%~dp0..\..\dev-tauri.local.bat"
npx tauri %*
exit /b %errorlevel%
