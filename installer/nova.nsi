; NOVA Explorer — NSIS installer script (Phase 8).
; Build with:
;   NSISDIR=<nsis-share-dir> makensis installer/nova.nsi
; or on Windows: makensis installer/nova.nsi
; Expects NOVA-Explorer.exe to already exist next to this script's
; project root (see scripts/package-release.sh).

!include "MUI2.nsh"

Name "NOVA Explorer"
OutFile "NOVA-Explorer-Setup.exe"
InstallDir "$PROGRAMFILES64\NOVA Explorer"
InstallDirRegKey HKLM "Software\NOVA Explorer" "InstallDir"
RequestExecutionLevel admin

Unicode True
VIProductVersion "1.0.0.0"
VIAddVersionKey "ProductName" "NOVA Explorer"
VIAddVersionKey "FileDescription" "NOVA Explorer installer"
VIAddVersionKey "FileVersion" "1.0.0.0"
VIAddVersionKey "ProductVersion" "1.0.0"
VIAddVersionKey "LegalCopyright" "2026 NOVA Explorer contributors (MIT)"
VIAddVersionKey "CompanyName" "NOVA Explorer"

!define APPNAME "NOVA Explorer"
!define EXENAME "NOVA-Explorer.exe"

Var StartMenuFolder

Page directory
Page components
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

Section "NOVA Explorer (required)" SEC_MAIN
  SectionIn RO
  SetOutPath "$INSTDIR"
  File "..\NOVA-Explorer.exe"
  File "..\LICENSE"
  File "..\README.md"
  File "..\CHANGELOG.md"

  WriteRegStr HKLM "Software\${APPNAME}" "InstallDir" "$INSTDIR"
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  ; Start menu shortcut
  CreateDirectory "$SMPROGRAMS\${APPNAME}"
  CreateShortCut "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk" "$INSTDIR\${EXENAME}"
  CreateShortCut "$SMPROGRAMS\${APPNAME}\Uninstall.lnk" "$INSTDIR\Uninstall.exe"

  ; ARP (Add/Remove Programs) entry
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
    "DisplayName" "${APPNAME}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
    "DisplayIcon" "$INSTDIR\${EXENAME}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
    "Publisher" "NOVA Explorer contributors"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
    "DisplayVersion" "1.0.0"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
    "UninstallString" "$INSTDIR\Uninstall.exe"
  WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
    "NoModify" 1
  WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
    "NoRepair" 1
SectionEnd

Section "Desktop shortcut" SEC_DESKTOP
  CreateShortCut "$DESKTOP\${APPNAME}.lnk" "$INSTDIR\${EXENAME}"
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\${EXENAME}"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\CHANGELOG.md"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"

  Delete "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk"
  Delete "$SMPROGRAMS\${APPNAME}\Uninstall.lnk"
  RMDir "$SMPROGRAMS\${APPNAME}"
  Delete "$DESKTOP\${APPNAME}.lnk"

  DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}"
  DeleteRegKey HKLM "Software\${APPNAME}"
SectionEnd
