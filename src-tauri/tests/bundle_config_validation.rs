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
