@echo off
setlocal EnableExtensions
rem Removes the ChibiDoc registration created by Set-As-Default-ChibiDoc.bat.
rem Double-click this file from the same folder as ChibiDoc.exe.
rem No administrator rights are required.

for %%E in (.docx .odt .rtf .md .doc) do (
  reg delete "HKCU\Software\Classes\%%E\OpenWithProgids" /v "ChibiDoc.Document" /f >nul 2>&1
)
reg delete "HKCU\Software\Classes\ChibiDoc.Document" /f >nul 2>&1
reg delete "HKCU\Software\Classes\Applications\ChibiDoc.exe" /f >nul 2>&1
reg delete "HKCU\Software\RegisteredApplications" /v "ChibiDoc" /f >nul 2>&1
reg delete "HKCU\Software\ChibiDoc" /f >nul 2>&1

echo.
echo ChibiDoc was removed from the current user's Open with list
echo for .docx, .odt, .rtf, .md, and .doc files.
echo If Windows still opens those files with ChibiDoc, choose another app
echo in Settings ^> Apps ^> Default apps.
echo.
pause
