# Registers DOCX Viewer in the Windows "Open with" list for .docx files.
# Windows 10/11 still require confirming the default app in Settings or via "Open with".
#
# Example:
#   powershell -ExecutionPolicy Bypass -File .\windows\register-docx-viewer.ps1 `
#     -ExePath "C:\Program Files\DocxViewer\docx-viewer.exe"

param(
    [Parameter(Mandatory = $true)]
    [string]$ExePath
)

$ErrorActionPreference = "Stop"
$exe = (Resolve-Path $ExePath).Path
if (-not (Test-Path $exe)) {
    throw "Executável não encontrado: $ExePath"
}

$progId = "DocxViewer.Document"
$command = "`"$exe`" `"%1`""

New-Item -Path "HKCU:\Software\Classes\$progId\shell\open\command" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\Classes\$progId" -Name "(default)" -Value "Documento Word (DOCX Viewer)"
Set-ItemProperty -Path "HKCU:\Software\Classes\$progId\shell\open\command" -Name "(default)" -Value $command

New-Item -Path "HKCU:\Software\Classes\$progId\DefaultIcon" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\Classes\$progId\DefaultIcon" -Name "(default)" -Value "$exe,0"

New-Item -Path "HKCU:\Software\Classes\.docx\OpenWithProgids" -Force | Out-Null
New-ItemProperty -Path "HKCU:\Software\Classes\.docx\OpenWithProgids" -Name $progId -PropertyType String -Value "" -Force | Out-Null

New-Item -Path "HKCU:\Software\Classes\Applications\docx-viewer.exe\shell\open\command" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\Classes\Applications\docx-viewer.exe\shell\open\command" -Name "(default)" -Value $command
New-Item -Path "HKCU:\Software\Classes\Applications\docx-viewer.exe\SupportedTypes" -Force | Out-Null
New-ItemProperty -Path "HKCU:\Software\Classes\Applications\docx-viewer.exe\SupportedTypes" -Name ".docx" -PropertyType String -Value "" -Force | Out-Null

Write-Host "DOCX Viewer registrado em Abrir com."
Write-Host "Para tornar padrão: botão direito no .docx > Abrir com > Escolher outro aplicativo > DOCX Viewer > Sempre."
Write-Host "Ou: Configurações > Aplicativos > Aplicativos padrão > .docx."
