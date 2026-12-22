Unicode true
RequestExecutionLevel user
SetCompressor /SOLID zlib
ManifestDPIAware true
!include "MUI2.nsh"
!include "x64.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!include "Sections.nsh"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\GitLuneo"

Name "GitLuneo"
OutFile "${OUT}\GitLuneo-Setup-x64.exe"
InstallDir "$LOCALAPPDATA\Programs\GitLuneo"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "GitLuneo"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "GitLuneo Setup"
VIAddVersionKey "LegalCopyright" "Copyright (c) 2026 ozekri"
!define MUI_ICON "${MARK}"
!define MUI_UNICON "${MARK}"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\GitLuneo.exe"
!define MUI_FINISHPAGE_RUN_NOTCHECKED
!define MUI_INSTFILESPAGE_PROGRESSBAR smooth
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "French"

LangString GitOption ${LANG_FRENCH} "Git pour Windows avec Git Credential Manager"
LangString GitOption ${LANG_ENGLISH} "Git for Windows with Git Credential Manager"
LangString GitInfo ${LANG_FRENCH} "GitLuneo télécharge la dernière version officielle de Git pour la connexion à GitHub et les opérations locales."
LangString GitInfo ${LANG_ENGLISH} "Setup downloads the latest official Git for Windows for GitHub sign-in and local operations."
LangString GitStep ${LANG_FRENCH} "Téléchargement et vérification de Git pour Windows…"
LangString GitStep ${LANG_ENGLISH} "Downloading and verifying Git for Windows…"
LangString GitError ${LANG_FRENCH} "Impossible d’installer Git avec Git Credential Manager. Vérifie ta connexion et réessaie, ou annule l’installation."
LangString GitError ${LANG_ENGLISH} "Git with Git Credential Manager could not be installed. Check your connection and retry, or cancel setup."
LangString RepairGit ${LANG_FRENCH} "Git est installé sans Git Credential Manager. Installer la version officielle de Git pour Windows pour activer la connexion à GitHub ?"
LangString RepairGit ${LANG_ENGLISH} "Git was found without Git Credential Manager. Install the official Git for Windows package for GitHub sign-in?"
LangString DesktopOption ${LANG_FRENCH} "Raccourci sur le bureau"
LangString DesktopOption ${LANG_ENGLISH} "Desktop shortcut"
LangString CloseApp ${LANG_ENGLISH} "Quit GitLuneo before continuing. If the moon is near the Windows clock, right-click it and choose Quit GitLuneo."
LangString CloseApp ${LANG_FRENCH} "Quitte GitLuneo avant de continuer. Si la lune apparaît près de l’heure Windows, fais un clic droit dessus et choisis Quitter GitLuneo."

!define PS '"$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe" -NoLogo -NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -File "$PLUGINSDIR\git.ps1"'

Var GitArgs
Section "$(GitOption)" SEC_GIT
  SectionIn RO
  git_retry:
  DetailPrint "$(GitStep)"
  nsExec::ExecToLog '${PS} $GitArgs'
  Pop $0
  ${If} $0 != 0
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(GitError)" /SD IDCANCEL IDRETRY git_retry
    SetErrorLevel 2
    Abort
  ${EndIf}
SectionEnd

Section "GitLuneo" SEC_MAIN
  SectionIn RO
  SetOutPath "$INSTDIR"
  ; Closing a window may leave a running copy in the notification area.
  IfFileExists "$INSTDIR\GitLuneo.exe" check_running install_files
  check_running:
    ClearErrors
    FileOpen $0 "$INSTDIR\GitLuneo.exe" a
    IfErrors still_running
    FileClose $0
    Goto install_files
  still_running:
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(CloseApp)" /SD IDCANCEL IDRETRY check_running
    SetErrorLevel 1
    Abort
  install_files:
  SetOverwrite on
  File "${PAYLOAD}\GitLuneo.exe"
  File "${PAYLOAD}\LICENSE.txt"
  File "${PAYLOAD}\THIRD-PARTY-NOTICES.txt"
  File "${PAYLOAD}\README.txt"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\GitLuneo.lnk" "$INSTDIR\GitLuneo.exe"
  WriteRegStr HKCU "${KEY}" "DisplayName" "GitLuneo"
  WriteRegStr HKCU "${KEY}" "Publisher" "ozekri"
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\GitLuneo.exe"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
SectionEnd

Section /o "$(DesktopOption)" SEC_DESKTOP
  CreateShortcut "$DESKTOP\GitLuneo.lnk" "$INSTDIR\GitLuneo.exe"
  WriteRegDWORD HKCU "${KEY}" "DesktopShortcut" 1
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_GIT} "$(GitInfo)"
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Function .onInit
  SetShellVarContext current
  StrCpy $LANGUAGE ${LANG_ENGLISH}
  !insertmacro MUI_LANGDLL_DISPLAY
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "GitLuneo requires 64-bit Windows." /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/NOGIT" $1
  IfErrors detect_git skip_git
  detect_git:
    InitPluginsDir
    File /oname=$PLUGINSDIR\git.ps1 "git.ps1"
    nsExec::Exec '${PS} -Check'
    Pop $0
    StrCmp $0 0 skip_git
    StrCmp $0 11 repair_git
    Return
  repair_git:
    MessageBox MB_YESNO|MB_ICONQUESTION "$(RepairGit)" /SD IDNO IDNO skip_git
    StrCpy $GitArgs "-Repair"
    Return
  skip_git:
    SectionSetText ${SEC_GIT} ""
    SectionSetFlags ${SEC_GIT} 0
FunctionEnd

Section "Uninstall"
  SetShellVarContext current
  ClearErrors
  Delete "$INSTDIR\GitLuneo.exe"
  IfErrors 0 +4
    MessageBox MB_OK|MB_ICONSTOP "$(CloseApp)" /SD IDOK
    SetErrorLevel 1
    Abort
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\THIRD-PARTY-NOTICES.txt"
  Delete "$INSTDIR\README.txt"
  Delete "$SMPROGRAMS\GitLuneo.lnk"
  ReadRegDWORD $0 HKCU "${KEY}" "DesktopShortcut"
  ${If} $0 == 1
    Delete "$DESKTOP\GitLuneo.lnk"
  ${EndIf}
  DeleteRegKey HKCU "${KEY}"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
