Unicode true
RequestExecutionLevel user
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"
!include "Sections.nsh"
!include "FileFunc.nsh"

!ifndef VERSION
    !define VERSION "3.1.0"
!endif
!ifndef OUTPUT_DIR
    !define OUTPUT_DIR "dist\${VERSION}"
!endif
Name "StillMeter 3"
OutFile "${OUTPUT_DIR}\StillMeter-${VERSION}-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\StillMeter-3"
SetCompressor /SOLID lzma
BrandingText "StillMeter ${VERSION}   /   SILENTGOD0726"
VIProductVersion "3.1.0.0"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "ProductName" "StillMeter"
VIAddVersionKey "FileDescription" "StillMeter Installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "SILENTGOD0726"
!define MUI_ICON "assets/needle.ico"
!define MUI_UNICON "assets/needle.ico"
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
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\StillMeter-3"

Section "StillMeter 主程序" Main
    SectionIn RO
    SetShellVarContext current
    SetOutPath "$INSTDIR"
    File "${OUTPUT_DIR}\StillMeter.exe"
    File "LICENSE"
    File "QUICKSTART.txt"
    File "THIRD-PARTY-NOTICES.txt"
    File "SBOM.cdx.json"
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    WriteRegStr HKCU "${UNKEY}" "DisplayName" "StillMeter 3"
    WriteRegStr HKCU "${UNKEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${UNKEY}" "Publisher" "SILENTGOD0726"
    WriteRegStr HKCU "${UNKEY}" "DisplayIcon" "$INSTDIR\StillMeter.exe,0"
    WriteRegStr HKCU "${UNKEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNKEY}" "UninstallString" '$\"$INSTDIR\Uninstall.exe$\"'
    WriteRegDWORD HKCU "${UNKEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNKEY}" "NoRepair" 1
SectionEnd
Section "桌面快捷方式" Desktop
    CreateShortcut "$DESKTOP\StillMeter 3.lnk" "$INSTDIR\StillMeter.exe" "" "$INSTDIR\StillMeter.exe" 0 SW_SHOWNORMAL "" "StillMeter 3 · 性能监视器"
SectionEnd
Section "开始菜单快捷方式" StartMenu
    CreateShortcut "$SMPROGRAMS\StillMeter 3.lnk" "$INSTDIR\StillMeter.exe" "" "$INSTDIR\StillMeter.exe" 0 SW_SHOWNORMAL "" "StillMeter 3 · 性能监视器"
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
    !insertmacro MUI_DESCRIPTION_TEXT ${Main} "安装到当前用户的本地应用目录，无需管理员权限。"
    !insertmacro MUI_DESCRIPTION_TEXT ${Desktop} "在桌面创建 StillMeter 快捷方式。"
    !insertmacro MUI_DESCRIPTION_TEXT ${StartMenu} "从 Windows 开始菜单搜索并启动 StillMeter。"
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Function .onInit
    ${IfNot} ${RunningX64}
        MessageBox MB_ICONSTOP "此版本需要 64 位 Windows。"
        Abort
    ${EndIf}
    ; Let the in-app updater finish closing without killing another process.
    StrCpy $2 25
    wait_for_window:
    FindWindow $1 "StillMeterV3"
    StrCmp $1 0 ready_to_install
    IntOp $2 $2 - 1
    IntCmp $2 0 prompt_close
    Sleep 120
    Goto wait_for_window
    prompt_close:
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "请先导出需要的记录并退出 StillMeter，再重试安装。" /SD IDCANCEL IDRETRY wait_again
    Abort
    wait_again:
    StrCpy $2 10
    Goto wait_for_window
    ready_to_install:
    ${GetParameters} $0
    ClearErrors
    ${GetOptions} $0 "/Update" $1
    ${IfNot} ${Errors}
        ${IfNot} ${FileExists} "$DESKTOP\StillMeter 3.lnk"
            !insertmacro UnselectSection ${Desktop}
        ${EndIf}
        ${IfNot} ${FileExists} "$SMPROGRAMS\StillMeter 3.lnk"
            !insertmacro UnselectSection ${StartMenu}
        ${EndIf}
    ${EndIf}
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
    Delete "$DESKTOP\StillMeter 3.lnk"
    Delete "$SMPROGRAMS\StillMeter 3.lnk"
    Delete "$INSTDIR\StillMeter.exe"
    Delete "$INSTDIR\LICENSE"
    Delete "$INSTDIR\QUICKSTART.txt"
    Delete "$INSTDIR\THIRD-PARTY-NOTICES.txt"
    Delete "$INSTDIR\SBOM.cdx.json"
    Delete "$INSTDIR\Uninstall.exe"
    RMDir "$INSTDIR"
    DeleteRegKey HKCU "${UNKEY}"
SectionEnd
