; Installer hooks for the Mandor setup program (Tauri NSIS bundle).
;
; Tauri's installer always adds a Start menu entry, but it only puts a desktop
; shortcut on the desktop when the box on the last page stays ticked. People who
; click past that page are left with no icon they can see, so the setup program
; now always makes the desktop shortcut too. Installing with /NS still makes no
; shortcuts at all, as before.

!macro NSIS_HOOK_POSTINSTALL
  ${If} $NoShortcutMode <> 1
    Call CreateOrUpdateDesktopShortcut
  ${EndIf}
!macroend

; Terminals go on without Mandor, in programs that run from its data folder. Removing Mandor ends them and
; deletes that folder; an update (/UPDATE) keeps them. Mandor is closed first: it could start them again.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
    nsExec::Exec '"$INSTDIR\mandor-terminal.exe" remove'
    Pop $0
    ; A text such as "error" is a failure too, so this compares texts.
    ${If} $0 != 0
      ${If} $LANGUAGE = ${LANG_INDONESIAN}
        StrCpy $0 "Terminal Mandor tidak bisa diakhiri, jadi program di dalamnya mungkin masih jalan. Keluar dari akun Windows (sign out) untuk mengakhirinya, lalu hapus folder ini:"
      ${Else}
        StrCpy $0 "Mandor's terminals could not be ended, so programs may still run in them. Sign out of Windows to end them, then delete this folder:"
      ${EndIf}
      MessageBox MB_OK|MB_ICONEXCLAMATION "$0$\r$\n$\r$\n$LOCALAPPDATA\kele\mandor\data\terminal" /SD IDOK
    ${EndIf}
  ${EndIf}
!macroend
