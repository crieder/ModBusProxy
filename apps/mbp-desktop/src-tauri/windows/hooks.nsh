; MBP – Ergänzungen zum Tauri-Installer. Texte stehen in nsis\German.nsh und
; nsis\English.nsh. Diese Datei wird vor den Seiten eingebunden, daher wirken die Defines unten auf die Seiten.
; installMode perMachine: der Installer läuft mit Adminrechten, die netsh braucht.

; Datenordner der App (%APPDATA%\<Kürzel aus produkt.toml>, build.rs prüft den Namen)
!define MBP_DATA "$APPDATA\MBP"

; Willkommen und Deinstallation mit eigenen Texten
!define MUI_WELCOMEPAGE_TEXT "$(mbpWelcome)"
!define MUI_UNCONFIRMPAGE_TEXT_TOP "$(mbpUninstallTop)"
; Zielverzeichnis: eigener Text statt des NSIS-Standards (Sie-Form)
!define MUI_DIRECTORYPAGE_TEXT_TOP "$(mbpDirTop)"

; Firewall: eingehende Freigabe für das Programm (nicht für einzelne Ports), Profile privat und Domäne
!macro MBP_FIREWALL_DELETE
  nsExec::Exec 'netsh advfirewall firewall delete rule name="${PRODUCTNAME}" program="$INSTDIR\${MAINBINARYNAME}.exe"'
  Pop $0
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro MBP_FIREWALL_DELETE
  nsExec::Exec 'netsh advfirewall firewall add rule name="${PRODUCTNAME}" dir=in action=allow program="$INSTDIR\${MAINBINARYNAME}.exe" enable=yes profile=private,domain'
  Pop $0
!macroend

; Abschluss: „jetzt starten“ (gesetzt) bleibt; das zweite Häkchen ist statt der Desktop-Verknüpfung
; „Mit Windows starten“ (gesetzt) und schreibt denselben Autostart-Eintrag wie die App (Wertname = Produktname).
!macro NSIS_HOOK_PREFINISHPAGE
  !define MUI_FINISHPAGE_TEXT "$(mbpFinish)"
  !define MUI_FINISHPAGE_RUN_TEXT "$(mbpRunNow)"
  !undef MUI_FINISHPAGE_SHOWREADME_TEXT
  !undef MUI_FINISHPAGE_SHOWREADME_FUNCTION
  !define MUI_FINISHPAGE_SHOWREADME_TEXT "$(mbpAutostart)"
  !define MUI_FINISHPAGE_SHOWREADME_FUNCTION MbpAutostart
  ; Die Funktion steht im Makro: es wird nach den Defines von Tauri eingefügt, erst dann sind
  ; PRODUCTNAME und MAINBINARYNAME bekannt (direkt in dieser Datei blieben sie wörtlich stehen).
  Function MbpAutostart
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PRODUCTNAME}" '"$INSTDIR\${MAINBINARYNAME}.exe" --tray'
  FunctionEnd
!macroend

; vor dem Entfernen der Dateien: Firewall-Regel löschen – nicht bei einem Update (dort legt POSTINSTALL sie neu an)
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    !insertmacro MBP_FIREWALL_DELETE
  ${EndIf}
!macroend

; Häkchen „Auch die Einstellungen löschen“ (nicht gesetzt): auch Config, Daten, Statistik und Protokolle der App.
; Den Tauri-Ordner (Fenstergröße, WebView2) löscht der Tauri-Uninstaller selbst.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext current
    RmDir /r "${MBP_DATA}"
  ${EndIf}
!macroend
