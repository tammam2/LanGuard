; LanGuard NSIS Windows Setup Installer
; Compiled in GitHub Actions via:
;   makensis /DVERSION=2.0.0 /DEXE_PATH=..\target\release\LanGuard.exe /DOUT_FILE=..\dist-win\LanGuard-Windows-v2.0.0-Setup.exe installer\languard.nsi

!include "MUI2.nsh"
!include "x64.nsh"

!ifndef VERSION
  !define VERSION "2.0.0"
!endif
!ifndef EXE_PATH
  !define EXE_PATH "..\target\release\LanGuard.exe"
!endif
!ifndef OUT_FILE
  !define OUT_FILE "..\dist-win\LanGuard-Windows-v${VERSION}-Setup.exe"
!endif

!define APP_NAME "LanGuard"
!define PUBLISHER "Tammam Jahjah"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\LanGuard"

Name "${APP_NAME} v${VERSION}"
OutFile "${OUT_FILE}"
InstallDir "$PROGRAMFILES64\${APP_NAME}"
InstallDirRegKey HKLM "Software\${APP_NAME}" "InstallDir"
RequestExecutionLevel admin
SetCompressor /SOLID lzma
Unicode True

; Installer & Uninstaller icons
!define MUI_ICON "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"
!define MUI_ABORTWARNING

; Launch LanGuard option on Finish page
!define MUI_FINISHPAGE_RUN "$INSTDIR\LanGuard.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Launch ${APP_NAME} now"

; Pages
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

Function .onInit
  SetRegView 64
  ReadRegStr $0 HKLM "Software\${APP_NAME}" "InstallDir"
  StrCmp $0 "" 0 done_dir
    ; Migrate legacy 32-bit WOW6432Node InstallDir from v2.0.1-v2.0.3 if present
    SetRegView 32
    ReadRegStr $0 HKLM "Software\${APP_NAME}" "InstallDir"
    SetRegView 64
    StrCmp $0 "" done_dir
      StrCpy $INSTDIR $0
  done_dir:
FunctionEnd

Section "Install"
  SetRegView 64
  SetShellVarContext all
  SetOutPath "$INSTDIR"

  ; Close ALL running instances cleanly before replacing the binary
  nsExec::ExecToLog 'taskkill /F /IM LanGuard.exe'
  Sleep 500

  File "/oname=LanGuard.exe" "${EXE_PATH}"
  File "/oname=icon.ico" "..\assets\icon.ico"

  ; Start Menu & Desktop shortcuts
  CreateDirectory "$SMPROGRAMS\${APP_NAME}"
  CreateShortCut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\LanGuard.exe" "" "$INSTDIR\icon.ico" 0
  CreateShortCut "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk" "$INSTDIR\Uninstall.exe" "" "$INSTDIR\icon.ico" 0
  CreateShortCut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\LanGuard.exe" "" "$INSTDIR\icon.ico" 0

  ; Write Uninstaller & Add/Remove Programs metadata
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKLM "Software\${APP_NAME}" "InstallDir" "$INSTDIR"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "${UNINST_KEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\icon.ico"
  WriteRegStr HKLM "${UNINST_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKLM "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKLM "${UNINST_KEY}" "NoRepair" 1

  ; In silent (/S) auto-update mode, relaunch non-elevated via explorer.exe so UIPI never blocks drag-and-drop
  IfSilent 0 +2
    Exec 'explorer.exe "$INSTDIR\LanGuard.exe"'
SectionEnd

Section "Uninstall"
  SetRegView 64
  SetShellVarContext all
  nsExec::ExecToLog 'taskkill /F /IM LanGuard.exe'

  Delete "$DESKTOP\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk"
  RMDir "$SMPROGRAMS\${APP_NAME}"

  Delete "$INSTDIR\LanGuard.exe"
  Delete "$INSTDIR\icon.ico"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"

  DeleteRegKey HKLM "${UNINST_KEY}"
  DeleteRegKey HKLM "Software\${APP_NAME}"
SectionEnd
