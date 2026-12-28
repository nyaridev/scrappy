; The Windows installer: installs Scrappy for this user only, over whichever version is there. It keeps to what the Tauri
; versions' installer did (1.0.3 and older), so those update into this one: the same folder, file names, registry entries
; and switches. It only hands the start choice to the app, which saves it as its preference and owns the start entry
; (ADR-0036, ADR-0041).
;
; Build it with `build.bat`, or:  makensis /DVERSION=1.1.0 /DPROGRAM=<scrappy.exe> /DHOST=<scrappy-host.exe>
; /DOUTPUT=<setup.exe> installer.nsi. For a try beside an installed copy, also: /DNAME=ScrappyTest /DBINARY=scrappytest
; /DID=<id> /DENTRY=<id> /DMENU=<folder> /DDESK=<folder>, the last two for its shortcuts. `scripts/test-installer.py`
; does that at every build.
;
; /P shows only the progress, /S nothing. /UPDATE is how the app updates itself: it leaves the shortcuts and the start
; choice alone. /R opens Scrappy at the end of either.

Unicode true
SetCompressor /SOLID lzma
ManifestDPIAware true
RequestExecutionLevel user

!include MUI2.nsh
!include LogicLib.nsh
!include nsDialogs.nsh
!include FileFunc.nsh
!include Win\COM.nsh
!include Win\Propkey.nsh

!define /ifndef NAME "Scrappy"
!define /ifndef BINARY "scrappy"
!define /ifndef ID "com.nyaridev.scrappy"
; Where its shortcuts go.
!define /ifndef MENU "$SMPROGRAMS"
!define /ifndef DESK "$DESKTOP"
!define EXE "${BINARY}.exe"
!define HOSTEXE "scrappy-host.exe"
; The license of the NSFW model inside the program, which has to come with it (ADR-0046).
!define LICENSE "LICENSE-nsfw-model.txt"
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\${NAME}"
; Remembers the folder, also once Scrappy is uninstalled.
!define FOLDER "Software\nyaridev\${NAME}"
; Where the start choice waits; `scrappy_core::app::take_installer_choice` reads and removes it.
!define CHOICE "Software\${ID}"
; Where Windows keeps what starts with it; the entry has the name the app gives it.
!define /ifndef ENTRY "${NAME}"
!define RUN "Software\Microsoft\Windows\CurrentVersion\Run"
!define RUN_APPROVED "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"

Name "${NAME}"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\${NAME}"
InstallDirRegKey HKCU "${FOLDER}" ""
BrandingText "${NAME} ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${NAME}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "${NAME} setup"
VIAddVersionKey "LegalCopyright" "© 2026 nyaridev"

Var Passive
Var Updating
Var Restart
Var StartBox
; Empty until the page shows: updates and silent installs skip it, and hand nothing over.
Var Start

; ── Pages ─────────────────────────────────
!define MUI_ICON "icon.ico"
!define MUI_UNICON "icon.ico"
!define MUI_WELCOMEPAGE_TEXT "This installs ${NAME} ${VERSION} for you, without asking for an administrator.$\r$\n$\r$\nOver an older version, your settings, library and sign-ins stay as they are."
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!define MUI_PAGE_CUSTOMFUNCTION_SHOW WelcomeShow
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE WelcomeLeave
!insertmacro MUI_PAGE_WELCOME
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE}"
!define MUI_FINISHPAGE_SHOWREADME
!define MUI_FINISHPAGE_SHOWREADME_TEXT "Create desktop shortcut"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION DesktopShortcut
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_COMPONENTS
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; ── Helpers ───────────────────────────────
; Waits until the program can be replaced: while it runs, Windows keeps its file from being opened for writing. An
; update gives it time to quit; a person is asked to.
!macro WaitForQuit
  StrCpy $1 0
  ${While} ${FileExists} "$INSTDIR\${EXE}"
    ClearErrors
    FileOpen $0 "$INSTDIR\${EXE}" a
    ${IfNot} ${Errors}
      FileClose $0
      ${Break}
    ${EndIf}
    ${If} $1 < 80
    ${AndIf} $Passive == "1"
      IntOp $1 $1 + 1
      Sleep 250
    ${ElseIf} ${Silent}
      SetErrorLevel 2
      Quit
    ${Else}
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${NAME} is running. Quit it from its tray icon's menu, then click Retry." IDRETRY +2
      Quit
    ${EndIf}
  ${EndWhile}
