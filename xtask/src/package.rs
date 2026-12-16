use crate::contracts::read_workspace_version;
use anyhow::{bail, Context, Result};
use std::fs;
use std::path::Path;
use std::process::Command;

/// Assembles `target/release/bundle/macos/OzonSelection.app` containing the native GPUI binary,
/// `ozon-sel-mcp` stdio sidecar, `icon.icns`, and `Info.plist`, ready for `scripts/macos-sign-and-package.sh`.
pub fn stage_macos_app(root: &Path) -> Result<()> {
    let version = read_workspace_version(root)?;
    let release_dir = root.join("target").join("release");
    let app_bin = release_dir.join("ozon-selection-app");
    let mcp_bin = release_dir.join("ozon-sel-mcp");

    for bin in [&app_bin, &mcp_bin] {
        if !bin.exists() {
            bail!(
                "Missing release binary {}. Run `cargo build --release -p ozon-selection-app -p ozon-sel-mcp` first.",
                bin.display()
            );
        }
    }

    let bundle_dir = release_dir
        .join("bundle")
        .join("macos")
        .join("OzonSelection.app");
    if bundle_dir.exists() {
        fs::remove_dir_all(&bundle_dir)?;
    }

    let macos_dir = bundle_dir.join("Contents").join("MacOS");
    let res_dir = bundle_dir.join("Contents").join("Resources");
    fs::create_dir_all(&macos_dir)?;
    fs::create_dir_all(&res_dir)?;

    fs::copy(&app_bin, macos_dir.join("ozon-selection-app"))?;
    fs::copy(&mcp_bin, macos_dir.join("ozon-sel-mcp"))?;

    let icns = root.join("resources").join("icons").join("icon.icns");
    if icns.exists() {
        fs::copy(&icns, res_dir.join("icon.icns"))?;
    }

    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>zh_CN</string>
  <key>CFBundleDisplayName</key>
  <string>Ozon 智能选品</string>
  <key>CFBundleExecutable</key>
  <string>ozon-selection-app</string>
  <key>CFBundleIconFile</key>
  <string>icon.icns</string>
  <key>CFBundleIdentifier</key>
  <string>com.ozon-selection.toolbox</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>OzonSelection</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>{version}</string>
  <key>CFBundleVersion</key>
  <string>{version}</string>
  <key>LSMinimumSystemVersion</key>
  <string>11.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
"#
    );
    fs::write(bundle_dir.join("Contents").join("Info.plist"), plist)?;

    println!(
        "[PACKAGE] Staged macOS bundle -> {} (v{version})",
        bundle_dir.display()
    );
    Ok(())
}

