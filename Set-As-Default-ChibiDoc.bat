@echo off
setlocal EnableExtensions
rem Registers ChibiDoc as a handler for .docx, .odt, .rtf, .md, and .doc.
rem Double-click this file from the same folder as ChibiDoc.exe.
rem No administrator rights are required.

set "EXE=%~dp0ChibiDoc.exe"
if not exist "%EXE%" (
  echo ChibiDoc.exe was not found next to this script.
  echo Extract the release ZIP and run this file from that folder.
  pause
  exit /b 1
)

set "PROGID=ChibiDoc.Document"

reg add "HKCU\Software\Classes\%PROGID%" /ve /d "Documento (ChibiDoc)" /f >nul
reg add "HKCU\Software\Classes\%PROGID%\DefaultIcon" /ve /d "\"%EXE%\",0" /f >nul
reg add "HKCU\Software\Classes\%PROGID%\shell\open\command" /ve /d "\"%EXE%\" \"%%1\"" /f >nul
reg add "HKCU\Software\Classes\Applications\ChibiDoc.exe\shell\open\command" /ve /d "\"%EXE%\" \"%%1\"" /f >nul
reg add "HKCU\Software\Classes\Applications\ChibiDoc.exe" /v "FriendlyAppName" /t REG_SZ /d "ChibiDoc" /f >nul
reg add "HKCU\Software\ChibiDoc\Capabilities" /v "ApplicationName" /t REG_SZ /d "ChibiDoc" /f >nul
reg add "HKCU\Software\ChibiDoc\Capabilities" /v "ApplicationDescription" /t REG_SZ /d "Leitor leve de documentos .docx, .odt, .rtf, .md e .doc" /f >nul
reg add "HKCU\Software\RegisteredApplications" /v "ChibiDoc" /t REG_SZ /d "Software\ChibiDoc\Capabilities" /f >nul

for %%E in (.docx .odt .rtf .md .doc) do (
  reg add "HKCU\Software\Classes\%%E\OpenWithProgids" /v "%PROGID%" /t REG_SZ /d "" /f >nul
  reg add "HKCU\Software\Classes\Applications\ChibiDoc.exe\SupportedTypes" /v "%%E" /t REG_SZ /d "" /f >nul
  reg add "HKCU\Software\ChibiDoc\Capabilities\FileAssociations" /v "%%E" /t REG_SZ /d "%PROGID%" /f >nul
)

echo.
echo ChibiDoc is registered for .docx, .odt, .rtf, .md, and .doc files for this Windows user.
echo.
echo Windows 10 and 11 protect the default app choice. If a document still opens
echo in another program:
echo   1. Right-click the file
echo   2. Choose Open with ^> Choose another app
echo   3. Select ChibiDoc and tick Always use this app
echo.
echo You can also pick ChibiDoc in Settings ^> Apps ^> Default apps.
echo.
pause
