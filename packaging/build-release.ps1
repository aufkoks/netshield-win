<#
.SYNOPSIS
    Erstellt ein sauberes Windows-Release-Paket fuer Nopane im Ordner dist/.
.DESCRIPTION
    Baut cli-runner, native-messaging-host und (optional) die Tauri-Desktop-App (NSIS/MSI),
    kopiert die Chrome-Extension, Notfall-Reset-Skripte und Security-Dokumentation in ein
    strukturiertes Ausgabeverzeichnis (Standard: .\dist) und erzeugt SHA256SUMS.txt.

    Kompatibel mit Windows PowerShell 5.1.
    Unterstuetzt sowohl -WhatIf als auch -DryRun fuer einen seiteneffektfreien Probelauf.
.PARAMETER Configuration
    Build-Konfiguration: Release (Standard) oder Debug.
.PARAMETER OutputDir
    Zielverzeichnis fuer das fertige Release-Paket (Standard: <RepoRoot>\dist).
.PARAMETER SkipDesktop
    Ueberspringt den Tauri-Desktop-Build (z. B. wenn nur CLI/Host/Extension paketiert werden).
.PARAMETER SkipNativeHost
    Ueberspringt den Build von apps/native-messaging-host.
.PARAMETER SkipCli
    Ueberspringt den Build von apps/cli-runner.
.PARAMETER DryRun
    Simuliert alle Build- und Kopierschritte ohne Dateien zu veraendern oder Compiler auszufuehren.