/// Renders the UTF-8 BOM NSIS script so `makensis` parses Chinese UI strings identically on
/// English CI runners and supports seamless in-place upgrade over legacy Tauri installations.
fn render_windows_nsi(
    version: &str,
    out_file: &Path,
    icon_ico: &Path,
    app_exe: &Path,
    mcp_exe: &Path,
) -> String {
    format!(
        "\u{FEFF}Unicode true\r\n\
!include \"MUI2.nsh\"\r\n\
!include \"LogicLib.nsh\"\r\n\
\r\n\
Name \"Ozon 智能选品 v{version}\"\r\n\
OutFile \"{out_file}\"\r\n\
InstallDir \"$LOCALAPPDATA\\Programs\\OzonSelection\"\r\n\
InstallDirRegKey HKCU \"Software\\ozon-selection\\OzonSelection\" \"\"\r\n\
RequestExecutionLevel user\r\n\
SetCompressor /SOLID lzma\r\n\
\r\n\
!define UNINST_KEY \"Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\OzonSelection\"\r\n\
!define APP_REG_KEY \"Software\\ozon-selection\\OzonSelection\"\r\n\
\r\n\
!define MUI_ICON \"{icon}\"\r\n\
!define MUI_UNICON \"{icon}\"\r\n\
!define MUI_ABORTWARNING\r\n\
\r\n\
!insertmacro MUI_PAGE_WELCOME\r\n\
!insertmacro MUI_PAGE_DIRECTORY\r\n\
!insertmacro MUI_PAGE_INSTFILES\r\n\
!define MUI_FINISHPAGE_RUN \"$INSTDIR\\ozon-selection-app.exe\"\r\n\
!insertmacro MUI_PAGE_FINISH\r\n\
\r\n\
!insertmacro MUI_UNPAGE_CONFIRM\r\n\
!insertmacro MUI_UNPAGE_INSTFILES\r\n\
\r\n\
!insertmacro MUI_LANGUAGE \"SimpChinese\"\r\n\
\r\n\
Function .onInit\r\n\
  ; Detect previous installation (compatible with legacy main-branch Tauri NSIS keys)\r\n\
  ReadRegStr $R0 HKCU \"${{UNINST_KEY}}\" \"UninstallString\"\r\n\
  ReadRegStr $R1 HKCU \"${{UNINST_KEY}}\" \"DisplayVersion\"\r\n\
  ReadRegStr $R2 HKCU \"${{APP_REG_KEY}}\" \"\"\r\n\
  ${{If}} $R2 == \"\"\r\n\
    ReadRegStr $R2 HKCU \"${{UNINST_KEY}}\" \"InstallLocation\"\r\n\
    ; Strip optional surrounding quotes written by Tauri NSIS\r\n\
    StrCpy $R3 $R2 1\r\n\
    ${{If}} $R3 == '\"'\r\n\
      StrCpy $R2 $R2 \"\" 1\r\n\
      StrLen $R4 $R2\r\n\
      IntOp $R4 $R4 - 1\r\n\
      StrCpy $R2 $R2 $R4\r\n\
    ${{EndIf}}\r\n\
  ${{EndIf}}\r\n\
  ${{If}} $R2 != \"\"\r\n\
    StrCpy $INSTDIR $R2\r\n\
  ${{EndIf}}\r\n\
\r\n\
  ${{If}} $R0 != \"\"\r\n\
    ${{If}} $R1 == \"\"\r\n\
      StrCpy $R1 \"旧版本\"\r\n\
    ${{EndIf}}\r\n\
    IfSilent do_upgrade\r\n\
    MessageBox MB_YESNO|MB_ICONQUESTION \"检测到已安装 Ozon 智能选品（$R1，位于 $INSTDIR）。$\\r$\\n$\\r$\\n是否卸载旧版本并升级覆盖安装 v{version}？$\\r$\\n（您的本地选品数据、历史报告与系统钥匙串凭证将完全保留）\" IDYES do_upgrade\r\n\
    Abort\r\n\
  do_upgrade:\r\n\
    nsExec::ExecToLog 'taskkill /F /IM ozon-selection-app.exe'\r\n\
    Pop $R9\r\n\
    nsExec::ExecToLog 'taskkill /F /IM ozon-sel-mcp.exe'\r\n\
    Pop $R9\r\n\
    ExecWait '$R0 /S _?=$INSTDIR'\r\n\
    Delete \"$INSTDIR\\uninstall.exe\"\r\n\
    Delete \"$INSTDIR\\Uninstall.exe\"\r\n\
    RMDir /r \"$INSTDIR\\resources\"\r\n\
  ${{EndIf}}\r\n\
FunctionEnd\r\n\
\r\n\
Section \"Install\"\r\n\
  nsExec::ExecToLog 'taskkill /F /IM ozon-selection-app.exe'\r\n\
  Pop $R9\r\n\
  nsExec::ExecToLog 'taskkill /F /IM ozon-sel-mcp.exe'\r\n\
  Pop $R9\r\n\
\r\n\
  SetOutPath \"$INSTDIR\"\r\n\
  RMDir /r \"$INSTDIR\\resources\"\r\n\
  Delete \"$INSTDIR\\Uninstall.exe\"\r\n\
  File \"{app}\"\r\n\
  File \"{mcp}\"\r\n\
  WriteUninstaller \"$INSTDIR\\uninstall.exe\"\r\n\
\r\n\
  ; Clean up legacy Tauri shortcuts if present\r\n\
  Delete \"$DESKTOP\\OzonSelection.lnk\"\r\n\
  Delete \"$SMPROGRAMS\\OzonSelection.lnk\"\r\n\
\r\n\
  CreateDirectory \"$SMPROGRAMS\\OzonSelection\"\r\n\
  CreateShortcut \"$SMPROGRAMS\\OzonSelection\\Ozon 智能选品.lnk\" \"$INSTDIR\\ozon-selection-app.exe\"\r\n\
  CreateShortcut \"$SMPROGRAMS\\OzonSelection\\卸载 Ozon 智能选品.lnk\" \"$INSTDIR\\uninstall.exe\"\r\n\
  CreateShortcut \"$DESKTOP\\Ozon 智能选品.lnk\" \"$INSTDIR\\ozon-selection-app.exe\"\r\n\
\r\n\
  WriteRegStr HKCU \"${{APP_REG_KEY}}\" \"\" \"$INSTDIR\"\r\n\
  WriteRegStr HKCU \"${{UNINST_KEY}}\" \"DisplayName\" \"Ozon 智能选品\"\r\n\
  WriteRegStr HKCU \"${{UNINST_KEY}}\" \"DisplayVersion\" \"{version}\"\r\n\
  WriteRegStr HKCU \"${{UNINST_KEY}}\" \"Publisher\" \"ozon-selection\"\r\n\
  WriteRegStr HKCU \"${{UNINST_KEY}}\" \"InstallLocation\" \"$INSTDIR\"\r\n\
  WriteRegStr HKCU \"${{UNINST_KEY}}\" \"UninstallString\" '\"$INSTDIR\\uninstall.exe\"'\r\n\
  WriteRegStr HKCU \"${{UNINST_KEY}}\" \"DisplayIcon\" \"$INSTDIR\\ozon-selection-app.exe\"\r\n\
  WriteRegDWORD HKCU \"${{UNINST_KEY}}\" \"NoModify\" 1\r\n\
  WriteRegDWORD HKCU \"${{UNINST_KEY}}\" \"NoRepair\" 1\r\n\
SectionEnd\r\n\
\r\n\
Section \"Uninstall\"\r\n\
  nsExec::ExecToLog 'taskkill /F /IM ozon-selection-app.exe'\r\n\
  Pop $R9\r\n\
  nsExec::ExecToLog 'taskkill /F /IM ozon-sel-mcp.exe'\r\n\
  Pop $R9\r\n\
  Delete \"$INSTDIR\\ozon-selection-app.exe\"\r\n\
  Delete \"$INSTDIR\\ozon-sel-mcp.exe\"\r\n\
  Delete \"$INSTDIR\\uninstall.exe\"\r\n\
  Delete \"$INSTDIR\\Uninstall.exe\"\r\n\
  RMDir /r \"$INSTDIR\\resources\"\r\n\
  RMDir \"$INSTDIR\"\r\n\
  Delete \"$DESKTOP\\Ozon 智能选品.lnk\"\r\n\
  Delete \"$DESKTOP\\OzonSelection.lnk\"\r\n\
  Delete \"$SMPROGRAMS\\OzonSelection\\Ozon 智能选品.lnk\"\r\n\
  Delete \"$SMPROGRAMS\\OzonSelection\\卸载 Ozon 智能选品.lnk\"\r\n\
  RMDir \"$SMPROGRAMS\\OzonSelection\"\r\n\
  DeleteRegKey HKCU \"${{APP_REG_KEY}}\"\r\n\
  DeleteRegKey HKCU \"${{UNINST_KEY}}\"\r\n\
SectionEnd\r\n",
        out_file = out_file.display(),
        icon = icon_ico.display(),
        app = app_exe.display(),
        mcp = mcp_exe.display(),
    )
}

