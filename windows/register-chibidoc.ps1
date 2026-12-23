# Registers ChibiDoc in the Windows "Open with" list for .docx files.
# Windows 10/11 still require confirming the default app in Settings or via "Open with".
# No administrator rights are required.
#
# Example:
#   powershell -ExecutionPolicy Bypass -File .\windows\register-chibidoc.ps1 `
#     -ExePath ".\ChibiDoc.exe"

param(
    [Parameter(Mandatory = $true)]
    [string]$ExePath
)

$ErrorActionPreference = "Stop"
$exe = (Resolve-Path $ExePath).Path
if (-not (Test-Path $exe)) {
    throw "Executável não encontrado: $ExePath"
}

$progId = "ChibiDoc.Document"
$command = "`"$exe`" `"%1`""

New-Item -Path "HKCU:\Software\Classes\$progId\shell\open\command" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\Classes\$progId" -Name "(default)" -Value "Documento Word (ChibiDoc)"
Set-ItemProperty -Path "HKCU:\Software\Classes\$progId\shell\open\command" -Name "(default)" -Value $command

New-Item -Path "HKCU:\Software\Classes\$progId\DefaultIcon" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\Classes\$progId\DefaultIcon" -Name "(default)" -Value "$exe,0"

New-Item -Path "HKCU:\Software\Classes\.docx\OpenWithProgids" -Force | Out-Null
New-ItemProperty -Path "HKCU:\Software\Classes\.docx\OpenWithProgids" -Name $progId -PropertyType String -Value "" -Force | Out-Null

New-Item -Path "HKCU:\Software\Classes\Applications\ChibiDoc.exe\shell\open\command" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\Classes\Applications\ChibiDoc.exe" -Name "FriendlyAppName" -Value "ChibiDoc"
Set-ItemProperty -Path "HKCU:\Software\Classes\Applications\ChibiDoc.exe\shell\open\command" -Name "(default)" -Value $command
New-Item -Path "HKCU:\Software\Classes\Applications\ChibiDoc.exe\SupportedTypes" -Force | Out-Null
New-ItemProperty -Path "HKCU:\Software\Classes\Applications\ChibiDoc.exe\SupportedTypes" -Name ".docx" -PropertyType String -Value "" -Force | Out-Null

New-Item -Path "HKCU:\Software\ChibiDoc\Capabilities\FileAssociations" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\ChibiDoc\Capabilities" -Name "ApplicationName" -Value "ChibiDoc"
Set-ItemProperty -Path "HKCU:\Software\ChibiDoc\Capabilities" -Name "ApplicationDescription" -Value "Leitor leve de arquivos .docx"
Set-ItemProperty -Path "HKCU:\Software\ChibiDoc\Capabilities\FileAssociations" -Name ".docx" -Value $progId
New-Item -Path "HKCU:\Software\RegisteredApplications" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\RegisteredApplications" -Name "ChibiDoc" -Value "Software\ChibiDoc\Capabilities"

Write-Host "ChibiDoc registrado em Abrir com."
Write-Host "Para tornar padrão: botão direito no .docx > Abrir com > Escolher outro aplicativo > ChibiDoc > Sempre."
Write-Host "Ou: Configurações > Aplicativos > Aplicativos padrão > ChibiDoc."
