@echo off
setlocal
chcp 65001 >nul
cd /d "%~dp0"
title SaveManager - build

rem Dossier de sortie de l'exe : celui de ce .bat (D:\Fork\SaveManager-VI).
rem Pour le changer :  set "OUT_DIR=C:\autre\dossier\"   (avec le \ final)
set "OUT_DIR=%~dp0"

rem Usage :  build.bat           -> compile et copie SaveManager.exe
rem          build.bat test      -> lance d'abord les tests
rem          build.bat nopause   -> ne s'arrete pas a la fin (scripts)

where cargo >nul 2>nul
if errorlevel 1 (
    echo [ERREUR] cargo introuvable. Installe Rust : https://rustup.rs
    goto :fail
)

if /i "%~1"=="test" (
    echo === Tests ===
    cargo test
    if errorlevel 1 goto :fail
)

echo === Build release ===
cargo build --release
if errorlevel 1 goto :fail

if not exist "%OUT_DIR%" mkdir "%OUT_DIR%"
copy /y "target\release\SaveManager.exe" "%OUT_DIR%SaveManager.exe" >nul
if errorlevel 1 (
    echo [ERREUR] Impossible de copier l'exe : SaveManager.exe est peut-etre ouvert. Ferme-le puis relance.
    goto :fail
)

echo.
echo [OK] %OUT_DIR%SaveManager.exe
if /i not "%~1"=="nopause" if /i not "%~2"=="nopause" pause
exit /b 0

:fail
echo.
echo [ECHEC] Le build s'est arrete.
if /i not "%~1"=="nopause" if /i not "%~2"=="nopause" pause
exit /b 1
