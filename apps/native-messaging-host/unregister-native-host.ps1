<#
.SYNOPSIS
    Entfernt die HKCU-Registrierung des NetShieldWin Native Messaging Hosts (ohne Admin-Rechte).
.DESCRIPTION
    Loescht die HKCU-Registry-Eintraege fuer Google Chrome, Microsoft Edge und Brave sowie
    optional das erzeugte Native-Messaging-Manifest (com.netshield.win.json).
    Erfordert keine Administratorrechte und unterstuetzt -WhatIf.
.PARAMETER ManifestDir
    Verzeichnis der com.netshield.win.json. Standard: %LOCALAPPDATA%\NetShieldWin\native-messaging.
.PARAMETER Browsers
    Browser-Ziele, deren HKCU-Eintrag entfernt werden soll. Standard: Chrome, Edge, Brave.
.PARAMETER KeepManifest
    Behaelt com.netshield.win.json auf der Festplatte und entfernt nur die Registry-Eintraege.
.EXAMPLE
    .\unregister-native-host.ps1 -WhatIf
.EXAMPLE
    .\unregister-native-host.ps1
#>
[CmdletBinding(SupportsShouldProcess = $true)]
param(
    [Parameter(Mandatory = $false)]
    [string]$ManifestDir = (Join-Path $env:LOCALAPPDATA 'NetShieldWin\native-messaging'),

    [Parameter(Mandatory = $false)]
    [ValidateSet('Chrome', 'Edge', 'Brave', 'Firefox')]
    [string[]]$Browsers = @('Chrome', 'Edge', 'Brave', 'Firefox'),

    [Parameter(Mandatory = $false)]
    [switch]$KeepManifest
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$HostName = 'com.netshield.win'
$ManifestPath = Join-Path $ManifestDir "$HostName.json"
$FirefoxManifestPath = Join-Path $ManifestDir "$HostName.firefox.json"

$BrowserRegPaths = @{
    Chrome  = "HKCU:\Software\Google\Chrome\NativeMessagingHosts\$HostName"
    Edge    = "HKCU:\Software\Microsoft\Edge\NativeMessagingHosts\$HostName"
    Brave   = "HKCU:\Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\$HostName"
    Firefox = "HKCU:\Software\Mozilla\NativeMessagingHosts\$HostName"
}

foreach ($Browser in $Browsers) {
    $RegPath = $BrowserRegPaths[$Browser]
    if (Test-Path -LiteralPath $RegPath) {
        if ($PSCmdlet.ShouldProcess($RegPath, "Remove HKCU Native Messaging Host entry for $Browser")) {
            Remove-Item -LiteralPath $RegPath -Recurse -Force
        }
    } else {
        Write-Verbose "Registry-Eintrag fuer $Browser nicht vorhanden: $RegPath"
    }
}

foreach ($Path in @($ManifestPath, $FirefoxManifestPath)) {
    if (-not $KeepManifest -and (Test-Path -LiteralPath $Path)) {
        if ($PSCmdlet.ShouldProcess($Path, 'Remove Native Messaging manifest JSON')) {
            Remove-Item -LiteralPath $Path -Force
        }
    }
}

Write-Host "NetShieldWin Native Messaging Host ($HostName) fuer [$($Browsers -join ', ')] deregistriert." -ForegroundColor Green
