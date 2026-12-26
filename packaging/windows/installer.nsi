; AdiLive - per-user Windows installer
Unicode True
RequestExecutionLevel user
SetCompressor /SOLID lzma

!define APP_NAME "AdiLive"
!define APP_VERSION "1.4.2"
!define APP_EXE "AdiLive.exe"
!define APP_ICON "adilive.ico"
!ifndef APP_SOURCE_EXE
  !define APP_SOURCE_EXE "..\..\target\x86_64-pc-windows-msvc\release\AdiLive.exe"
!endif
!ifndef APP_VSTHOST_EXE
  !define APP_VSTHOST_EXE "..\..\target\x86_64-pc-windows-msvc\release\AdiLive-VstHost.exe"
!endif
!ifndef APP_VCAM_DLL
  !define APP_VCAM_DLL "..\..\vcam\target\x86_64-pc-windows-msvc\release\adilive_vcam.dll"
!endif
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\AdiLive"

Name "${APP_NAME}"
!ifndef APP_OUTFILE
  !define APP_OUTFILE "..\..\AdiLive-Setup.exe"
!endif
OutFile "${APP_OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\AdiLive"
InstallDirRegKey HKCU "Software\AdiLive" "InstallDir"
BrandingText "${APP_NAME} ${APP_VERSION}"

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"

!define MUI_ICON "${APP_ICON}"
!define MUI_UNICON "${APP_ICON}"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Open AdiLive now"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "LICENSE.txt"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_UNPAGE_FINISH
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Indonesian"

VIProductVersion "1.4.2.0"
VIAddVersionKey "ProductName" "${APP_NAME}"
VIAddVersionKey "CompanyName" "AdiLive"
VIAddVersionKey "FileDescription" "${APP_NAME} Setup"
VIAddVersionKey "FileVersion" "${APP_VERSION}"
VIAddVersionKey "ProductVersion" "${APP_VERSION}"
VIAddVersionKey "LegalCopyright" "MIT OR Apache-2.0"
!ifndef APP_ORIGINAL_FILENAME
  !define APP_ORIGINAL_FILENAME "AdiLive-Setup.exe"
!endif
VIAddVersionKey "OriginalFilename" "${APP_ORIGINAL_FILENAME}"

Function .onInit
  ${Unless} ${RunningX64}
    MessageBox MB_ICONSTOP|MB_OK "AdiLive requires 64-bit Windows."
    Abort
  ${EndUnless}
FunctionEnd

; Close every process running from the install folder (AdiLive.exe,
; AdiLive-VstHost.exe, scrcpy\adb.exe, scrcpy\scrcpy.exe, ...) before
; overwriting/deleting files. The adb server outlives AdiLive and locks
; scrcpy\AdbWinApi.dll, which used to abort updates with
; "Error opening file for writing". Only processes whose executable is
; inside $INSTDIR are touched; another app's adb/scrcpy is left alone.
; Aborts (before any file is written) if a process refuses to close.
!macro CloseAdiLiveProcesses un
Function ${un}CloseAdiLiveProcesses
  InitPluginsDir
  SetOutPath "$PLUGINSDIR"
  File "close-adilive-processes.ps1"
  retry_close:
  ClearErrors
  ExecWait 'powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -File "$PLUGINSDIR\close-adilive-processes.ps1" -InstallDir "$INSTDIR"' $0
  IfErrors close_failed
  StrCmp $0 "0" close_done
  close_failed:
  MessageBox MB_ICONEXCLAMATION|MB_RETRYCANCEL "AdiLive or one of its helpers (adb/scrcpy) is still running from $INSTDIR and its files cannot be replaced.$\r$\n$\r$\nClose AdiLive completely, then click Retry. Click Cancel to stop without changing anything." IDRETRY retry_close
  Abort
  close_done:
FunctionEnd
!macroend
!insertmacro CloseAdiLiveProcesses ""
!insertmacro CloseAdiLiveProcesses "un."

Section "AdiLive" SecMain
  SectionIn RO
  ; Close the previous copy and its helpers before writing any file
  Call CloseAdiLiveProcesses
  SetOverwrite on
  SetOutPath "$INSTDIR"
  File "/oname=${APP_EXE}" "${APP_SOURCE_EXE}"
  File "${APP_VSTHOST_EXE}"
  File "${APP_VCAM_DLL}"
  SetOutPath "$INSTDIR\scrcpy"
  File /r "..\scrcpy\*.*"
  SetOutPath "$INSTDIR\teddy"
  File /r "..\teddy\*.*"
  SetOutPath "$INSTDIR"
  File "${APP_ICON}"
  File "LICENSE.txt"
  File "..\..\THIRD_PARTY_NOTICES.md"
  File "..\..\README.md"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$DESKTOP\AdiLive.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_ICON}"
  CreateDirectory "$SMPROGRAMS\AdiLive"
  CreateShortcut "$SMPROGRAMS\AdiLive\AdiLive.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_ICON}"
  CreateShortcut "$SMPROGRAMS\AdiLive\Uninstall AdiLive.lnk" "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "Software\AdiLive" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "AdiLive"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "AdiLive"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${APP_ICON}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" "$INSTDIR\Uninstall.exe"
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
SectionEnd

Section "Virtual Camera (Windows 11)" SecVCam
  ; Register COM media source under HKLM (needs admin approval once)
  ExecShell "runas" "regsvr32.exe" '/s "$INSTDIR\adilive_vcam.dll"'
SectionEnd

Section "Uninstall"
  Call un.CloseAdiLiveProcesses
  Delete "$DESKTOP\AdiLive.lnk"
  Delete "$SMPROGRAMS\AdiLive\AdiLive.lnk"
  Delete "$SMPROGRAMS\AdiLive\Uninstall AdiLive.lnk"
  RMDir "$SMPROGRAMS\AdiLive"
  ExecShell "runas" "regsvr32.exe" '/s /u "$INSTDIR\adilive_vcam.dll"'
  Sleep 500
  RMDir /r "$INSTDIR\scrcpy"
  Delete "$INSTDIR\adilive_vcam.dll"
  Delete "$INSTDIR\AdiLive-VstHost.exe"
  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\${APP_ICON}"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\THIRD_PARTY_NOTICES.md"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegKey HKCU "Software\AdiLive"
  MessageBox MB_OK "AdiLive has been removed. Your profile in %APPDATA%\AdiLive was kept."
SectionEnd
