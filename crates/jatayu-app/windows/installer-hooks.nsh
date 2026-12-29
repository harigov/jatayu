; What the NSIS installer does beyond Tauri's own template.
;
; Jatayu writes a Start menu shortcut for each app the person adds
; (crates/jatayu-os/src/appicon/windows.rs), which the installer knows nothing
; of. They go with the program, and stay through an update. The names are
; those of crates/jatayu-app/src/appicons.rs.

!macro JatayuRemoveAppShortcut APP
  !insertmacro UnpinShortcut "$SMPROGRAMS\Jatayu ${APP}.lnk"
  Delete "$SMPROGRAMS\Jatayu ${APP}.lnk"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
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
