Unicode true
RequestExecutionLevel user
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"
!include "Sections.nsh"
!include "FileFunc.nsh"
Name "StillMeter"
OutFile "dist\StillMeter-1.1.0-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\StillMeter"
SetCompressor /SOLID lzma
BrandingText "StillMeter 1.1.0   /   SILENTGOD0726"
VIProductVersion "1.1.0.0"
VIAddVersionKey "ProductName" "StillMeter"
VIAddVersionKey "FileDescription" "StillMeter Installer"
VIAddVersionKey "FileVersion" "1.1.0"
VIAddVersionKey "LegalCopyright" "SILENTGOD0726"
!define MUI_ICON "kirin.ico"
!define MUI_UNICON "kirin.ico"
!define MUI_ABORTWARNING
!define MUI_COMPONENTSPAGE_SMALLDESC
!define MUI_FINISHPAGE_RUN "$INSTDIR\StillMeter.exe"
!define MUI_FINISHPAGE_RUN_TEXT "启动 StillMeter"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\StillMeter"

Section "StillMeter 主程序" Main
    SectionIn RO
    SetShellVarContext current
    SetOutPath "$INSTDIR"
    File "dist\StillMeter.exe"
    File "LICENSE"
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    WriteRegStr HKCU "${UNKEY}" "DisplayName" "StillMeter"
    WriteRegStr HKCU "${UNKEY}" "DisplayVersion" "1.1.0"
    WriteRegStr HKCU "${UNKEY}" "Publisher" "SILENTGOD0726"
    WriteRegStr HKCU "${UNKEY}" "DisplayIcon" "$INSTDIR\StillMeter.exe,0"
    WriteRegStr HKCU "${UNKEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNKEY}" "UninstallString" '$\"$INSTDIR\Uninstall.exe$\"'
    WriteRegDWORD HKCU "${UNKEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNKEY}" "NoRepair" 1
SectionEnd
Section "桌面快捷方式" Desktop
    CreateShortcut "$DESKTOP\StillMeter.lnk" "$INSTDIR\StillMeter.exe" "" "$INSTDIR\StillMeter.exe" 0 SW_SHOWNORMAL "" "StillMeter · 性能监视器"
SectionEnd
Section "开始菜单快捷方式" StartMenu
    CreateShortcut "$SMPROGRAMS\StillMeter.lnk" "$INSTDIR\StillMeter.exe" "" "$INSTDIR\StillMeter.exe" 0 SW_SHOWNORMAL "" "StillMeter · 性能监视器"
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
    !insertmacro MUI_DESCRIPTION_TEXT ${Main} "安装到当前用户的本地应用目录，无需管理员权限。"
    !insertmacro MUI_DESCRIPTION_TEXT ${Desktop} "在桌面创建带有庄方宜图标的快捷方式。"
    !insertmacro MUI_DESCRIPTION_TEXT ${StartMenu} "从 Windows 开始菜单搜索并启动 StillMeter。"
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Function .onInit
    ${IfNot} ${RunningX64}
        MessageBox MB_ICONSTOP "此版本需要 64 位 Windows。"
        Abort
    ${EndIf}
    ${GetParameters} $0
    ClearErrors
    ${GetOptions} $0 "/NoDesktop" $1
    ${IfNot} ${Errors}
        !insertmacro UnselectSection ${Desktop}
    ${EndIf}
    ClearErrors
    ${GetOptions} $0 "/NoStartMenu" $1
    ${IfNot} ${Errors}
        !insertmacro UnselectSection ${StartMenu}
    ${EndIf}
FunctionEnd

Section "Uninstall"
    SetShellVarContext current
    Delete "$DESKTOP\StillMeter.lnk"
    Delete "$SMPROGRAMS\StillMeter.lnk"
    Delete "$INSTDIR\StillMeter.exe"
    Delete "$INSTDIR\LICENSE"
    Delete "$INSTDIR\Uninstall.exe"
    RMDir "$INSTDIR"
    DeleteRegKey HKCU "${UNKEY}"
SectionEnd