#>
[CmdletBinding(SupportsShouldProcess = $true)]
param(
    [ValidateSet('Release', 'Debug')]
    [string]$Configuration = 'Release',

    [string]$OutputDir = '',

    [switch]$SkipDesktop,

    [switch]$SkipNativeHost,

    [switch]$SkipCli,

    [switch]$DryRun
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# -DryRun aktiviert das gleiche sichere Verhalten wie -WhatIf.
if ($DryRun) {
    $WhatIfPreference = $true
}

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RepoRoot = (Resolve-Path (Join-Path $ScriptDir '..')).Path

if ([string]::IsNullOrWhiteSpace($OutputDir)) {
    $OutputDir = Join-Path $RepoRoot 'dist'
}

$IsRelease = ($Configuration -eq 'Release')
$CargoProfileDir = if ($IsRelease) { 'release' } else { 'debug' }

function Write-Step {
    param([string]$Message)
    Write-Host "==> $Message" -ForegroundColor Cyan
}

function Write-WarnLine {
    param([string]$Message)
    Write-Host "    [WARN] $Message" -ForegroundColor Yellow
}

function Invoke-ExternalCommand {
    param(
        [Parameter(Mandatory = $true)][string]$FilePath,
        [Parameter(Mandatory = $true)][string[]]$ArgumentList,
        [Parameter(Mandatory = $true)][string]$WorkingDirectory,
        [Parameter(Mandatory = $true)][string]$Description
    )

    $Rendered = "$FilePath $($ArgumentList -join ' ')"
    if ($PSCmdlet.ShouldProcess($WorkingDirectory, "$Description ($Rendered)")) {
        Push-Location $WorkingDirectory
        try {
            & $FilePath @ArgumentList
            if ($LASTEXITCODE -ne 0) {
                throw "Befehl fehlgeschlagen (ExitCode=$LASTEXITCODE): $Rendered"
            }
        } finally {
            Pop-Location
        }
    }
}

function Ensure-Directory {
    param([string]$Path)
    if ($PSCmdlet.ShouldProcess($Path, 'Create directory')) {
        if (-not (Test-Path -LiteralPath $Path)) {
            New-Item -ItemType Directory -Path $Path -Force | Out-Null
        }
    }
}

function Copy-FileSafe {
    param(
        [string]$Source,
        [string]$DestinationDir
    )
    if (-not (Test-Path -LiteralPath $Source)) {
        if ($WhatIfPreference) {
            Write-Host "    [DRY-RUN] Wuerde kopieren (nach Build): $Source -> $DestinationDir" -ForegroundColor DarkGray
            return
        }
        throw "Erwartetes Artefakt nicht gefunden: $Source"
    }
    if ($PSCmdlet.ShouldProcess($DestinationDir, "Copy $(Split-Path -Leaf $Source)")) {
        Copy-Item -LiteralPath $Source -Destination $DestinationDir -Force
    }
}

Write-Step "Nopane Release-Builder ($Configuration)"
Write-Host "    Repo-Root : $RepoRoot"
Write-Host "    Ausgabe   : $OutputDir"
if ($WhatIfPreference) {
    Write-Host "    Modus     : DRY-RUN / WhatIf (keine Dateiaenderungen)" -ForegroundColor Yellow
}

# 1. Ausgabeverzeichnis bereinigen und anlegen
Write-Step "Zielverzeichnis vorbereiten"
if (Test-Path -LiteralPath $OutputDir) {
    if ($PSCmdlet.ShouldProcess($OutputDir, 'Remove previous dist directory')) {
        Remove-Item -LiteralPath $OutputDir -Recurse -Force
    }
}

$DirBin = Join-Path $OutputDir 'bin'
$DirNative = Join-Path $OutputDir 'native-messaging'
$DirInstallers = Join-Path $OutputDir 'installers'
$DirEmergency = Join-Path $OutputDir 'emergency-tools'
$DirExtension = Join-Path $OutputDir 'chrome-extension'
$DirDocs = Join-Path $OutputDir 'docs'

foreach ($Dir in @($OutputDir, $DirBin, $DirNative, $DirInstallers, $DirEmergency, $DirExtension, $DirDocs)) {
    Ensure-Directory -Path $Dir
}

# 2. CLI-Runner bauen
if (-not $SkipCli) {
    Write-Step "Baue cli-runner ($Configuration)"
    $CliArgs = @('build', '-p', 'cli-runner')
    if ($IsRelease) {
        $CliArgs += '--release'
    }
    Invoke-ExternalCommand `
        -FilePath 'cargo' `
        -ArgumentList $CliArgs `
        -WorkingDirectory $RepoRoot `
        -Description 'Cargo build cli-runner'

    $CliExe = Join-Path $RepoRoot "target\$CargoProfileDir\cli-runner.exe"
    Copy-FileSafe -Source $CliExe -DestinationDir $DirBin
} else {
    Write-Step "Ueberspringe cli-runner (-SkipCli)"
}

# 3. Native Messaging Host bauen & Skripte kopieren
$NativeHostDir = Join-Path $RepoRoot 'apps\native-messaging-host'
$NativeManifest = Join-Path $NativeHostDir 'Cargo.toml'
if (-not $SkipNativeHost) {
    if (Test-Path -LiteralPath $NativeManifest) {
        Write-Step "Baue native-messaging-host ($Configuration)"
        $NmArgs = @('build', '--manifest-path', $NativeManifest)
        if ($IsRelease) {
            $NmArgs += '--release'
        }
        Invoke-ExternalCommand `
            -FilePath 'cargo' `
            -ArgumentList $NmArgs `
            -WorkingDirectory $NativeHostDir `
            -Description 'Cargo build native-messaging-host'

        $NmExe = Join-Path $NativeHostDir "target\$CargoProfileDir\netshield-native-host.exe"
        Copy-FileSafe -Source $NmExe -DestinationDir $DirNative

        foreach ($ScriptName in @('register-native-host.ps1', 'unregister-native-host.ps1')) {
            $ScriptPath = Join-Path $NativeHostDir $ScriptName
            if (Test-Path -LiteralPath $ScriptPath) {
                Copy-FileSafe -Source $ScriptPath -DestinationDir $DirNative
            }
        }
    } else {
        Write-WarnLine "apps\native-messaging-host\Cargo.toml noch nicht vorhanden — uebersprungen."
    }
} else {
    Write-Step "Ueberspringe native-messaging-host (-SkipNativeHost)"
}

# 4. Tauri Desktop-App bauen (Frontend apps\desktop\ui + NSIS / MSI Bundles aus apps\desktop\src-tauri)
$DesktopDir = Join-Path $RepoRoot 'apps\desktop'
$DesktopUiDir = Join-Path $DesktopDir 'ui'
$DesktopTauriDir = Join-Path $DesktopDir 'src-tauri'
$DesktopUiPkgJson = Join-Path $DesktopUiDir 'package.json'
$DesktopTauriCargo = Join-Path $DesktopTauriDir 'Cargo.toml'
if (-not $SkipDesktop) {
    if ((Test-Path -LiteralPath $DesktopUiPkgJson) -and (Test-Path -LiteralPath $DesktopTauriCargo)) {
        Write-Step "Baue Tauri Desktop-App (apps\desktop\ui + apps\desktop\src-tauri)"
        $NpmCmd = if (Get-Command 'npm.cmd' -ErrorAction SilentlyContinue) { 'npm.cmd' } else { 'npm' }
        $NpxCmd = if (Get-Command 'npx.cmd' -ErrorAction SilentlyContinue) { 'npx.cmd' } else { 'npx' }

        if (-not (Test-Path -LiteralPath (Join-Path $DesktopUiDir 'node_modules'))) {
            $LockFile = Join-Path $DesktopUiDir 'package-lock.json'
            $InstallSubCmd = if (Test-Path -LiteralPath $LockFile) { 'ci' } else { 'install' }
            Invoke-ExternalCommand `
                -FilePath $NpmCmd `
                -ArgumentList @($InstallSubCmd) `
                -WorkingDirectory $DesktopUiDir `
                -Description "NPM $InstallSubCmd fuer Desktop-UI"
        }

        Invoke-ExternalCommand `
            -FilePath $NpmCmd `
            -ArgumentList @('run', 'build') `
            -WorkingDirectory $DesktopUiDir `
            -Description 'Frontend-Build (Next.js Static Export -> ui/out)'

        # Verbindungsprogramm und (falls vorhanden) die von Mozilla signierte Erweiterung mitliefern.
        # Steht nicht in tauri.conf.json, weil Tauri sonst jeden Build ohne diese Dateien ablehnt.
        $BundleResources = @{}
        if (Test-Path -LiteralPath (Join-Path $NativeHostDir "target\$CargoProfileDir\netshield-native-host.exe")) {
            $BundleResources["../../native-messaging-host/target/$CargoProfileDir/netshield-native-host.exe"] = 'netshield-native-host.exe'
        } else {
            Write-WarnLine 'netshield-native-host.exe fehlt - der Installer kann die Browser-Erweiterung nicht verbinden.'
        }
        if (Test-Path -LiteralPath (Join-Path $ScriptDir 'nopane-firefox.xpi')) {
            $BundleResources['../../../packaging/nopane-firefox.xpi'] = 'nopane-firefox.xpi'
        }
        $BundleConfig = Join-Path ([System.IO.Path]::GetTempPath()) 'nopane-bundle.json'
        $BundleJson = @{ bundle = @{ resources = $BundleResources } } | ConvertTo-Json -Depth 4
        [System.IO.File]::WriteAllText($BundleConfig, $BundleJson, (New-Object System.Text.UTF8Encoding($false)))

        $HasCargoTauri = $null -ne (Get-Command 'cargo-tauri' -ErrorAction SilentlyContinue)
        if ($HasCargoTauri) {
            $TauriArgs = @('tauri', 'build', '--config', $BundleConfig)
            if (-not $IsRelease) {
                $TauriArgs += '--debug'
            }
            Invoke-ExternalCommand `
                -FilePath 'cargo' `
                -ArgumentList $TauriArgs `
                -WorkingDirectory $DesktopTauriDir `
                -Description 'Tauri Bundle Build via cargo tauri (NSIS/MSI)'
        } else {
            $TauriArgs = @('--yes', '@tauri-apps/cli@2', 'build', '--config', $BundleConfig)
            if (-not $IsRelease) {
                $TauriArgs += '--debug'
            }
            Invoke-ExternalCommand `
                -FilePath $NpxCmd `
                -ArgumentList $TauriArgs `
                -WorkingDirectory $DesktopTauriDir `
                -Description 'Tauri Bundle Build via @tauri-apps/cli (NSIS/MSI)'
        }

        $BundleRoot = Join-Path $DesktopTauriDir "target\$CargoProfileDir\bundle"
        if ($WhatIfPreference) {
            Write-Host "    [DRY-RUN] Wuerde NSIS/MSI-Installer aus $BundleRoot nach $DirInstallers kopieren" -ForegroundColor DarkGray
        } elseif (Test-Path -LiteralPath $BundleRoot) {
            $Bundles = Get-ChildItem -Path $BundleRoot -Recurse -Include 'Nopane_*.exe', 'Nopane_*.msi' -File -ErrorAction SilentlyContinue
            foreach ($Item in $Bundles) {
                Copy-FileSafe -Source $Item.FullName -DestinationDir $DirInstallers
                # NetShieldWin 0.1.x sucht im Release nur nach Dateien mit dem alten Namen. Ohne diese
                # Kopie bekommen bestehende Nutzer kein Update, deshalb immer mit hochladen.
                if ($Item.Name -like '*-setup.exe') {
                    $LegacyName = $Item.Name -replace '^Nopane_', 'NetShieldWin_'
                    Copy-Item -LiteralPath $Item.FullName -Destination (Join-Path $DirInstallers $LegacyName) -Force
                }
            }
            if ($null -eq $Bundles -or @($Bundles).Count -eq 0) {
                Write-WarnLine "Keine .exe/.msi Bundle-Dateien unter $BundleRoot gefunden."
            }
        } else {
            Write-WarnLine "Tauri Bundle-Ordner nicht gefunden: $BundleRoot"
        }
    } else {
        Write-WarnLine "apps\desktop\ui\package.json oder src-tauri\Cargo.toml nicht gefunden — Desktop-Build uebersprungen."
    }
} else {
    Write-Step "Ueberspringe Tauri Desktop-App (-SkipDesktop)"
}

# 5. Notfall-Reset-Werkzeuge kopieren
Write-Step "Kopiere Notfall-Proxy-Reset-Werkzeuge"
foreach ($EmergencyFile in @('emergency-proxy-reset.ps1', 'emergency-proxy-reset.bat')) {
    $Src = Join-Path $RepoRoot "scripts\$EmergencyFile"
    Copy-FileSafe -Source $Src -DestinationDir $DirEmergency
}

# 6. Chrome-Extension kopieren
Write-Step "Kopiere Chrome-Extension-Artefakte"
$ExtSrcDir = Join-Path $RepoRoot 'apps\chrome-extension'
if (Test-Path -LiteralPath $ExtSrcDir) {
    $ExtItems = Get-ChildItem -LiteralPath $ExtSrcDir -Force | Where-Object {
        $_.Name -notin @('node_modules', '.git', 'dist', 'Thumbs.db')
    }
    foreach ($Item in $ExtItems) {
        if ($PSCmdlet.ShouldProcess($DirExtension, "Copy extension item $($Item.Name)")) {
            Copy-Item -LiteralPath $Item.FullName -Destination $DirExtension -Recurse -Force
        }
    }
} else {
    Write-WarnLine "Chrome-Extension-Ordner nicht gefunden: $ExtSrcDir"
}

# 7. Sicherheits- & Packaging-Dokumentation kopieren
Write-Step "Kopiere Security- & Packaging-Dokumentation"
foreach ($DocName in @('SECURITY_CHECKLIST.md', 'tauri-bundle-notes.md')) {
    $DocPath = Join-Path $ScriptDir $DocName
    if (Test-Path -LiteralPath $DocPath) {
        Copy-FileSafe -Source $DocPath -DestinationDir $DirDocs
    }
}

# 8. SHA-256 Pruefsummen erzeugen
Write-Step "Erzeuge SHA256SUMS.txt"
$ChecksumFile = Join-Path $OutputDir 'SHA256SUMS.txt'
if ($PSCmdlet.ShouldProcess($ChecksumFile, 'Generate SHA-256 checksums for dist/ artifacts')) {
    $Files = Get-ChildItem -LiteralPath $OutputDir -Recurse -File | Where-Object {
        $_.FullName -ne $ChecksumFile
    } | Sort-Object FullName

    $Lines = New-Object System.Collections.Generic.List[string]
    foreach ($File in $Files) {
        $Hash = (Get-FileHash -LiteralPath $File.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        $RelPath = $File.FullName.Substring($OutputDir.Length).TrimStart('\', '/').Replace('\', '/')
        $Lines.Add("$Hash  $RelPath")
    }
    Set-Content -LiteralPath $ChecksumFile -Value $Lines -Encoding UTF8
}

Write-Host ""
Write-Host "Release-Staging abgeschlossen: $OutputDir" -ForegroundColor Green