!macroend

; A shortcut with the app's id. Windows gives the running app the id of the Start shortcut to it, and icons pinned since
; the Tauri versions have this one: without it here, those and the taskbar button would be two.
!macro Shortcut file
  CreateShortcut "${file}" "$INSTDIR\${EXE}"
  !insertmacro ComHlpr_CreateInProcInstance ${CLSID_ShellLink} ${IID_IShellLink} r0 ""
  ${If} $0 P<> 0
    ${IUnknown::QueryInterface} $0 '("${IID_IPersistFile}",.r1)'
    ${If} $1 P<> 0
      ${IPersistFile::Load} $1 '("${file}", ${STGM_READWRITE})'
      ${IUnknown::QueryInterface} $0 '("${IID_IPropertyStore}",.r2)'
      ${If} $2 P<> 0
        System::Call 'Oleaut32::SysAllocString(w "${ID}") p.r3'
        System::Call '*${SYSSTRUCT_PROPERTYKEY}(${PKEY_AppUserModel_ID})p.r4'
        System::Call '*${SYSSTRUCT_PROPVARIANT}(${VT_BSTR},,p $3)p.r5'
        ${IPropertyStore::SetValue} $2 '($4,$5)'
        System::Call 'Oleaut32::SysFreeString(p r3)'
        System::Free $4
        System::Free $5
        ${IPropertyStore::Commit} $2 ""
        ${IUnknown::Release} $2 ""
        ${IPersistFile::Save} $1 '("${file}",1)'
      ${EndIf}
      ${IUnknown::Release} $1 ""
    ${EndIf}
    ${IUnknown::Release} $0 ""
  ${EndIf}
!macroend

Function .onInit
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/UPDATE" $1
  ${IfNot} ${Errors}
    StrCpy $Updating "1"
  ${EndIf}
  ClearErrors
  ${GetOptions} $0 "/P" $1
  ${IfNot} ${Errors}
  ${OrIf} ${Silent}
    StrCpy $Passive "1"
  ${EndIf}
  ClearErrors
  ${GetOptions} $0 "/R" $1
  ${IfNot} ${Errors}
    StrCpy $Restart "1"
  ${EndIf}
FunctionEnd

Function SkipIfPassive
  ${If} $Passive == "1"
    Abort
  ${EndIf}
FunctionEnd

; The first page: the box under its text. Checked on a new PC; over an older version it shows what's set now.
Function WelcomeShow
  ${If} $Start == ""
    StrCpy $Start ${BST_CHECKED}
    ReadRegStr $0 HKCU "${UNINSTALL}" "UninstallString"
    ReadRegStr $1 HKCU "${RUN}" "${ENTRY}"
    ${If} $0 != ""
    ${AndIf} $1 == ""
      StrCpy $Start ${BST_UNCHECKED}
    ${EndIf}
  ${EndIf}
  ${NSD_CreateCheckbox} 120u 172u 195u 12u "Start ${NAME} with Windows"
  Pop $StartBox
  SetCtlColors $StartBox "" "FFFFFF"
  ${NSD_SetState} $StartBox $Start
FunctionEnd

Function WelcomeLeave
  ${NSD_GetState} $StartBox $Start
FunctionEnd

Function DesktopShortcut
  !insertmacro Shortcut "${DESK}\${NAME}.lnk"
FunctionEnd

