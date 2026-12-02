; 仅在尚未记住 Installer Language 时显示语言选择框：首次安装会询问，
; 自动更新（passive）与重装沿用 HKCU\Software\LightGuard\LightGuard 中的选择，不再弹框。
; 不要定义 MUI_LANGDLL_ALWAYSSHOW，否则更新也会被语言框挡住。
!define MUI_LANGDLL_WINDOWTITLE "LightGuard 安装语言 / Setup Language"
!define MUI_LANGDLL_INFO "请选择安装界面语言。 Please select a language."

!define LG_SHELL_DLL "$INSTDIR\shell\LightGuardDragHook-v1-20261202.dll"
!define LG_SHELL_CLSID "{2F3B7C8E-6D2A-4A4B-9C8E-1F0D2A7B6C31}"

; 图标已换但安装路径不变时，资源管理器会沿用按路径缓存的旧图标，任务栏继续显示旧盾牌。
; 安装末尾按文件标记缓存失效，升级用户下次启动即可看到新图标。
; CopyHook 必须直接写 64 位注册表视图：NSIS 是 32 位进程，RegDLL 无法加载 x64 DLL。
!macro NSIS_HOOK_POSTINSTALL
  System::Call 'shell32::SHChangeNotify(i 0x00002000, i 0x0005, w "$INSTDIR\${MAINBINARYNAME}.exe", p 0)'
  SetRegView 64
  WriteRegStr HKCU "Software\Classes\CLSID\${LG_SHELL_CLSID}\InprocServer32" "" "${LG_SHELL_DLL}"
  WriteRegStr HKCU "Software\Classes\CLSID\${LG_SHELL_CLSID}\InprocServer32" "ThreadingModel" "Apartment"
  WriteRegDWORD HKCU "Software\Classes\CLSID\${LG_SHELL_CLSID}\InprocServer32" "DragHookProtocol" 1
  WriteRegStr HKCU "Software\Classes\Directory\shellex\CopyHookHandlers\LightGuardDrag" "" "${LG_SHELL_CLSID}"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0x0005, w "${LG_SHELL_DLL}", p 0)'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  SetRegView 64
  DeleteRegKey HKCU "Software\Classes\CLSID\${LG_SHELL_CLSID}"
  DeleteRegKey HKCU "Software\Classes\Directory\shellex\CopyHookHandlers\LightGuardDrag"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  Delete /REBOOTOK "${LG_SHELL_DLL}"
!macroend