@echo off
setlocal EnableExtensions
rem Removes the MiniDocViewer .docx registration created by Set-As-Default-DOCX.bat.
rem Double-click this file from the same folder as MiniDocViewer.exe.
rem No administrator rights are required.

reg delete "HKCU\Software\Classes\MiniDocViewer.docx" /f >nul 2>&1
reg delete "HKCU\Software\Classes\.docx\OpenWithProgids" /v "MiniDocViewer.docx" /f >nul 2>&1
reg delete "HKCU\Software\Classes\Applications\MiniDocViewer.exe" /f >nul 2>&1
reg delete "HKCU\Software\RegisteredApplications" /v "MiniDocViewer" /f >nul 2>&1
reg delete "HKCU\Software\MiniDocViewer" /f >nul 2>&1

echo.
echo MiniDocViewer was removed from the current user's .docx Open with list.
echo If Windows still opens .docx files with MiniDocViewer, choose another app
echo in Settings ^> Apps ^> Default apps.
echo.
pause
