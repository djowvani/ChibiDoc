# Registers or unregisters ChibiDoc in the Windows "Open with" list.
# Windows 10/11 still require confirming the default app in Settings or via "Open with".
# No administrator rights are required.
#
# Examples:
#   powershell -ExecutionPolicy Bypass -File .\windows\register-chibidoc.ps1 `
#     -ExePath ".\ChibiDoc.exe"
#   powershell -ExecutionPolicy Bypass -File .\windows\register-chibidoc.ps1 `
#     -ExePath ".\ChibiDoc.exe" -Extensions .docx,.odt
#   powershell -ExecutionPolicy Bypass -File .\windows\register-chibidoc.ps1 `
#     -Unregister

param(
    [string]$ExePath,
    [string[]]$Extensions = @(".docx", ".odt", ".rtf", ".md", ".doc"),
    [switch]$Unregister
)

$ErrorActionPreference = "Stop"

function Normalize-Extension([string]$Value) {
    $ext = $Value.Trim().ToLowerInvariant()
    if (-not $ext.StartsWith(".")) {
        $ext = ".$ext"
    }
    return $ext
}

$wanted = @(
    $Extensions |
        ForEach-Object { $_ -split "," } |
        ForEach-Object { Normalize-Extension $_ } |
        Select-Object -Unique
)
$allowed = @(".docx", ".odt", ".rtf", ".md", ".doc")
foreach ($ext in $wanted) {
    if ($allowed -notcontains $ext) {
        throw "Extensão não suportada: $ext"
    }
}

$progId = "ChibiDoc.Document"

if ($Unregister) {
    foreach ($ext in $wanted) {
        Remove-ItemProperty -Path "HKCU:\Software\Classes\$ext\OpenWithProgids" -Name $progId -ErrorAction SilentlyContinue
        Remove-ItemProperty -Path "HKCU:\Software\Classes\Applications\ChibiDoc.exe\SupportedTypes" -Name $ext -ErrorAction SilentlyContinue
        Remove-ItemProperty -Path "HKCU:\Software\ChibiDoc\Capabilities\FileAssociations" -Name $ext -ErrorAction SilentlyContinue
    }
    $remaining = @(
        $allowed | Where-Object {
            $null -ne (Get-ItemProperty -Path "HKCU:\Software\ChibiDoc\Capabilities\FileAssociations" -Name $_ -ErrorAction SilentlyContinue)
        }
    )
    if ($remaining.Count -eq 0) {
        Remove-Item -Path "HKCU:\Software\Classes\$progId" -Recurse -Force -ErrorAction SilentlyContinue
        Remove-Item -Path "HKCU:\Software\Classes\Applications\ChibiDoc.exe" -Recurse -Force -ErrorAction SilentlyContinue
        Remove-ItemProperty -Path "HKCU:\Software\RegisteredApplications" -Name "ChibiDoc" -ErrorAction SilentlyContinue
        Remove-Item -Path "HKCU:\Software\ChibiDoc" -Recurse -Force -ErrorAction SilentlyContinue
    }
    Write-Host "ChibiDoc removido de Abrir com para: $($wanted -join ', ')."
    return
}

if (-not $ExePath) {
    throw "Informe -ExePath com o caminho do ChibiDoc.exe"
}

$exe = (Resolve-Path $ExePath).Path
if (-not (Test-Path $exe)) {
    throw "Executável não encontrado: $ExePath"
}

$command = "`"$exe`" `"%1`""

New-Item -Path "HKCU:\Software\Classes\$progId\shell\open\command" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\Classes\$progId" -Name "(default)" -Value "Documento (ChibiDoc)"
Set-ItemProperty -Path "HKCU:\Software\Classes\$progId\shell\open\command" -Name "(default)" -Value $command

New-Item -Path "HKCU:\Software\Classes\$progId\DefaultIcon" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\Classes\$progId\DefaultIcon" -Name "(default)" -Value "$exe,0"

New-Item -Path "HKCU:\Software\Classes\Applications\ChibiDoc.exe\shell\open\command" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\Classes\Applications\ChibiDoc.exe" -Name "FriendlyAppName" -Value "ChibiDoc"
Set-ItemProperty -Path "HKCU:\Software\Classes\Applications\ChibiDoc.exe\shell\open\command" -Name "(default)" -Value $command
New-Item -Path "HKCU:\Software\Classes\Applications\ChibiDoc.exe\SupportedTypes" -Force | Out-Null

New-Item -Path "HKCU:\Software\ChibiDoc\Capabilities\FileAssociations" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\ChibiDoc\Capabilities" -Name "ApplicationName" -Value "ChibiDoc"
Set-ItemProperty -Path "HKCU:\Software\ChibiDoc\Capabilities" -Name "ApplicationDescription" -Value "Leitor leve de documentos .docx, .odt, .rtf, .md e .doc"

foreach ($ext in $wanted) {
    New-Item -Path "HKCU:\Software\Classes\$ext\OpenWithProgids" -Force | Out-Null
    New-ItemProperty -Path "HKCU:\Software\Classes\$ext\OpenWithProgids" -Name $progId -PropertyType String -Value "" -Force | Out-Null
    New-ItemProperty -Path "HKCU:\Software\Classes\Applications\ChibiDoc.exe\SupportedTypes" -Name $ext -PropertyType String -Value "" -Force | Out-Null
    Set-ItemProperty -Path "HKCU:\Software\ChibiDoc\Capabilities\FileAssociations" -Name $ext -Value $progId
}

New-Item -Path "HKCU:\Software\RegisteredApplications" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\RegisteredApplications" -Name "ChibiDoc" -Value "Software\ChibiDoc\Capabilities"

Write-Host "ChibiDoc registrado em Abrir com para: $($wanted -join ', ')."
Write-Host "Para tornar padrão: botão direito no arquivo > Abrir com > Escolher outro aplicativo > ChibiDoc > Sempre."
Write-Host "Ou: Configurações > Aplicativos > Aplicativos padrão > ChibiDoc."
