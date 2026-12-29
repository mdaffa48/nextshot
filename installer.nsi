Target amd64-unicode
Unicode true
RequestExecutionLevel user
ManifestDPIAware true
Name "nextshot"
VIProductVersion "0.2.0.0"
VIAddVersionKey "FileVersion" "0.2.0"
VIAddVersionKey "ProductVersion" "0.2.0"
VIAddVersionKey "ProductName" "nextshot"
VIAddVersionKey "FileDescription" "nextshot setup"
VIAddVersionKey "LegalCopyright" "mdaffa48"
OutFile "dist\nextshot-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\nextshot"
SetCompressor /SOLID lzma
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "Sections.nsh"
!include "x64.nsh"
!include "FileFunc.nsh"
Var Updating
Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "nextshot requires 64-bit Windows."
    Abort
  ${EndIf}
  ${GetParameters} $0
  ${GetOptions} $0 "/UPDATE" $1
  ${IfNot} ${Errors}
    StrCpy $Updating 1
    SetSilent silent
  ${EndIf}
FunctionEnd
Function .onInstSuccess
  ${If} $Updating == 1
    Exec '"$INSTDIR\nextshot.exe"'
  ${EndIf}
FunctionEnd
Function .onInstFailed
  ${If} $Updating == 1
    MessageBox MB_ICONSTOP "Could not update nextshot. Run the installer again."
  ${EndIf}
FunctionEnd
!define MUI_ICON "assets\nextshot.ico"
!define MUI_UNICON "assets\nextshot.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\nextshot.exe"
!define MUI_FINISHPAGE_TEXT "Click the tray icon to capture. Right-click for settings.$\r$\n$\r$\nIf Print Screen opens Snipping Tool, sign out and back in."
!define APP "Software\nextshot"
!define RUN "Software\Microsoft\Windows\CurrentVersion\Run"
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\nextshot"
!define KEYBOARD "Control Panel\Keyboard"
!define SNIP "PrintScreenKeyForSnippingEnabled"
!define MUI_COMPONENTSPAGE_TEXT_TOP "Choose how nextshot starts. Use Print Screen switches this shortcut from Snipping Tool to nextshot for your account."
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

!macro StopApp
  FindWindow $0 "nextshot.TrayWindow.1" "nextshot"
  ${If} $0 != 0
    SendMessage $0 ${WM_CLOSE} 0 0 /TIMEOUT=2000
    Sleep 500
  ${EndIf}
!macroend

Section "nextshot (x64)" Main
  SectionIn RO
  !insertmacro StopApp
  SetOutPath "$INSTDIR"
  File "dist\nextshot.exe"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\nextshot.lnk" "$INSTDIR\nextshot.exe"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "nextshot"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "0.2.0"
  WriteRegStr HKCU "${UNINSTALL}" "Publisher" "mdaffa48"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" "$INSTDIR\nextshot.exe"
  WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTALL}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL}" "NoRepair" 1
SectionEnd

Section "Start at sign-in" Login
  ${If} $Updating != 1
    WriteRegStr HKCU "${RUN}" "nextshot" '"$INSTDIR\nextshot.exe"'
  ${EndIf}
SectionEnd

Section "Use Print Screen" Shortcut
  ${If} $Updating == 1
    Return
  ${EndIf}
  ; Back up absence separately from an explicit 0 or 1. Preserve the original on upgrade.
  ClearErrors
  ReadRegDWORD $0 HKCU "${APP}" "OriginalSnipping"
  ${If} ${Errors}
    ClearErrors
    ReadRegDWORD $0 HKCU "${KEYBOARD}" "${SNIP}"
    ${If} ${Errors}
      StrCpy $0 2
    ${EndIf}
    WriteRegDWORD HKCU "${APP}" "OriginalSnipping" $0
  ${EndIf}
  WriteRegDWORD HKCU "${KEYBOARD}" "${SNIP}" 0
  WriteRegDWORD HKCU "${APP}" "Hotkey" 0
SectionEnd
Section "-Preferences"
  ${If} $Updating == 1
    Return
  ${EndIf}
  ${IfNot} ${SectionIsSelected} ${Login}
    DeleteRegValue HKCU "${RUN}" "nextshot"
  ${EndIf}
  ${IfNot} ${SectionIsSelected} ${Shortcut}
    WriteRegDWORD HKCU "${APP}" "Hotkey" 1
  ${EndIf}
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${Main} "Install for your Windows account only. No administrator access is needed."
  !insertmacro MUI_DESCRIPTION_TEXT ${Login} "Start nextshot in the notification area every time you sign in."
  !insertmacro MUI_DESCRIPTION_TEXT ${Shortcut} "Turn off the Windows Print Screen shortcut for this account. Leave unchecked to use Ctrl + Shift + 4. Win + Shift + S remains available."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  !insertmacro StopApp
  Delete "$INSTDIR\nextshot.exe"
  Delete "$SMPROGRAMS\nextshot.lnk"
  DeleteRegValue HKCU "${RUN}" "nextshot"
  ReadRegDWORD $0 HKCU "${APP}" "OriginalSnipping"
  ReadRegDWORD $1 HKCU "${KEYBOARD}" "${SNIP}"
  ${If} $1 S== "0"
    ${If} $0 S== "2"
      DeleteRegValue HKCU "${KEYBOARD}" "${SNIP}"
    ${ElseIf} $0 S== "1"
      WriteRegDWORD HKCU "${KEYBOARD}" "${SNIP}" 1
    ${EndIf}
  ${EndIf}
  DeleteRegKey HKCU "${UNINSTALL}"
  DeleteRegKey HKCU "${APP}"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
