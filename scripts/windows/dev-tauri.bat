@echo off
REM Wrapper pour `npm run tauri <args>` : charge l'environnement MSVC
REM (vcvars64) avant d'invoquer le CLI Tauri, afin que cargo trouve cl.exe
REM depuis n'importe quel terminal (PowerShell, cmd, etc.).
call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul
if errorlevel 1 (
    echo [dev-tauri] vcvars64.bat introuvable ou en echec.
    exit /b 1
)
cd /d "%~dp0..\.."
REM Secrets de build locaux (gitignore) — ex. credentials OAuth Google
REM injectes via AURALYNE_GOOGLE_CLIENT_ID/_SECRET pour l'exe installe.
if exist "%~dp0..\..\dev-tauri.local.bat" call "%~dp0..\..\dev-tauri.local.bat"
npx tauri %*
exit /b %errorlevel%
