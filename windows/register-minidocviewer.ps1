# Registers MiniDocViewer in the Windows "Open with" list for .docx files.
# Windows 10/11 still require confirming the default app in Settings or via "Open with".
# No administrator rights are required.
#
# Example:
#   powershell -ExecutionPolicy Bypass -File .\windows\register-minidocviewer.ps1 `
#     -ExePath ".\MiniDocViewer.exe"

param(
    [Parameter(Mandatory = $true)]
    [string]$ExePath
)

$ErrorActionPreference = "Stop"
$exe = (Resolve-Path $ExePath).Path
if (-not (Test-Path $exe)) {
    throw "Executável não encontrado: $ExePath"
}

$progId = "MiniDocViewer.docx"
$command = "`"$exe`" `"%1`""

New-Item -Path "HKCU:\Software\Classes\$progId\shell\open\command" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\Classes\$progId" -Name "(default)" -Value "Documento Word (MiniDocViewer)"
Set-ItemProperty -Path "HKCU:\Software\Classes\$progId\shell\open\command" -Name "(default)" -Value $command

New-Item -Path "HKCU:\Software\Classes\$progId\DefaultIcon" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\Classes\$progId\DefaultIcon" -Name "(default)" -Value "$exe,0"

New-Item -Path "HKCU:\Software\Classes\.docx\OpenWithProgids" -Force | Out-Null
New-ItemProperty -Path "HKCU:\Software\Classes\.docx\OpenWithProgids" -Name $progId -PropertyType String -Value "" -Force | Out-Null

New-Item -Path "HKCU:\Software\Classes\Applications\MiniDocViewer.exe\shell\open\command" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\Classes\Applications\MiniDocViewer.exe\shell\open\command" -Name "(default)" -Value $command
New-Item -Path "HKCU:\Software\Classes\Applications\MiniDocViewer.exe\SupportedTypes" -Force | Out-Null
New-ItemProperty -Path "HKCU:\Software\Classes\Applications\MiniDocViewer.exe\SupportedTypes" -Name ".docx" -PropertyType String -Value "" -Force | Out-Null

New-Item -Path "HKCU:\Software\MiniDocViewer\Capabilities\FileAssociations" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\MiniDocViewer\Capabilities" -Name "ApplicationName" -Value "MiniDocViewer"
Set-ItemProperty -Path "HKCU:\Software\MiniDocViewer\Capabilities" -Name "ApplicationDescription" -Value "Leitor leve de arquivos .docx"
Set-ItemProperty -Path "HKCU:\Software\MiniDocViewer\Capabilities\FileAssociations" -Name ".docx" -Value $progId
New-Item -Path "HKCU:\Software\RegisteredApplications" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\RegisteredApplications" -Name "MiniDocViewer" -Value "Software\MiniDocViewer\Capabilities"

Write-Host "MiniDocViewer registrado em Abrir com."
Write-Host "Para tornar padrão: botão direito no .docx > Abrir com > Escolher outro aplicativo > MiniDocViewer > Sempre."
Write-Host "Ou: Configurações > Aplicativos > Aplicativos padrão > MiniDocViewer."
