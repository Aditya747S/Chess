!include "MUI2.nsh"

!ifndef OUTFILE
  !define OUTFILE "Chess-setup.exe"
!endif
!ifndef DIST_DIR
  !define DIST_DIR "dist"
!endif
!ifndef ICON
  !define ICON "src-tauri\icons\icon.ico"
!endif

Name "Chess"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\Chess"
RequestExecutionLevel user
Icon "${ICON}"
UninstallIcon "${ICON}"

!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section "Chess"
  SetOutPath "$INSTDIR"
  File /r "${DIST_DIR}\*.*"

  CreateShortCut "$SMPROGRAMS\Chess.lnk" "$INSTDIR\chess.exe" "" "$INSTDIR\chess.exe" 0

  ; chess:// URL scheme and .pgn file association (per-user, matches app.chess.desktop).
  WriteRegStr HKCU "Software\Classes\chess" "" "URL:Chess"
  WriteRegStr HKCU "Software\Classes\chess" "URL Protocol" ""
  WriteRegStr HKCU "Software\Classes\chess\DefaultIcon" "" "$INSTDIR\chess.exe,0"
  WriteRegStr HKCU "Software\Classes\chess\shell\open\command" "" '"$INSTDIR\chess.exe" "%1"'
  WriteRegStr HKCU "Software\Classes\.pgn" "" "Chess.pgn"
  WriteRegStr HKCU "Software\Classes\Chess.pgn" "" "PGN chess game"
  WriteRegStr HKCU "Software\Classes\Chess.pgn\DefaultIcon" "" "$INSTDIR\chess.exe,0"
  WriteRegStr HKCU "Software\Classes\Chess.pgn\shell\open\command" "" '"$INSTDIR\chess.exe" "%1"'
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'

  WriteUninstaller "$INSTDIR\Uninstall.exe"
SectionEnd

Section "Uninstall"
  Delete "$SMPROGRAMS\Chess.lnk"
  DeleteRegKey HKCU "Software\Classes\chess"
  DeleteRegKey HKCU "Software\Classes\Chess.pgn"
  ReadRegStr $0 HKCU "Software\Classes\.pgn" ""
  StrCmp $0 "Chess.pgn" 0 chess_pgn_keep
  DeleteRegKey HKCU "Software\Classes\.pgn"
chess_pgn_keep:
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  RMDir /r "$INSTDIR"
SectionEnd
