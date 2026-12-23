; ============================================================================
; Nopane — Tauri v2 NSIS Installer & Uninstaller Hooks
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
;   1. Laufende Nopane-Prozesse sauber beenden, damit ProxyGuard greift.
;   2. Windows-Systemproxy (HKCU) fail-safe zuruecksetzen & WinINet refreshen,
;      damit der Benutzer niemals ohne Internetzugang verbleibt.
;   3. Optionale Deinstallation der lokalen Root-CA aus LocalMachine\ROOT
;      (interaktive Rueckfrage, im Silent-Modus uebersprungen).
;   4. Optionale Bereinigung der HKCU Native-Messaging-Host-Registrierung.
; ============================================================================
;
; Uebernahme aus Version 0.1.x, die noch anders hiess:
;   Sie lag im selben Ordner wie ihre Einstellungen. Der Installer entfernt nur die alten
;   Programmdateien. Einstellungen und Autostart uebernimmt die App beim ersten Start (umzug.rs).
; ============================================================================

!define LEGACY_NAME "NetShieldWin"
!define DATA_DIR "$LOCALAPPDATA\Nopane\data"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define INET_KEY "Software\Microsoft\Windows\CurrentVersion\Internet Settings"

; Schaltet einen auf die App zeigenden Systemproxy ab und informiert laufende Programme.
; `proxy-backup.json` bleibt liegen: Die App stellt daraus beim Start den alten Zustand her.
!macro DisableLocalProxy
  ReadRegStr $4 HKCU "${INET_KEY}" "ProxyServer"
  StrCpy $5 $4 10
  ${If} $5 == "127.0.0.1:"
  ${OrIf} $5 == "http=127.0"
    WriteRegDWORD HKCU "${INET_KEY}" "ProxyEnable" 0
    System::Call 'wininet::InternetSetOptionW(p 0, i 39, p 0, i 0)'
    System::Call 'wininet::InternetSetOptionW(p 0, i 37, p 0, i 0)'
  ${EndIf}
!macroend

; Benennt eine alte Verknuepfung um und laesst sie auf die neue App zeigen.
!macro MoveLegacyShortcut from to
  ${If} ${FileExists} "${from}"
    ${If} "${from}" != "${to}"
      Delete "${to}"
      Rename "${from}" "${to}"
    ${EndIf}
    !insertmacro SetShortcutTarget "${to}" "$INSTDIR\${MAINBINARYNAME}.exe"
  ${EndIf}
!macroend

!macro DeleteNativeHost name
  DeleteRegKey HKCU "Software\Google\Chrome\NativeMessagingHosts\${name}"
  DeleteRegKey HKCU "Software\Microsoft\Edge\NativeMessagingHosts\${name}"
  DeleteRegKey HKCU "Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\${name}"
  DeleteRegKey HKCU "Software\Mozilla\NativeMessagingHosts\${name}"
!macroend

