@echo off
setlocal EnableExtensions
rem Removes the ChibiDoc .docx registration created by Set-As-Default-DOCX.bat.
rem Double-click this file from the same folder as ChibiDoc.exe.
rem No administrator rights are required.

reg delete "HKCU\Software\Classes\ChibiDoc.Document" /f >nul 2>&1
reg delete "HKCU\Software\Classes\.docx\OpenWithProgids" /v "ChibiDoc.Document" /f >nul 2>&1
reg delete "HKCU\Software\Classes\Applications\ChibiDoc.exe" /f >nul 2>&1
reg delete "HKCU\Software\RegisteredApplications" /v "ChibiDoc" /f >nul 2>&1
reg delete "HKCU\Software\ChibiDoc" /f >nul 2>&1

echo.
echo ChibiDoc was removed from the current user's .docx Open with list.
echo If Windows still opens .docx files with ChibiDoc, choose another app
echo in Settings ^> Apps ^> Default apps.
echo.
pause
