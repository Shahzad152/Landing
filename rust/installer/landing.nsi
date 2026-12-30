; Landing's installer: for this user only, so Windows asks nothing. Made by build.ps1.
Unicode true
SetCompressor /SOLID lzma
!include MUI2.nsh
!include FileFunc.nsh
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Landing"

Name "Landing"
OutFile "..\target\Landing-Setup-${VERSION}.exe"
InstallDir "$LOCALAPPDATA\Programs\Landing"
InstallDirRegKey HKCU "${KEY}" "InstallLocation"
RequestExecutionLevel user
ManifestDPIAware true
VIProductVersion "${VERSION}.0"
VIAddVersionKey ProductName "Landing"
VIAddVersionKey FileDescription "Landing Setup"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey LegalCopyright ""

!define MUI_ICON "..\..\assets\icon.ico"
!define MUI_UNICON "..\..\assets\icon.ico"
!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_DIRECTORY
!define MUI_COMPONENTSPAGE_NODESC
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\Landing.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; Closes a running dock and gives it time to go
!macro CLOSE how
  IfFileExists "$INSTDIR\Landing.exe" 0 +3
    ExecWait '"$INSTDIR\Landing.exe" ${how}'
    Sleep 1200
!macroend

Section "Landing"
  SectionIn RO
  ; (the dock before this one, made with Electron, has a file of the same name: it is not written over)
  IfFileExists "$INSTDIR\resources\app.asar" 0 +3
    MessageBox MB_ICONSTOP "Another Landing is installed in this folder. Please pick another one, or remove that first." /SD IDOK
    Abort
  !insertmacro CLOSE "--quit"
  SetOutPath "$INSTDIR"
  File "/oname=Landing.exe" "..\target\release\landing.exe"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortCut "$SMPROGRAMS\Landing.lnk" "$INSTDIR\Landing.exe"
  CreateShortCut "$SMPROGRAMS\Landing - show the Windows taskbar.lnk" "$INSTDIR\Landing.exe" "--restore-taskbar"
  WriteRegStr HKCU "${KEY}" "DisplayName" "Landing"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\Landing.exe"
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $1 $2 $3
  WriteRegDWORD HKCU "${KEY}" "EstimatedSize" $1
SectionEnd
Section "Shortcut on the desktop" DESK
  CreateShortCut "$DESKTOP\Landing.lnk" "$INSTDIR\Landing.exe"
SectionEnd

Section "Uninstall"
  !insertmacro CLOSE "--restore-taskbar"
  ; (only its own entry; the settings stay for the next time)
  ReadRegStr $1 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "app.nimbusdock"
  StrCmp $1 '"$INSTDIR\Landing.exe"' 0 +2
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "app.nimbusdock"
  Delete "$INSTDIR\Landing.exe"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Landing.lnk"
  Delete "$SMPROGRAMS\Landing - show the Windows taskbar.lnk"
  Delete "$DESKTOP\Landing.lnk"
  DeleteRegKey HKCU "${KEY}"
SectionEnd