/// Generates a single Windows NSIS installer (`target/release/bundle/nsis/OzonSelection_<version>_x64-setup.exe`)
/// bundling `ozon-selection-app.exe` and `ozon-sel-mcp.exe`.
pub fn package_windows(root: &Path) -> Result<()> {
    let version = read_workspace_version(root)?;
    let release_dir = root.join("target").join("release");
    let app_exe = release_dir.join("ozon-selection-app.exe");
    let mcp_exe = release_dir.join("ozon-sel-mcp.exe");

    for bin in [&app_exe, &mcp_exe] {
        if !bin.exists() {
            bail!(
                "Missing release binary {}. Run `cargo build --release -p ozon-selection-app -p ozon-sel-mcp` first.",
                bin.display()
            );
        }
    }

    let nsis_dir = release_dir.join("bundle").join("nsis");
    fs::create_dir_all(&nsis_dir)?;
    let out_installer = nsis_dir.join(format!("OzonSelection_{version}_x64-setup.exe"));
    let icon_ico = root.join("resources").join("icons").join("icon.ico");
    let nsi_path = nsis_dir.join("installer.nsi");

    let nsi_script = render_windows_nsi(&version, &out_installer, &icon_ico, &app_exe, &mcp_exe);
    fs::write(&nsi_path, nsi_script.as_bytes())?;

    let makensis = if Path::new(r"C:\Program Files (x86)\NSIS\makensis.exe").exists() {
        r"C:\Program Files (x86)\NSIS\makensis.exe"
    } else {
        "makensis"
    };
    let status = Command::new(makensis)
        .arg(&nsi_path)
        .current_dir(root)
        .status()
        .context("Failed to execute `makensis`. Install NSIS (available by default on GitHub Actions windows-latest).")?;
    if !status.success() {
        bail!("makensis failed with exit code {:?}", status.code());
    }

    println!(
        "[PACKAGE] Built Windows NSIS installer -> {}",
        out_installer.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_nsi_starts_with_utf8_bom_and_detects_legacy_tauri_install() {
        let script = render_windows_nsi(
            "0.1.0",
            Path::new(r"C:\out\OzonSelection_0.1.0_x64-setup.exe"),
            Path::new(r"C:\res\icon.ico"),
            Path::new(r"C:\bin\ozon-selection-app.exe"),
            Path::new(r"C:\bin\ozon-sel-mcp.exe"),
        );
        assert!(script.as_bytes().starts_with(&[0xEF, 0xBB, 0xBF]));
        assert!(script.contains("Unicode true"));
        assert!(script.contains(r#"InstallDirRegKey HKCU "Software\ozon-selection\OzonSelection" """#));
        assert!(script.contains("Function .onInit"));
        assert!(script.contains("Name \"Ozon 智能选品 v0.1.0\""));
    }
}