; ── Install ───────────────────────────────
Section
  !insertmacro WaitForQuit
  SetOutPath "$INSTDIR"
  File "/oname=${EXE}" "${PROGRAM}"
  ; A browser may be running the relay between it and Scrappy: Windows lets a running program be renamed, not replaced.
  Delete "$INSTDIR\${HOSTEXE}.old"
  Rename "$INSTDIR\${HOSTEXE}" "$INSTDIR\${HOSTEXE}.old"
  File "/oname=${HOSTEXE}" "${HOST}"
  File "/oname=${LICENSE}" "..\crates\scrappy-nsfw\LICENSE-MODEL.txt"
  Delete "$INSTDIR\${HOSTEXE}.old"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  WriteRegStr HKCU "${FOLDER}" "" $INSTDIR
  WriteRegStr HKCU "${UNINSTALL}" "MainBinaryName" "${EXE}"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" '"$INSTDIR\${EXE}"'
  WriteRegStr HKCU "${UNINSTALL}" "Publisher" "nyaridev"
  WriteRegStr HKCU "${UNINSTALL}" "InstallLocation" '"$INSTDIR"'
  WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL}" "NoRepair" 1
  SectionGetSize 0 $0
  WriteRegDWORD HKCU "${UNINSTALL}" "EstimatedSize" $0

  ${If} $Updating != "1"
    !insertmacro Shortcut "${MENU}\${NAME}.lnk"
    ${If} $Passive == "1"
      Call DesktopShortcut
    ${EndIf}
  ${EndIf}
  ${If} $Start == ${BST_CHECKED}
    WriteRegDWORD HKCU "${CHOICE}" "StartWithSystem" 1
  ${ElseIf} $Start == ${BST_UNCHECKED}
    WriteRegDWORD HKCU "${CHOICE}" "StartWithSystem" 0
  ${EndIf}

  ; The Tauri versions' browser engine kept its cache here; nothing of the user's is in it.
  RMDir /r "$LOCALAPPDATA\${ID}\EBWebView"

  ${If} $Passive == "1"
    SetAutoClose true
    ${If} $Restart == "1"
      Exec '"$INSTDIR\${EXE}"'
    ${EndIf}
  ${EndIf}
SectionEnd

; ── Uninstall ─────────────────────────────
Section "un.${NAME}"
  SectionIn RO
  !insertmacro WaitForQuit
  Delete "$INSTDIR\${EXE}"
  Delete "$INSTDIR\${HOSTEXE}.old"
  Rename "$INSTDIR\${HOSTEXE}" "$INSTDIR\${HOSTEXE}.old"
  Delete "$INSTDIR\${HOSTEXE}.old"
  Delete "$INSTDIR\${LICENSE}"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "${MENU}\${NAME}.lnk"
  Delete "${DESK}\${NAME}.lnk"
  DeleteRegKey HKCU "${UNINSTALL}"
  DeleteRegValue HKCU "${RUN}" "${ENTRY}"
  DeleteRegValue HKCU "${RUN_APPROVED}" "${ENTRY}"
  DeleteRegValue HKCU "${CHOICE}" "StartWithSystem"
  DeleteRegKey /ifempty HKCU "${CHOICE}"
SectionEnd

; Not picked unless the user does.
Section /o "un.Settings and sign-ins" UnData
  DeleteRegKey HKCU "${FOLDER}"
  DeleteRegKey /ifempty HKCU "Software\nyaridev"
  RMDir /r "$APPDATA\${ID}"
  RMDir /r "$LOCALAPPDATA\${ID}"
SectionEnd

Function un.onInit
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/P" $1
  ${IfNot} ${Errors}
  ${OrIf} ${Silent}
    StrCpy $Passive "1"
  ${EndIf}
FunctionEnd

LangString DATA_ABOUT ${LANG_ENGLISH} "Your settings, download list, remembered sign-ins and the downloaded tools. The library folder stays."
!insertmacro MUI_UNFUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${UnData} $(DATA_ABOUT)
!insertmacro MUI_UNFUNCTION_DESCRIPTION_END
