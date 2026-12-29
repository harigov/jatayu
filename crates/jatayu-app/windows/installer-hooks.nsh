; What the NSIS installer does beyond Tauri's own template.
;
; Jatayu writes a Start menu shortcut for each app the person adds
; (crates/jatayu-os/src/appicon/windows.rs), which the installer knows nothing
; of. They go with the program, and stay through an update. The names are
; those of crates/jatayu-app/src/appicons.rs.
;
; A newer setup started by hand removes the old version first, without saying
; that it is an update. It runs the uninstaller in the program's own folder,
; where one the person started runs from a copy elsewhere.

!macro JatayuRemoveAppShortcut APP
  !insertmacro UnpinShortcut "$SMPROGRAMS\Jatayu ${APP}.lnk"
  Delete "$SMPROGRAMS\Jatayu ${APP}.lnk"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  StrCpy $R9 1
  ${If} $UpdateMode = 1
    StrCpy $R9 0
  ${ElseIf} $EXEDIR == $INSTDIR
  ${AndIf} $DeleteAppDataCheckboxState <> 1
    StrCpy $R9 0
  ${EndIf}
  ${If} $R9 = 1
    ; The person's own Start menu, however the program was installed.
    SetShellVarContext current
    !insertmacro JatayuRemoveAppShortcut "Notes"
    !insertmacro JatayuRemoveAppShortcut "Tasks"
    !insertmacro JatayuRemoveAppShortcut "Calendar"
    !insertmacro JatayuRemoveAppShortcut "Library"
    !insertmacro JatayuRemoveAppShortcut "Mail"
    !insertmacro JatayuRemoveAppShortcut "Feed"
    !insertmacro JatayuRemoveAppShortcut "Money"
    !insertmacro JatayuRemoveAppShortcut "Screen time"
    !insertmacro JatayuRemoveAppShortcut "Files"
    !insertmacro JatayuRemoveAppShortcut "Health"
    !insertmacro JatayuRemoveAppShortcut "Practice"
    !insertmacro JatayuRemoveAppShortcut "Journal"
    RMDir /r "$LOCALAPPDATA\app.jatayu.Jatayu\app-icons"
  ${EndIf}
!macroend
