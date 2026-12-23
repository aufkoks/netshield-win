<#
.SYNOPSIS
    Registriert den NetShieldWin Chrome Native Messaging Host unter HKCU (ohne Admin-Rechte).
.DESCRIPTION
    Erzeugt das Native-Messaging-Manifest (com.netshield.win.json) mit dem Pfad zur gebauten
    netshield-native-host.exe und traegt die Registrierung unter HKCU fuer Google Chrome,
    Microsoft Edge, Brave und Firefox ein (Opera und Vivaldi nutzen den Eintrag von Chrome). Erfordert keine Administratorrechte und unterstuetzt -WhatIf.
.PARAMETER ExtensionId
    Die 32-stellige Chrome/Chromium-Erweiterungs-ID (Kleinbuchstaben a-p).
    Standardmaessig wird die deterministische NetShieldWin-ID aus apps/chrome-extension/manifest.json
    verwendet (fkhmbdcapnjahcnmigkbljfconapjbeb); fuer spaetere Web-Store-IDs per -ExtensionId ueberschreibbar.
.PARAMETER HostExePath
    Optionaler Pfad zur netshield-native-host.exe. Standardmaessig wird automatisch in
    target\release und target\debug gesucht.
.PARAMETER ManifestDir
    Zielverzeichnis fuer com.netshield.win.json. Standard: %LOCALAPPDATA%\NetShieldWin\native-messaging.
.PARAMETER Browsers
    Browser-Ziele fuer die HKCU-Registrierung. Standard: Chrome, Edge, Brave, Firefox.
.EXAMPLE
    .\register-native-host.ps1 -WhatIf
.EXAMPLE
    .\register-native-host.ps1
.EXAMPLE
    .\register-native-host.ps1 -ExtensionId abcdefghijklmnopabcdefghijklmnop
#>
[CmdletBinding(SupportsShouldProcess = $true)]
param(
    [Parameter(Mandatory = $false)]
    [ValidatePattern('^[a-p]{32}$')]
    [string]$ExtensionId = 'fkhmbdcapnjahcnmigkbljfconapjbeb',

    [Parameter(Mandatory = $false)]
    [string]$HostExePath,

    [Parameter(Mandatory = $false)]
    [string]$ManifestDir = (Join-Path $env:LOCALAPPDATA 'NetShieldWin\native-messaging'),

    [Parameter(Mandatory = $false)]
    [ValidateSet('Chrome', 'Edge', 'Brave', 'Firefox')]
    [string[]]$Browsers = @('Chrome', 'Edge', 'Brave', 'Firefox')
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$HostName = 'com.netshield.win'
$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path

if ([string]::IsNullOrWhiteSpace($HostExePath)) {
    $Candidates = @(
        (Join-Path $ScriptDir 'target\release\netshield-native-host.exe'),
        (Join-Path $ScriptDir 'target\debug\netshield-native-host.exe'),
        (Join-Path $ScriptDir 'netshield-native-host.exe')
    )
    foreach ($Candidate in $Candidates) {
        if (Test-Path -LiteralPath $Candidate) {
            $HostExePath = $Candidate
            break
        }
    }
    if ([string]::IsNullOrWhiteSpace($HostExePath)) {
        if ($WhatIfPreference) {
            $HostExePath = $Candidates[0]
            Write-Warning "netshield-native-host.exe noch nicht gefunden (WhatIf-Vorschau nutzt Standardpfad: $HostExePath)."
        } else {
            throw "netshield-native-host.exe nicht gefunden. Bitte zuerst 'cargo build --release' im Ordner '$ScriptDir' ausfuehren oder -HostExePath angeben."
        }
    }
}

if (-not $WhatIfPreference -and -not (Test-Path -LiteralPath $HostExePath)) {
    throw "Angegebene Host-Datei existiert nicht: $HostExePath"
}

$ResolvedHostExePath = if (Test-Path -LiteralPath $HostExePath) {
    (Resolve-Path -LiteralPath $HostExePath).Path
} else {
    [System.IO.Path]::GetFullPath($HostExePath)
}

$ManifestPath = Join-Path $ManifestDir "$HostName.json"
$FirefoxManifestPath = Join-Path $ManifestDir "$HostName.firefox.json"
$FirefoxExtensionId = 'erweiterung@netshieldwin.local'
$AllowedOrigins = [string[]]@("chrome-extension://$ExtensionId/")

$ManifestObject = [ordered]@{
    name            = $HostName
    description     = 'NetShieldWin Native Messaging Host (lokale Named-Pipe-Steuerung)'
    path            = $ResolvedHostExePath
    type            = 'stdio'
    allowed_origins = $AllowedOrigins
}

# PowerShell 5.1 ConvertTo-Json liefert sauberes JSON; UTF-8 ohne BOM schreiben, da Chrome BOM ablehnt.
$ManifestJson = ($ManifestObject | ConvertTo-Json -Depth 4) + "`r`n"
$ManifestObject.Remove('allowed_origins')
$ManifestObject['allowed_extensions'] = [string[]]@($FirefoxExtensionId)
$FirefoxManifestJson = ($ManifestObject | ConvertTo-Json -Depth 4) + "`r`n"

if (-not (Test-Path -LiteralPath $ManifestDir)) {
    if ($PSCmdlet.ShouldProcess($ManifestDir, 'Create Native Messaging manifest directory')) {
        New-Item -ItemType Directory -Path $ManifestDir -Force | Out-Null
    }
}

if ($PSCmdlet.ShouldProcess($ManifestPath, "Write Native Messaging manifest pointing to $ResolvedHostExePath")) {
    $Utf8NoBom = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText($ManifestPath, $ManifestJson, $Utf8NoBom)
    [System.IO.File]::WriteAllText($FirefoxManifestPath, $FirefoxManifestJson, $Utf8NoBom)
}

$BrowserRegPaths = @{
    Chrome  = "HKCU:\Software\Google\Chrome\NativeMessagingHosts\$HostName"
    Edge    = "HKCU:\Software\Microsoft\Edge\NativeMessagingHosts\$HostName"
    Brave   = "HKCU:\Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\$HostName"
    Firefox = "HKCU:\Software\Mozilla\NativeMessagingHosts\$HostName"
}

foreach ($Browser in $Browsers) {
    $RegPath = $BrowserRegPaths[$Browser]
    $BrowserManifest = if ($Browser -eq 'Firefox') { $FirefoxManifestPath } else { $ManifestPath }
    if ($PSCmdlet.ShouldProcess($RegPath, "Register HKCU Native Messaging Host for $Browser -> $BrowserManifest")) {
        if (-not (Test-Path -LiteralPath $RegPath)) {
            New-Item -Path $RegPath -Force | Out-Null
        }
        Set-ItemProperty -Path $RegPath -Name '(Default)' -Value $BrowserManifest -Type String
    }
}

Write-Host "NetShieldWin Native Messaging Host ($HostName) fuer [$($Browsers -join ', ')] registriert." -ForegroundColor Green
Write-Host "Manifest: $ManifestPath"
Write-Host "Host-EXE: $ResolvedHostExePath"
