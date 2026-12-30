Unicode true
RequestExecutionLevel user
ManifestDPIAware true
SetCompressor /SOLID lzma
SetCompressorDictSize 16
!include "MUI2.nsh"
!include "x64.nsh"
!include "LogicLib.nsh"
!include "Sections.nsh"

!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Violet.Workstation"
!define MUI_ICON "..\..\assets\violet.ico"
!define MUI_UNICON "..\..\assets\violet.ico"
!define MUI_COMPONENTSPAGE_NODESC
Name "Strelitzia"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\Violet"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "FileDescription" "Strelitzia Setup"
VIAddVersionKey "ProductName" "Strelitzia"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Strelitzia"
BrandingText "Strelitzia  ${VERSION}   ·   x64"

!define MUI_PAGE_HEADER_TEXT "$(Heading)"
!define MUI_PAGE_HEADER_SUBTEXT "$(Summary)"
!define MUI_COMPONENTSPAGE_TEXT_TOP "$(Destination)"
!define MUI_COMPONENTSPAGE_TEXT_COMPLIST "$(Options)"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "SimpChinese"

LangString Heading ${LANG_ENGLISH} "Install Strelitzia"
LangString Heading ${LANG_SIMPCHINESE} "安装 Strelitzia"
LangString Summary ${LANG_ENGLISH} "Only your Windows account will use this installation."
LangString Summary ${LANG_SIMPCHINESE} "仅为当前 Windows 用户安装。"
LangString Destination ${LANG_ENGLISH} "Install location$\r$\n$INSTDIR"
LangString Destination ${LANG_SIMPCHINESE} "安装位置$\r$\n$INSTDIR"
LangString Options ${LANG_ENGLISH} "Options"
LangString Options ${LANG_SIMPCHINESE} "安装选项"
LangString Main ${LANG_ENGLISH} "Strelitzia and Start menu shortcut"
LangString Main ${LANG_SIMPCHINESE} "Strelitzia 和开始菜单快捷方式"
LangString Desk ${LANG_ENGLISH} "Desktop shortcut"
LangString Desk ${LANG_SIMPCHINESE} "桌面快捷方式"
LangString Launch ${LANG_ENGLISH} "Open Strelitzia when setup closes"
LangString Launch ${LANG_SIMPCHINESE} "关闭安装程序后启动 Strelitzia"
LangString Busy ${LANG_ENGLISH} "Close Strelitzia before updating. Check that the installation folder is writable."
LangString Busy ${LANG_SIMPCHINESE} "请先关闭 Strelitzia，并确认安装目录可写。"
LangString Occupied ${LANG_ENGLISH} "The destination already contains files from a different installation."
LangString Occupied ${LANG_SIMPCHINESE} "目标目录已有来自其他安装的文件，未覆盖。"

Function .onInit
    ${IfNot} ${RunningX64}
        MessageBox MB_ICONSTOP "Strelitzia requires 64-bit Windows." /SD IDOK
        Abort
    ${EndIf}
    SetRegView 64
    SetShellVarContext current
FunctionEnd

