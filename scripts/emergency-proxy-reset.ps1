<#
.SYNOPSIS
    Notfall-Reset für den Windows-Systemproxy (NetShieldWin).
.DESCRIPTION
    Setzt ProxyEnable in HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings auf 0,
    entfernt einen auf 127.0.0.1 zeigenden ProxyServer, löscht ggf. ein verwaistes
    proxy-backup.json und benachrichtigt WinINet sofort (InternetSetOptionW).
    Erfordert keine Administratorrechte und unterstützt -WhatIf.
#>
[CmdletBinding(SupportsShouldProcess = $true)]
param(
    [switch]$ForceClearServer
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$RegPath = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'
$BackupPath = Join-Path $env:LOCALAPPDATA 'NetShieldWin\proxy-backup.json'

if ($PSCmdlet.ShouldProcess($RegPath, 'Set ProxyEnable = 0')) {
    Set-ItemProperty -Path $RegPath -Name 'ProxyEnable' -Value 0 -Type DWord
}

$CurrentServer = $null
try {
    $Props = Get-ItemProperty -Path $RegPath -Name 'ProxyServer' -ErrorAction SilentlyContinue
    if ($null -ne $Props -and $Props.PSObject.Properties.Name -contains 'ProxyServer') {
        $CurrentServer = [string]$Props.ProxyServer
    }
} catch {
    $CurrentServer = $null
}

if (-not [string]::IsNullOrEmpty($CurrentServer)) {
    $IsLocal = $CurrentServer.StartsWith('127.0.0.1:') -or $CurrentServer.Contains('=127.0.0.1:')
    if ($IsLocal -or $ForceClearServer) {
        if ($PSCmdlet.ShouldProcess($RegPath, "Remove ProxyServer ($CurrentServer)")) {
            Remove-ItemProperty -Path $RegPath -Name 'ProxyServer' -ErrorAction SilentlyContinue
        }
    }
}

if (Test-Path -LiteralPath $BackupPath) {
    if ($PSCmdlet.ShouldProcess($BackupPath, 'Remove stale proxy-backup.json')) {
        Remove-Item -LiteralPath $BackupPath -Force -ErrorAction SilentlyContinue
    }
}

if ($PSCmdlet.ShouldProcess('WinINet', 'Refresh system proxy settings (InternetSetOptionW)')) {
    $Signature = @'
using System;
using System.Runtime.InteropServices;
public static class NetShieldWinInet {
    [DllImport("wininet.dll", SetLastError = true)]
    public static extern bool InternetSetOptionW(IntPtr hInternet, int dwOption, IntPtr lpBuffer, int dwBufferLength);
}
'@
    if (-not ('NetShieldWinInet' -as [type])) {
        Add-Type -TypeDefinition $Signature | Out-Null
    }
    [void][NetShieldWinInet]::InternetSetOptionW([IntPtr]::Zero, 39, [IntPtr]::Zero, 0) # INTERNET_OPTION_SETTINGS_CHANGED
    [void][NetShieldWinInet]::InternetSetOptionW([IntPtr]::Zero, 37, [IntPtr]::Zero, 0) # INTERNET_OPTION_REFRESH
}

Write-Host 'Windows-Systemproxy wurde erfolgreich zurueckgesetzt.' -ForegroundColor Green
