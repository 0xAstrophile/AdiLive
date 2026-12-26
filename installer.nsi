; AdiLive installer (NSIS, per-user) - no admin rights required.
;
; Build:
;   makensis installer.nsi
;   makensis /DAPP_VERSION=1.1.2 installer.nsi
;   makensis /DSOURCE_EXE=path\to\AdiLive.exe /DOUT_FILE=dist\AdiLive-Setup.exe installer.nsi
; or use packaging\build-installer.ps1, which syncs the version from
; Cargo.toml automatically.
;
; Installs to %LOCALAPPDATA%\Programs\AdiLive, creates Desktop and
; Start Menu shortcuts, and registers a per-user uninstaller under
; HKCU\...\Uninstall\AdiLive (Settings > Apps > AdiLive > Uninstall).
; User data in %APPDATA%\AdiLive is intentionally kept on uninstall.

Unicode True
RequestExecutionLevel user
SetCompressor lzma
SetCompressorDictSize 16

!ifndef APP_NAME
  !define APP_NAME "AdiLive"
!endif
!ifndef APP_EXE
  !define APP_EXE "AdiLive.exe"
!endif
!ifndef APP_VERSION
  !define APP_VERSION "1.1.2"
!endif
!ifndef APP_PUBLISHER
  !define APP_PUBLISHER "Adi Abdilah"
!endif
!ifndef SOURCE_EXE
  !define SOURCE_EXE "target\x86_64-pc-windows-msvc\release\${APP_EXE}"
!endif
!ifndef OUT_FILE
  !define OUT_FILE "${APP_NAME}-Setup.exe"
!endif
!define APP_URL "https://github.com/0xAstrophile/AdiLive"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP_NAME}"

Name "${APP_NAME}"
Caption "${APP_NAME} ${APP_VERSION} Setup"
OutFile "${OUT_FILE}"
InstallDir "$LOCALAPPDATA\Programs\${APP_NAME}"
InstallDirRegKey HKCU "${UNINSTALL_KEY}" "InstallLocation"
Icon "assets\icon.ico"
UninstallIcon "assets\icon.ico"
BrandingText "${APP_NAME} ${APP_VERSION}"
ShowInstDetails show
ShowUninstDetails show

; Version metadata shown in the Setup file's Properties dialog.
VIProductVersion "${APP_VERSION}.0"
VIAddVersionKey "ProductName" "${APP_NAME}"
VIAddVersionKey "CompanyName" "${APP_PUBLISHER}"
VIAddVersionKey "FileDescription" "${APP_NAME} Setup - native LIVE studio for Windows"
VIAddVersionKey "FileVersion" "${APP_VERSION}"
VIAddVersionKey "ProductVersion" "${APP_VERSION}"
VIAddVersionKey "LegalCopyright" "Copyright (c) 2026 ${APP_PUBLISHER}. MIT License."
VIAddVersionKey "OriginalFilename" "${APP_NAME}-Setup.exe"

!include "MUI2.nsh"
!include "FileFunc.nsh"
!define MUI_ICON "assets\icon.ico"
!define MUI_UNICON "assets\icon.ico"
!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "LICENSE"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Launch ${APP_NAME}"
!define MUI_FINISHPAGE_LINK "AdiLive on GitHub"
!define MUI_FINISHPAGE_LINK_LOCATION "${APP_URL}"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_UNPAGE_FINISH
!insertmacro MUI_LANGUAGE "English"

Function .onInit
  SetShellVarContext current
FunctionEnd

Section "Install"
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  File "/oname=${APP_EXE}" "${SOURCE_EXE}"
  ; Optional sidecar runtime files (bridge, bundled tools): drop them in
  ; a runtime\ folder next to installer.nsi and they ship automatically.
  ; Bundled runtime: FFmpeg/ffplay + Chromium headless shell for the
  ; Browser source. Keep large binaries adjacent for solid LZMA matches.
  SetOutPath "$INSTDIR\runtime"
  File "runtime\ffmpeg.exe"
  File "runtime\ffplay.exe"
  File "runtime\FFMPEG-LICENSE.txt"
  File "runtime\FFMPEG-README.txt"
  SetOutPath "$INSTDIR\runtime\browser"
  File /r "runtime\browser\*.*"
  SetOutPath "$INSTDIR"
  File "LICENSE"
  File "README.md"
  File "CHANGELOG.md"
  File "THIRD_PARTY_NOTICES.md"

  ; Shortcuts (Desktop + Start Menu), using the embedded EXE icon.
  CreateShortcut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
  CreateDirectory "$SMPROGRAMS\${APP_NAME}"
  CreateShortcut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
  CreateShortcut "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk" "$INSTDIR\Uninstall.exe" "" "$INSTDIR\Uninstall.exe" 0

  WriteUninstaller "$INSTDIR\Uninstall.exe"

  ; Per-user uninstall registration (Settings > Apps).
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE},0"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "URLInfoAbout" "${APP_URL}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "HelpLink" "${APP_URL}/issues"
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  ; EstimatedSize (KB) for the Apps list.
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" "$0"
SectionEnd

Section "Uninstall"
  SetShellVarContext current
  Delete "$DESKTOP\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk"
  RMDir "$SMPROGRAMS\${APP_NAME}"

  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\CHANGELOG.md"
  Delete "$INSTDIR\THIRD_PARTY_NOTICES.md"
  Delete "$INSTDIR\Uninstall.exe"
  ; Remove any runtime sidecars installed from runtime\.
  RMDir /r "$INSTDIR\runtime"
  RMDir "$INSTDIR"

  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  ; NOTE: %APPDATA%\AdiLive (scenes, settings, login session) is kept on
  ; purpose so reinstalling restores the studio. Delete it manually for
  ; a completely clean removal.
SectionEnd
