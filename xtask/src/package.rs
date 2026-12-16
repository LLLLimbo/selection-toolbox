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

    let nsi_script = format!(
        r#"Unicode true
!include "MUI2.nsh"

Name "Ozon 智能选品 v{version}"
OutFile "{out_file}"
InstallDir "$LOCALAPPDATA\Programs\OzonSelection"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!define MUI_ICON "{icon}"
!define MUI_UNICON "{icon}"
!define MUI_ABORTWARNING

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\ozon-selection-app.exe"
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "SimpChinese"

Section "Install"
  SetOutPath "$INSTDIR"
  File "{app}"
  File "{mcp}"
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  CreateDirectory "$SMPROGRAMS\OzonSelection"
  CreateShortcut "$SMPROGRAMS\OzonSelection\Ozon 智能选品.lnk" "$INSTDIR\ozon-selection-app.exe"
  CreateShortcut "$SMPROGRAMS\OzonSelection\卸载 Ozon 智能选品.lnk" "$INSTDIR\Uninstall.exe"
  CreateShortcut "$DESKTOP\Ozon 智能选品.lnk" "$INSTDIR\ozon-selection-app.exe"

  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\OzonSelection" "DisplayName" "Ozon 智能选品"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\OzonSelection" "DisplayVersion" "{version}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\OzonSelection" "Publisher" "OzonSelection"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\OzonSelection" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\OzonSelection" "DisplayIcon" "$INSTDIR\ozon-selection-app.exe"
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\ozon-selection-app.exe"
  Delete "$INSTDIR\ozon-sel-mcp.exe"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$DESKTOP\Ozon 智能选品.lnk"
  Delete "$SMPROGRAMS\OzonSelection\Ozon 智能选品.lnk"
  Delete "$SMPROGRAMS\OzonSelection\卸载 Ozon 智能选品.lnk"
  RMDir "$SMPROGRAMS\OzonSelection"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\OzonSelection"
SectionEnd
"#,
        out_file = out_installer.display(),
        icon = icon_ico.display(),
        app = app_exe.display(),
        mcp = mcp_exe.display(),
    );

    fs::write(&nsi_path, nsi_script)?;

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
