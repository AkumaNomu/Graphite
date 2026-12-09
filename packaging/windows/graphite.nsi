!define PRODUCT_NAME "Graphite"
!define PRODUCT_VERSION "0.1.0"
!define PRODUCT_PUBLISHER "Graphite"
!define INSTALL_DIR "$LOCALAPPDATA\Programs\Graphite"

Name "${PRODUCT_NAME}"
OutFile "..\..\dist-windows\Graphite-GPUI-x64-setup.exe"
InstallDir "${INSTALL_DIR}"
RequestExecutionLevel user

Icon "..\..\src-tauri\icons\icon.ico"
UninstallIcon "..\..\src-tauri\icons\icon.ico"

Page directory
Page instfiles

Section "Install"
  SetOutPath "$INSTDIR"
  File /oname=Graphite.exe "..\..\src-gpui\target\release\graphite.exe"
  File "..\..\cli\target\release\graphite-cli.exe"
  File "runtime\pdfium.dll"
  File "runtime\PDFIUM-LICENSE.txt"
  File /oname=HostGrotesk-OFL.txt "..\..\src-gpui\assets\OFL.txt"

  CreateShortCut "$DESKTOP\Graphite.lnk" "$INSTDIR\Graphite.exe"
  CreateDirectory "$SMPROGRAMS\Graphite"
  CreateShortCut "$SMPROGRAMS\Graphite\Graphite.lnk" "$INSTDIR\Graphite.exe"

  WriteUninstaller "$INSTDIR\Uninstall.exe"

  ; Register PDF, MDX, and Markdown file associations for current user
  WriteRegStr HKCU "Software\Classes\.pdf\OpenWithProgids" "Graphite.Document" ""
  WriteRegStr HKCU "Software\Classes\.mdx\OpenWithProgids" "Graphite.Document" ""
  WriteRegStr HKCU "Software\Classes\.md\OpenWithProgids" "Graphite.Document" ""
  WriteRegStr HKCU "Software\Classes\.markdown\OpenWithProgids" "Graphite.Document" ""
  WriteRegStr HKCU "Software\Classes\Graphite.Document" "" "Graphite Document"
  WriteRegStr HKCU "Software\Classes\Graphite.Document\DefaultIcon" "" "$INSTDIR\Graphite.exe,0"
  WriteRegStr HKCU "Software\Classes\Graphite.Document\shell\open\command" "" '"$INSTDIR\Graphite.exe" "%1"'
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\Graphite.exe"
  Delete "$INSTDIR\graphite-cli.exe"
  Delete "$INSTDIR\pdfium.dll"
  Delete "$INSTDIR\PDFIUM-LICENSE.txt"
  Delete "$INSTDIR\HostGrotesk-OFL.txt"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$DESKTOP\Graphite.lnk"
  Delete "$SMPROGRAMS\Graphite\Graphite.lnk"
  RMDir "$SMPROGRAMS\Graphite"
  DeleteRegKey HKCU "Software\Classes\Graphite.Document"
SectionEnd
