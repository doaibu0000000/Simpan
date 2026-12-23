fn main() {
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    if target_os == "windows" && target_env == "gnu" {
        build_windows_gnu();
    } else {
        tauri_build::build();
    }
}

/// Pada toolchain Windows GNU (MinGW GCC modern), `default-manifest.o` bawaan GCC
/// bentrok dengan manifest Common Controls v6 milik Tauri (`.rsrc merge failure`),
/// sedangkan harness unit test `--lib` tidak menerima `libresource.a` sehingga
/// `TaskDialogIndirect` dari `tauri-plugin-dialog` gagal dimuat (`0xc0000139`).
///
/// Solusi bersih lintas target:
/// 1. Biarkan `tauri_build` menyematkan ikon + VERSIONINFO tanpa manifest ganda.
/// 2. Kompilasi satu manifest Common Controls v6 tunggal via `windres` di `OUT_DIR`,
///    lalu pasang lewat override `*endfile` GCC specs agar aktif di `simpan.exe`
///    maupun harness `cargo test` tanpa duplikasi `.rsrc`.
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
