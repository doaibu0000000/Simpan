fn main() {
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    if target_os == "windows" && target_env == "gnu" {
        build_windows_gnu();
    } else {
        tauri_build::build();
    }
}

/// On the Windows GNU toolchain (modern MinGW GCC), GCC's built-in `default-manifest.o`
/// conflicts with Tauri's Common Controls v6 manifest (`.rsrc` merge failure), while the
/// `--lib` test harness skips `libresource.a`, causing `TaskDialogIndirect` from
/// `tauri-plugin-dialog` to fail at load time (`0xc0000139`).
///
/// Cross-target solution:
/// 1. Let `tauri_build` embed the app icon and VERSIONINFO without a duplicate manifest.
/// 2. Compile a single Common Controls v6 manifest via `windres` in `OUT_DIR` and attach
///    it via a GCC `*endfile` specs override so both `simpan.exe` and `cargo test` receive
///    it cleanly without duplicate `.rsrc` sections.
fn build_windows_gnu() {
    let attrs = tauri_build::Attributes::new()
        .windows_attributes(tauri_build::WindowsAttributes::new_without_app_manifest());
    tauri_build::try_build(attrs).expect("failed to run tauri-build");

    let Ok(out_dir) = std::env::var("OUT_DIR") else {
        return;
    };
    let out_path = std::path::PathBuf::from(&out_dir);
    let rc_path = out_path.join("simpan-common-controls.rc");
    let obj_path = out_path.join("simpan-common-controls.o");
    let specs_path = out_path.join("simpan-windows-gnu.specs");

    let manifest_rc = r#"#pragma code_page(65001)
1 24
{
"<assembly xmlns=""urn:schemas-microsoft-com:asm.v1"" manifestVersion=""1.0"">"
"<dependency><dependentAssembly>"
"<assemblyIdentity type=""win32"" name=""Microsoft.Windows.Common-Controls"" version=""6.0.0.0"" processorArchitecture=""*"" publicKeyToken=""6595b64144ccf1df"" language=""*""/>"
"</dependentAssembly></dependency>"
"</assembly>"
}
"#;

    if std::fs::write(&rc_path, manifest_rc).is_err() {
        return;
    }

    let windres_status = std::process::Command::new("windres")
        .arg("-O")
        .arg("coff")
        .arg(&rc_path)
        .arg(&obj_path)
        .status();

    if !matches!(windres_status, Ok(status) if status.success()) || !obj_path.is_file() {
        return;
    }

    let obj_escaped = obj_path.to_string_lossy().replace('\\', "/");
    let specs = format!("*endfile:\n{obj_escaped} crtend.o%s\n");
    if std::fs::write(&specs_path, specs).is_ok() {
        println!("cargo:rustc-link-arg=-specs={}", specs_path.display());
    }
}
