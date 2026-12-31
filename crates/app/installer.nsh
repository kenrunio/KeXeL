; Lists KeXeL under "Open with" and in Settings, Default apps, for the two workbook types.
; Windows 10 and 11 keep the default itself for the person to choose: no program may set it.
; The uninstaller wears the program's icon too.
!define MUI_UNICON "${__FILEDIR__}\icons\icon.ico"
!macro NSIS_HOOK_POSTINSTALL
  WriteRegStr HKCU "Software\Classes\.xlsx\OpenWithProgids" "KeXeL workbook" ""
  WriteRegStr HKCU "Software\Classes\.xls\OpenWithProgids" "KeXeL 97-2003 workbook" ""
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend
!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegValue HKCU "Software\Classes\.xlsx\OpenWithProgids" "KeXeL workbook"
  DeleteRegValue HKCU "Software\Classes\.xls\OpenWithProgids" "KeXeL 97-2003 workbook"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend
