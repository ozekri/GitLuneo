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

LangString GitOption ${LANG_FRENCH} "Git pour les opérations locales (téléchargement)"
LangString GitOption ${LANG_ENGLISH} "Git for local operations (download)"
LangString GitInfo ${LANG_FRENCH} "Git est facultatif pour se connecter à GitHub. Il permet de cloner, gérer les branches locales et envoyer des commits."
LangString GitInfo ${LANG_ENGLISH} "Git is optional for GitHub sign-in. Use it to clone, manage local branches and push commits."
LangString GitStep ${LANG_FRENCH} "Téléchargement et vérification de Git pour Windows…"
LangString GitStep ${LANG_ENGLISH} "Downloading and verifying Git for Windows…"
LangString GitError ${LANG_FRENCH} "Installation de Git impossible. Réessaie ou clique sur Annuler pour continuer sans Git. La connexion GitHub reste disponible."
LangString GitError ${LANG_ENGLISH} "Git setup failed. Retry or click Cancel to continue without Git. GitHub sign-in is still available."
LangString DesktopOption ${LANG_FRENCH} "Raccourci sur le bureau"
LangString DesktopOption ${LANG_ENGLISH} "Desktop shortcut"

!define PS '"$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe" -NoLogo -NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -File "$PLUGINSDIR\git.ps1"'

Section "$(GitOption)" SEC_GIT
  git_retry:
  DetailPrint "$(GitStep)"
  nsExec::ExecToLog '${PS}'
  Pop $0
  ${If} $0 != 0
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(GitError)" /SD IDCANCEL IDRETRY git_retry
  ${EndIf}
SectionEnd

Section "GitLuneo" SEC_MAIN
  SectionIn RO
  SetOutPath "$INSTDIR"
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
    MessageBox MB_OK|MB_ICONSTOP "Close GitLuneo before uninstalling." /SD IDOK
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