; Offene Browser halten `nopane-native-host.exe` am Laufen und starten es nach dem Beenden sofort
; neu, die Datei liesse sich also nicht ersetzen. Umbenennen erlaubt Windows trotzdem.
!macro ReleaseNativeHost
  Delete "$INSTDIR\nopane-native-host.old"
  Rename "$INSTDIR\nopane-native-host.exe" "$INSTDIR\nopane-native-host.old"
  nsis_tauri_utils::KillProcessCurrentUser "nopane-native-host.exe"
  Pop $R0
  Sleep 500
  Delete "$INSTDIR\nopane-native-host.old"
  ClearErrors
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro ReleaseNativeHost

  ; 1. Alte NSIS-Installation abloesen. Einstellungen, Zertifikat und Autostart bleiben.
  ReadRegStr $6 HKCU "${WINDOWSUNINSTKEY}\${LEGACY_NAME}" "InstallLocation"
  ${If} $6 != ""
    StrCpy $7 $6 1
    ${If} $7 == '"'
      StrCpy $6 $6 -1 1
    ${EndIf}
    DetailPrint "Nopane: Ersetze ${LEGACY_NAME} in $6..."
    !insertmacro CheckIfAppIsRunning "$6\netshield-desktop.exe" "${LEGACY_NAME}"
    ${If} ${FileExists} "$6\uninstall.exe"
      ; Mit `/UPDATE` bleibt Autostart stehen, `_?=` laesst den Installer auf das Ende warten.
      ExecWait '"$6\uninstall.exe" /S /UPDATE _?=$6'
      Delete "$6\uninstall.exe"
    ${EndIf}
    DeleteRegKey HKCU "${WINDOWSUNINSTKEY}\${LEGACY_NAME}"
    ; Nur wenn leer: Meist liegen hier die Einstellungen.
    RMDir "$6"
  ${EndIf}

  ; 2. Alte MSI-Installation abloesen (liegt fuer alle Benutzer im System, Windows fragt nach).
  StrCpy $4 0
  ${Do}
    EnumRegKey $5 HKLM "${WINDOWSUNINSTKEY}" $4
    ${If} $5 == ""
      ${ExitDo}
    ${EndIf}
    ReadRegStr $6 HKLM "${WINDOWSUNINSTKEY}\$5" "DisplayName"
    ReadRegStr $7 HKLM "${WINDOWSUNINSTKEY}\$5" "Publisher"
    ${If} $6 == "${LEGACY_NAME}"
    ${AndIf} $7 == "netshield"
      DetailPrint "Nopane: Ersetze ${LEGACY_NAME} (MSI)..."
      ExecWait '"$SYSDIR\msiexec.exe" /X$5 /passive /norestart'
      ${ExitDo}
    ${EndIf}
    IntOp $4 $4 + 1
  ${Loop}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Lief die App noch, wurde sie eben beendet und ihr Proxy ist tot. Das Backup zeigt, dass er aktiv war.
  ${If} ${FileExists} "$LOCALAPPDATA\${LEGACY_NAME}\proxy-backup.json"
  ${OrIf} ${FileExists} "${DATA_DIR}\proxy-backup.json"
    !insertmacro DisableLocalProxy
  ${EndIf}

  !insertmacro DeleteNativeHost "com.netshield.win"

  !insertmacro MoveLegacyShortcut "$DESKTOP\${LEGACY_NAME}.lnk" "$DESKTOP\${PRODUCTNAME}.lnk"
  !insertmacro MoveLegacyShortcut "$SMPROGRAMS\${LEGACY_NAME}.lnk" "$SMPROGRAMS\${PRODUCTNAME}.lnk"
  ; Windows merkt sich angeheftete Symbole ueber den Dateinamen, deshalb nur das Ziel aendern.
  StrCpy $6 "$APPDATA\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar\${LEGACY_NAME}.lnk"
  !insertmacro MoveLegacyShortcut "$6" "$6"

  ; War Autostart an, startet Windows ab jetzt die neue Datei.
  ReadRegStr $6 HKCU "${RUN_KEY}" "${LEGACY_NAME}"
  ${If} $6 != ""
    WriteRegStr HKCU "${RUN_KEY}" "${LEGACY_NAME}" '"$INSTDIR\${MAINBINARYNAME}.exe" --minimized'
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Beim Update laeuft dieser Deinstaller ebenfalls: Autostart, Browser-Anmeldung und Zertifikat
  ; bleiben dann.
  DetailPrint "Nopane: Setze Windows-Systemproxy sicherheitshalber zurueck..."
  !insertmacro DisableLocalProxy
  !insertmacro ReleaseNativeHost

  ${If} $UpdateMode <> 1
    DeleteRegValue HKCU "${RUN_KEY}" "Nopane"
    DeleteRegValue HKCU "${RUN_KEY}" "${LEGACY_NAME}"
    !insertmacro DeleteNativeHost "com.nopane.win"
    !insertmacro DeleteNativeHost "com.netshield.win"

    ${IfNot} ${Silent}
      MessageBox MB_YESNO|MB_ICONQUESTION \
        "Soll das lokale Nopane-Zertifikat ebenfalls aus Windows entfernt werden?$\r$\n$\r$\n(Empfohlen bei vollstaendiger Deinstallation. Windows fragt dabei nach Administratorrechten.)" \
        IDNO _ns_keep_ca
      ; Vor der Umbenennung erstellte Zertifikate tragen noch den alten Namen.
      ExecShellWait "runas" "$SYSDIR\cmd.exe" '/c certutil -delstore Root "${LEGACY_NAME} Local Root CA" & certutil -delstore Root "Nopane Local Root CA"' SW_HIDE
      _ns_keep_ca:
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
  ${AndIfNot} ${Silent}
  ${AndIf} ${FileExists} "${DATA_DIR}\*.*"
    MessageBox MB_YESNO|MB_ICONQUESTION \
      "Sollen auch die Nopane-Einstellungen, Filterlisten und der Zertifikatsschluessel geloescht werden?$\r$\n$\r$\n${DATA_DIR}" \
      IDNO _ns_keep_data
    RMDir /r "${DATA_DIR}"
    RMDir "$LOCALAPPDATA\Nopane"
    _ns_keep_data:
  ${EndIf}
!macroend
