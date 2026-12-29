; LyrivoSetup.exe: installs Lyrivo for the current user, without an administrator.
; makensis -DVERSION=x.y.z packaging/windows/lyrivo.nsi, with the programs in dist-windows/.
; Paths are relative to this file's folder. After the installer of Mochi.

Unicode true
SetCompressor /SOLID lzma

!include "MUI2.nsh"
!include "FileFunc.nsh"

!ifndef VERSION
  !define VERSION "0.0.0"
!endif
!define SRC "..\..\dist-windows"
!define UNINST "Software\Microsoft\Windows\CurrentVersion\Uninstall\Lyrivo"

Name "Lyrivo"
OutFile "..\..\LyrivoSetup.exe"
InstallDir "$LOCALAPPDATA\Programs\Lyrivo"
InstallDirRegKey HKCU "${UNINST}" "InstallLocation"
RequestExecutionLevel user
BrandingText "Lyrivo ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Lyrivo"
VIAddVersionKey "FileDescription" "Lyrivo Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"

!define MUI_ICON "..\..\crates\app\assets\icon\lyrivo.ico"
!define MUI_UNICON "..\..\crates\app\assets\icon\lyrivo.ico"
!define MUI_ABORTWARNING
!define MUI_COMPONENTSPAGE_NODESC
!define MUI_FINISHPAGE_RUN "$INSTDIR\lyrivo.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Start Lyrivo"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; A Lyrivo that runs keeps its files locked, also when only its icon in the tray is there.
!macro WAIT_UNTIL_CLOSED
  running:
  IfFileExists "$INSTDIR\lyrivo.exe" 0 free
  ClearErrors
  FileOpen $0 "$INSTDIR\lyrivo.exe" a
  IfErrors 0 closed
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Lyrivo is running. Right-click its icon near the clock, choose Exit, then click Retry." /SD IDCANCEL IDRETRY running
    Abort
  closed:
  FileClose $0
  free:
!macroend

Section "Lyrivo" SecMain
  SectionIn RO
  !insertmacro WAIT_UNTIL_CLOSED
  SetOutPath "$INSTDIR"
  File "${SRC}\*.*"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Lyrivo.lnk" "$INSTDIR\lyrivo.exe"

  WriteRegStr HKCU "${UNINST}" "DisplayName" "Lyrivo"
  WriteRegStr HKCU "${UNINST}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST}" "Publisher" "BardiaT94"
  WriteRegStr HKCU "${UNINST}" "DisplayIcon" "$INSTDIR\lyrivo.exe,0"
  WriteRegStr HKCU "${UNINST}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINST}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINST}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINST}" "EstimatedSize" "$0"
SectionEnd

Section "Desktop shortcut" SecDesktop
  CreateShortcut "$DESKTOP\Lyrivo.lnk" "$INSTDIR\lyrivo.exe"
SectionEnd

; Only our own files go: a folder chosen by hand may hold other things. The library and the
; settings in %APPDATA%\lyrivo stay.
Section "Uninstall"
  !insertmacro WAIT_UNTIL_CLOSED
  Delete "$SMPROGRAMS\Lyrivo.lnk"
  Delete "$DESKTOP\Lyrivo.lnk"
  Delete "$INSTDIR\lyrivo.exe"
  Delete "$INSTDIR\lyrivo-sign-in.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\THIRD-PARTY-NOTICES.txt"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNINST}"
SectionEnd
