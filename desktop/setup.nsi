; The installer for Windows: for this user only, no administrator, one click. Built by tools\pack.ps1.
; The server names the file after itself; that name is given to the program, which so knows where it belongs.
Unicode true
!include "LogicLib.nsh"
Name "繁星"
OutFile "${DIST}\fanstar-setup.exe"
; The same place as the one line for PowerShell uses, so that either takes over from the other.
InstallDir "$LOCALAPPDATA\fan-host\bin"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ManifestDPIAware true
Icon "icon\fanstar.ico"
UninstallIcon "icon\fanstar.ico"
AutoCloseWindow true
ShowInstDetails nevershow
ShowUninstDetails nevershow
BrandingText " "
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "繁星"
VIAddVersionKey "CompanyName" "繁星"
VIAddVersionKey "FileDescription" "繁星 安装程序"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "繁星"
LoadLanguageFile "${NSISDIR}\Contrib\Language files\SimpChinese.nlf"
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles
!define RUN "Software\Microsoft\Windows\CurrentVersion\Run"
!define ENTRY "Software\Microsoft\Windows\CurrentVersion\Uninstall\fan-host"

Section
  ; The one that ends the others lies apart from them: a running program cannot be replaced.
  InitPluginsDir
  SetOutPath $PLUGINSDIR
  File "${DIST}\fanstar.exe"
  File "${DIST}\WebView2Loader.dll"
  nsExec::Exec '"$PLUGINSDIR\fanstar.exe" --stop "$INSTDIR"'
  Pop $0

  SetOutPath $INSTDIR
  SetOverwrite try
  File "${DIST}\fanstar.exe"
  File "${DIST}\WebView2Loader.dll"
  File "${DIST}\fan-host.exe"
  File "${DIST}\fan-watch.exe"
  File "${DIST}\fan-server.exe"
  ${If} ${Errors}
    MessageBox MB_OK|MB_ICONSTOP "文件正在使用，未能安装。请重新启动电脑后再试。" /SD IDOK
    Abort
  ${EndIf}
  ; What an update left half done belongs to the version before.
  RMDir /r "$INSTDIR\new"
  Delete "$INSTDIR\trial"
  Delete "$INSTDIR\back"

  ; The translators are fetched by the program itself. Another list than the one here: they are fetched again.
  SetOutPath "$INSTDIR\adapters"
  File "/oname=$PLUGINSDIR\lock" "${DIST}\package-lock.json"
  nsExec::Exec 'fc.exe /b "$PLUGINSDIR\lock" "$INSTDIR\adapters\package-lock.json"'
  Pop $0
  ${If} $0 != 0
    Delete "$INSTDIR\adapters\ready"
  ${EndIf}
  File "${DIST}\package.json"
  File "${DIST}\package-lock.json"
  SetOutPath "$INSTDIR\licenses"
  File "${DIST}\licenses\*.*"
  SetOutPath $INSTDIR

  ; `fanxing.exe`, its name until 2027, stays until the program itself has changed the shortcuts people pinned to the taskbar.
  Delete "$INSTDIR\licenses\fanxing.txt"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\繁星.lnk" "$INSTDIR\fanstar.exe"
  CreateShortcut "$DESKTOP\繁星.lnk" "$INSTDIR\fanstar.exe"
  WriteRegStr HKCU "${RUN}" "fan-host" '"$INSTDIR\fanstar.exe" --tray'
  DeleteRegKey HKCU "${ENTRY}"
  WriteRegStr HKCU "${ENTRY}" "DisplayName" "繁星"
  WriteRegStr HKCU "${ENTRY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${ENTRY}" "Publisher" "繁星"
  WriteRegStr HKCU "${ENTRY}" "DisplayIcon" "$INSTDIR\fanstar.exe"
  WriteRegStr HKCU "${ENTRY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${ENTRY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${ENTRY}" "NoModify" 1
  WriteRegDWORD HKCU "${ENTRY}" "NoRepair" 1
  Delete "$LOCALAPPDATA\fan-host\uninstall.ps1"
  ${IfNot} ${Silent}
    Exec '"$INSTDIR\fanstar.exe" --from "$EXEFILE" --beside "$EXEDIR"'
  ${EndIf}
SectionEnd

Section "Uninstall"
  InitPluginsDir
  CopyFiles /SILENT "$INSTDIR\fanstar.exe" "$PLUGINSDIR"
  CopyFiles /SILENT "$INSTDIR\WebView2Loader.dll" "$PLUGINSDIR"
  nsExec::Exec '"$PLUGINSDIR\fanstar.exe" --stop "$INSTDIR"'
  Pop $0
  ; The address at Tailscale goes; the data of the server stays in $LOCALAPPDATA\fan-server.
  nsExec::Exec '"$INSTDIR\fan-server.exe" stop --leave'
  Pop $0
  DeleteRegValue HKCU "${RUN}" "fan-host"
  DeleteRegKey HKCU "${ENTRY}"
  Delete "$SMPROGRAMS\繁星.lnk"
  Delete "$DESKTOP\繁星.lnk"
  ; The programs, and what the window kept of its pages. The folders the Bots worked in stay.
  Delete "$INSTDIR\*.exe"
  Delete "$INSTDIR\*.dll"
  Delete "$INSTDIR\*.lock"
  Delete "$INSTDIR\*.log"
  Delete "$INSTDIR\ready"
  Delete "$INSTDIR\good"
  Delete "$INSTDIR\trial"
  Delete "$INSTDIR\back"
  Delete "$INSTDIR\taken_back"
  RMDir /r "$INSTDIR\adapters"
  RMDir /r "$INSTDIR\licenses"
  RMDir /r "$INSTDIR\old"
  RMDir /r "$INSTDIR\new"
  RMDir "$INSTDIR"
  RMDir /r "$LOCALAPPDATA\fan-host\web"
SectionEnd
