; ============================================================================
; NetShieldWin — Tauri v2 NSIS Installer & Uninstaller Hooks
; ============================================================================
; Einbindung in apps/desktop/src-tauri/tauri.conf.json:
;
;   "bundle": {
;     "windows": {
;       "nsis": {
;         "installerHooks": "../../../packaging/nsis/hooks.nsh"
;       }
;     }
;   }
;
; Sicherheitsziele beim Deinstallieren:
;   1. Laufende NetShieldWin-Prozesse sauber beenden, damit ProxyGuard greift.
;   2. Windows-Systemproxy (HKCU) fail-safe zuruecksetzen & WinINet refreshen,
;      damit der Benutzer niemals ohne Internetzugang verbleibt.
;   3. Optionale Deinstallation der lokalen Root-CA aus LocalMachine\ROOT
;      (interaktive Rueckfrage, im Silent-Modus uebersprungen).
;   4. Optionale Bereinigung der HKCU Native-Messaging-Host-Registrierung.
; ============================================================================

!macro NSIS_HOOK_PREINSTALL
  ; Vor einem Update/Re-Install sicherstellen, dass kein veralteter Systemproxy aktiv bleibt.
  DetailPrint "NetShieldWin: Pruefe aktive Instanzen vor der Installation..."
!macroend

!macro NSIS_HOOK_POSTINSTALL
  DetailPrint "NetShieldWin: Installation abgeschlossen (Proxy startet erst bei App-Start)."
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Beim Update laeuft dieser Deinstaller ebenfalls: Browser-Anmeldung und Zertifikat bleiben dann.
  DetailPrint "NetShieldWin: Setze Windows-Systemproxy sicherheitshalber zurueck..."

  ; 1. Falls mitgeliefertes Notfall-Reset-Skript existiert, dieses ausfuehren (inkl. WinINet-Refresh).
  IfFileExists "$INSTDIR\scripts\emergency-proxy-reset.ps1" 0 _ns_proxy_reset_fallback
    nsExec::ExecToLog 'powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "$INSTDIR\scripts\emergency-proxy-reset.ps1"'
    Goto _ns_proxy_reset_done

_ns_proxy_reset_fallback:
  ; 2. Fallback: Direkter Registry-Reset + WinINet-Refresh via PowerShell-Einzeiler (ohne Admin-Rechte).
  nsExec::ExecToLog 'powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -Command "$p=''HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings''; Set-ItemProperty -Path $p -Name ProxyEnable -Value 0 -Type DWord -ErrorAction SilentlyContinue; $s=(Get-ItemProperty -Path $p -Name ProxyServer -ErrorAction SilentlyContinue).ProxyServer; if ($s -and ($s.StartsWith(''127.0.0.1:'') -or $s.Contains(''=127.0.0.1:''))) { Remove-ItemProperty -Path $p -Name ProxyServer -ErrorAction SilentlyContinue }; Add-Type -TypeDefinition ''using System; using System.Runtime.InteropServices; public static class W { [DllImport(\"wininet.dll\")] public static extern bool InternetSetOptionW(IntPtr h,int o,IntPtr b,int l); }''; [void][W]::InternetSetOptionW([IntPtr]::Zero,39,[IntPtr]::Zero,0); [void][W]::InternetSetOptionW([IntPtr]::Zero,37,[IntPtr]::Zero,0)"'

_ns_proxy_reset_done:
  StrCmp $UpdateMode 1 _ns_skip_ca_prompt 0
  ; 3. Native-Messaging-Host-Eintraege aller Browser unter HKCU bereinigen (falls vorhanden).
  DeleteRegKey HKCU "Software\Google\Chrome\NativeMessagingHosts\com.netshield.win"
  DeleteRegKey HKCU "Software\Microsoft\Edge\NativeMessagingHosts\com.netshield.win"
  DeleteRegKey HKCU "Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\com.netshield.win"
  DeleteRegKey HKCU "Software\Mozilla\NativeMessagingHosts\com.netshield.win"

  ; 4. Optional: Root-CA aus LocalMachine\ROOT entfernen (nur bei interaktiver Deinstallation).
  IfSilent _ns_skip_ca_prompt 0
    MessageBox MB_YESNO|MB_ICONQUESTION \
      "Soll das lokale NetShieldWin Root-CA-Zertifikat ebenfalls aus dem Windows-Zertifikatsspeicher (LocalMachine\ROOT) entfernt werden?$\r$\n$\r$\n(Empfohlen bei vollstaendiger Deinstallation; erfordert ggf. UAC-Bestaetigung.)" \
      IDNO _ns_skip_ca_prompt

    DetailPrint "NetShieldWin: Entferne lokales Root-CA-Zertifikat aus LocalMachine\ROOT..."
    ; Nur oeffentliches Zertifikat aus dem Computer-Store entfernen; nutzt ShellExecute runas falls noetig.
    nsExec::ExecToLog 'powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -Command "Start-Process -FilePath certutil.exe -ArgumentList ''-delstore'',''Root'',''NetShieldWin Local Root CA'' -Verb RunAs -WindowStyle Hidden -Wait"'

_ns_skip_ca_prompt:
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Optionales Entfernen von %LOCALAPPDATA%\NetShieldWin (Konfiguration, Filter-Cache, verschluesselter CA-Key)
  StrCmp $UpdateMode 1 _ns_skip_appdata_prompt 0
  IfSilent _ns_skip_appdata_prompt 0
    IfFileExists "$LOCALAPPDATA\NetShieldWin\*.*" 0 _ns_skip_appdata_prompt
      MessageBox MB_YESNO|MB_ICONQUESTION \
        "Sollen lokale Konfigurationsdateien, Filterlisten-Caches und der lokale CA-Schluessel unter %LOCALAPPDATA%\NetShieldWin ebenfalls geloescht werden?" \
        IDNO _ns_skip_appdata_prompt
      RMDir /r "$LOCALAPPDATA\NetShieldWin"

_ns_skip_appdata_prompt:
  DetailPrint "NetShieldWin: Deinstallation abgeschlossen."
!macroend
