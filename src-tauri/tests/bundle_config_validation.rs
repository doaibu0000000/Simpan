use std::fs;
use std::path::PathBuf;

use serde_json::Value;

fn tauri_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn tauri_conf_declares_valid_window_metadata_targets_and_existing_icons() {
    let conf_path = tauri_root().join("tauri.conf.json");
    let raw = fs::read_to_string(&conf_path).expect("read src-tauri/tauri.conf.json");
    let json: Value = serde_json::from_str(&raw).expect("parse tauri.conf.json as valid JSON");

    assert_eq!(json["productName"].as_str(), Some("Simpan"));
    assert_eq!(json["identifier"].as_str(), Some("dev.doaibu.simpan"));

    // Validasi dimensi dan metadata jendela utama
    let window = &json["app"]["windows"][0];
    let width = window["width"].as_u64().expect("window width");
    let height = window["height"].as_u64().expect("window height");
    let min_width = window["minWidth"].as_u64().expect("window minWidth");
    let min_height = window["minHeight"].as_u64().expect("window minHeight");
    assert!(min_width <= width, "minWidth ({min_width}) must be <= width ({width})");
    assert!(min_height <= height, "minHeight ({min_height}) must be <= height ({height})");
    assert_eq!(window["center"].as_bool(), Some(true));
    assert_eq!(window["resizable"].as_bool(), Some(true));

    // Validasi CSP & metadata bundler
    let csp = json["app"]["security"]["csp"]
        .as_str()
        .expect("security.csp configured");
    assert!(csp.contains("default-src 'self'"));
    assert!(csp.contains("img-src"));

    let bundle = &json["bundle"];
    assert_eq!(bundle["active"].as_bool(), Some(true));
    assert!(!bundle["publisher"].as_str().unwrap_or("").is_empty());
    assert!(!bundle["shortDescription"].as_str().unwrap_or("").is_empty());
    assert!(!bundle["longDescription"].as_str().unwrap_or("").is_empty());

    let targets: Vec<&str> = bundle["targets"]
        .as_array()
        .expect("bundle.targets array")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    for expected in ["nsis", "msi", "dmg", "deb", "appimage"] {
        assert!(
            targets.contains(&expected),
            "expected installer target '{expected}' in {targets:?}"
        );
    }

    // Pastikan seluruh ikon yang direferensikan tauri.conf.json benar-benar ada dan non-kosong
    let icons = bundle["icon"].as_array().expect("bundle.icon array");
    assert!(icons.len() >= 5, "expected multi-platform icon set");
    for icon_val in icons {
        let rel = icon_val.as_str().expect("icon path string");
        let full = tauri_root().join(rel);
        let meta = fs::metadata(&full)
            .unwrap_or_else(|err| panic!("missing bundle icon '{}': {err}", full.display()));
        assert!(meta.is_file(), "icon '{}' is not a file", full.display());
        assert!(meta.len() > 256, "icon '{}' looks unexpectedly empty ({} bytes)", full.display(), meta.len());
    }
}

#[test]
fn release_profile_version_sync_and_svg_source_icon_are_valid() {
    let repo_root = tauri_root()
        .parent()
        .expect("repo root above src-tauri")
        .to_path_buf();

    // 1. Verifikasi profil release pada Cargo.toml memuat optimasi ukuran (lto & strip)
    let cargo_toml = fs::read_to_string(tauri_root().join("Cargo.toml"))
        .expect("read src-tauri/Cargo.toml");
    let release_section = cargo_toml
        .split("[profile.release]")
        .nth(1)
        .expect("Cargo.toml must define [profile.release]");
    assert!(
        release_section.contains("lto = true"),
        "expected lto = true in [profile.release]"
    );
    assert!(
        release_section.contains("strip = true"),
        "expected strip = true in [profile.release]"
    );

    // 2. Verifikasi sinkronisasi nomor versi antara Cargo.toml, tauri.conf.json, dan package.json
    let cargo_version = env!("CARGO_PKG_VERSION");
    let tauri_conf: Value = serde_json::from_str(
        &fs::read_to_string(tauri_root().join("tauri.conf.json"))
            .expect("read src-tauri/tauri.conf.json"),
    )
    .expect("parse tauri.conf.json");
    let package_json: Value = serde_json::from_str(
        &fs::read_to_string(repo_root.join("package.json")).expect("read package.json"),
    )
    .expect("parse package.json");

    assert_eq!(
        tauri_conf["version"].as_str(),
        Some(cargo_version),
        "tauri.conf.json version must match Cargo.toml ({cargo_version})"
    );
    assert_eq!(
        package_json["version"].as_str(),
        Some(cargo_version),
        "package.json version must match Cargo.toml ({cargo_version})"
    );

    // 3. Verifikasi aset sumber ikon SVG tersedia & valid
    let svg_path = repo_root.join("public").join("simpan-icon.svg");
    let svg_content = fs::read_to_string(&svg_path)
        .unwrap_or_else(|err| panic!("missing source SVG icon '{}': {err}", svg_path.display()));
    let trimmed = svg_content.trim();
    assert!(trimmed.starts_with("<svg"), "public/simpan-icon.svg must start with <svg");
    assert!(trimmed.ends_with("</svg>"), "public/simpan-icon.svg must end with </svg>");
    assert!(trimmed.len() > 100, "public/simpan-icon.svg looks unexpectedly short");
}

#[test]
fn diagnostic_version_and_changelog_match_active_release() {
    let repo_root = tauri_root()
        .parent()
        .expect("repo root above src-tauri")
        .to_path_buf();
    let cargo_version = env!("CARGO_PKG_VERSION");

    // 1. Pastikan APP_DIAGNOSTIC_VERSION di frontend selalu sinkron dengan Cargo.toml / package.json
    let diagnostics_ts = fs::read_to_string(repo_root.join("src").join("lib").join("diagnostics.ts"))
        .expect("read src/lib/diagnostics.ts");
    let expected_const = format!("export const APP_DIAGNOSTIC_VERSION = \"{cargo_version}\";");
    assert!(
        diagnostics_ts.contains(&expected_const),
        "src/lib/diagnostics.ts must declare `{expected_const}`"
    );

    // 2. Pastikan CHANGELOG.md memuat tajuk rilis aktif `## [<version>]`
    let changelog = fs::read_to_string(repo_root.join("CHANGELOG.md"))
        .expect("read CHANGELOG.md");
    let expected_heading = format!("## [{cargo_version}]");
    assert!(
        changelog.lines().any(|line| line.starts_with(&expected_heading)),
        "CHANGELOG.md must contain a release heading starting with `{expected_heading}`"
    );
}