Section "$(Main)" MainSection
    SectionIn RO
    ReadRegStr $0 HKCU "${UNKEY}" "InstallLocation"
    ${If} $0 != "$INSTDIR"
        ${If} ${FileExists} "$INSTDIR\*.*"
            MessageBox MB_ICONSTOP "$(Occupied)" /SD IDOK
            Abort
        ${EndIf}
    ${EndIf}
    SetOutPath "$INSTDIR"
    GetTempFileName $1 "$INSTDIR"
    File /oname=$1 "${SOURCE}/Violet.exe"
    System::Call 'kernel32::MoveFileExW(w r1, w "$INSTDIR\Violet.exe", i 9) i .r0'
    ${If} $0 == 0
        Delete "$1"
        MessageBox MB_ICONSTOP "$(Busy)" /SD IDOK
        Abort
    ${EndIf}
    File "${SOURCE}/README.txt"
    File "${SOURCE}/ThirdPartyNotices.txt"
    File "${SOURCE}/Fonts-OFL.txt"
    File "${SOURCE}/LICENSE.txt"
    WriteUninstaller "$INSTDIR\Uninstall-Violet.exe"
    ; Upgrade only shortcuts created by our registered predecessor.
    ReadRegStr $0 HKCU "${UNKEY}" "InstallLocation"
    ReadRegStr $1 HKCU "${UNKEY}" "DisplayName"
    ${If} $0 == "$INSTDIR"
    ${AndIf} $1 == "Violet"
        Delete "$SMPROGRAMS\Violet\Violet.lnk"
        RMDir "$SMPROGRAMS\Violet"
        ReadRegDWORD $1 HKCU "${UNKEY}" "DesktopShortcut"
        ${If} $1 == 1
        ${AndIf} ${FileExists} "$DESKTOP\Violet.lnk"
        ${AndIfNot} ${FileExists} "$DESKTOP\Strelitzia.lnk"
            Rename "$DESKTOP\Violet.lnk" "$DESKTOP\Strelitzia.lnk"
        ${Else}
            DeleteRegValue HKCU "${UNKEY}" "DesktopShortcut"
        ${EndIf}
    ${EndIf}
    CreateDirectory "$SMPROGRAMS\Strelitzia"
    CreateShortcut "$SMPROGRAMS\Strelitzia\Strelitzia.lnk" "$INSTDIR\Violet.exe"
    WriteRegStr HKCU "${UNKEY}" "DisplayName" "Strelitzia"
    WriteRegStr HKCU "${UNKEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${UNKEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNKEY}" "DisplayIcon" "$INSTDIR\Violet.exe,0"
    WriteRegStr HKCU "${UNKEY}" "UninstallString" '"$INSTDIR\Uninstall-Violet.exe"'
    WriteRegStr HKCU "${UNKEY}" "QuietUninstallString" '"$INSTDIR\Uninstall-Violet.exe" /S'
    WriteRegDWORD HKCU "${UNKEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNKEY}" "NoRepair" 1
    WriteRegDWORD HKCU "${UNKEY}" "EstimatedSize" ${SIZE_KIB}
SectionEnd

Section /o "$(Desk)" DesktopSection
    ReadRegDWORD $0 HKCU "${UNKEY}" "DesktopShortcut"
    ${If} $0 != 1
    ${AndIf} ${FileExists} "$DESKTOP\Strelitzia.lnk"
        Return
    ${EndIf}
    CreateShortcut "$DESKTOP\Strelitzia.lnk" "$INSTDIR\Violet.exe"
    WriteRegDWORD HKCU "${UNKEY}" "DesktopShortcut" 1
SectionEnd

Section /o "$(Launch)" LaunchSection
SectionEnd

Function .onInstSuccess
    ${IfNot} ${Silent}
    ${AndIf} ${SectionIsSelected} ${LaunchSection}
        Exec '"$INSTDIR\Violet.exe"'
    ${EndIf}
FunctionEnd

Section "Uninstall"
    SetRegView 64
    SetShellVarContext current
    ReadRegStr $0 HKCU "${UNKEY}" "InstallLocation"
    ${If} $0 != "$INSTDIR"
        Abort
    ${EndIf}
    ClearErrors
    Delete "$INSTDIR\Violet.exe"
    IfErrors 0 +2
    Abort
    Delete "$INSTDIR\README.txt"
    Delete "$INSTDIR\ThirdPartyNotices.txt"
    Delete "$INSTDIR\Fonts-OFL.txt"
    Delete "$INSTDIR\LICENSE.txt"
    Delete "$SMPROGRAMS\Strelitzia\Strelitzia.lnk"
    RMDir "$SMPROGRAMS\Strelitzia"
    ReadRegDWORD $0 HKCU "${UNKEY}" "DesktopShortcut"
    ${If} $0 == 1
        Delete "$DESKTOP\Strelitzia.lnk"
    ${EndIf}
    DeleteRegKey HKCU "${UNKEY}"
    Delete "$INSTDIR\Uninstall-Violet.exe"
    RMDir "$INSTDIR"
SectionEnd
