!define PRODUCT_NAME "Graffiti"
!define PRODUCT_VERSION "0.1.0"
!define PRODUCT_PUBLISHER "Graffiti"
!define INSTALL_DIR "$LOCALAPPDATA\Programs\Graffiti"

Name "${PRODUCT_NAME}"
OutFile "..\..\dist-windows\Graffiti-GPUI-x64-setup.exe"
InstallDir "${INSTALL_DIR}"
RequestExecutionLevel user

Icon "graphite.ico"
UninstallIcon "graphite.ico"

Page directory
Page instfiles

Section "Install"
  SetOutPath "$INSTDIR"
  File /oname=Graffiti.exe "..\..\src-gpui\target\release\graphite.exe"
  File "..\..\cli\target\release\graphite-cli.exe"
  File "runtime\pdfium.dll"
  File "runtime\PDFIUM-LICENSE.txt"
  File /oname=HostGrotesk-OFL.txt "..\..\src-gpui\assets\OFL.txt"

  CreateShortCut "$DESKTOP\Graffiti.lnk" "$INSTDIR\Graffiti.exe"
  CreateDirectory "$SMPROGRAMS\Graffiti"
  CreateShortCut "$SMPROGRAMS\Graffiti\Graffiti.lnk" "$INSTDIR\Graffiti.exe"

  WriteUninstaller "$INSTDIR\Uninstall.exe"

  ; Register PDF, MDX, and Markdown file associations for current user
  WriteRegStr HKCU "Software\Classes\.pdf\OpenWithProgids" "Graffiti.Document" ""
  WriteRegStr HKCU "Software\Classes\.mdx\OpenWithProgids" "Graffiti.Document" ""
  WriteRegStr HKCU "Software\Classes\.md\OpenWithProgids" "Graffiti.Document" ""
  WriteRegStr HKCU "Software\Classes\.markdown\OpenWithProgids" "Graffiti.Document" ""
  WriteRegStr HKCU "Software\Classes\Graffiti.Document" "" "Graffiti Document"
  WriteRegStr HKCU "Software\Classes\Graffiti.Document\DefaultIcon" "" "$INSTDIR\Graffiti.exe,0"
  WriteRegStr HKCU "Software\Classes\Graffiti.Document\shell\open\command" "" '"$INSTDIR\Graffiti.exe" "%1"'
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\Graffiti.exe"
  Delete "$INSTDIR\graphite-cli.exe"
  Delete "$INSTDIR\pdfium.dll"
  Delete "$INSTDIR\PDFIUM-LICENSE.txt"
  Delete "$INSTDIR\HostGrotesk-OFL.txt"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$DESKTOP\Graffiti.lnk"
  Delete "$SMPROGRAMS\Graffiti\Graffiti.lnk"
  RMDir "$SMPROGRAMS\Graffiti"
  DeleteRegKey HKCU "Software\Classes\Graffiti.Document"
SectionEnd
