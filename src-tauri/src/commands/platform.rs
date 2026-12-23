use serde::{Deserialize, Serialize};

use crate::core::platform::{detect_platform_url, ParsedPlatformUrl};

/// Respons terstruktur untuk Tauri IPC command `detect_platform`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformDetectionResponse {
    pub supported: bool,
    pub parsed: Option<ParsedPlatformUrl>,
    pub error_code: Option<String>,
    pub message: Option<String>,
}

/// Tauri IPC command untuk mendeteksi dan menormalisasi URL dari 7 platform publik Simpan.
#[tauri::command]
pub fn detect_platform(url: String) -> PlatformDetectionResponse {
    match detect_platform_url(&url) {
        Ok(parsed) => PlatformDetectionResponse {
            supported: true,
            parsed: Some(parsed),
            error_code: None,
            message: None,
        },
        Err(err) => PlatformDetectionResponse {
            supported: false,
            parsed: None,
            error_code: Some(err.code().to_string()),
            message: Some(err.message()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::models::Platform;

    #[test]
    fn detect_platform_command_returns_parsed_payload_for_valid_url() {
        let response = detect_platform("https://www.pinterest.com/pin/123456789012345/".to_string());
        assert!(response.supported);
        assert_eq!(response.error_code, None);
        assert_eq!(response.message, None);

        let parsed = response
            .parsed
            .as_ref()
            .expect("should contain parsed URL");
        assert_eq!(parsed.platform, Platform::Pinterest);
        assert_eq!(parsed.content_id.as_deref(), Some("123456789012345"));

        let json = serde_json::to_string(&response).expect("serialize PlatformDetectionResponse");
        let roundtrip: PlatformDetectionResponse =
            serde_json::from_str(&json).expect("deserialize PlatformDetectionResponse");
        assert_eq!(roundtrip, response);
    }

    #[test]
    fn detect_platform_command_returns_friendly_error_for_unsupported_url() {
        let response = detect_platform("https://example.com/video/123".to_string());
        assert!(!response.supported);
        assert_eq!(response.parsed, None);
        assert_eq!(
            response.error_code.as_deref(),
            Some("unsupported_platform")
        );
        assert!(response
            .message
            .as_deref()
            .unwrap_or_default()
            .contains("example.com"));
    }

    #[test]
    fn detect_platform_command_handles_empty_invalid_and_unsupported_path_errors() {
        let empty = detect_platform("   ".to_string());
        assert!(!empty.supported);
        assert_eq!(empty.error_code.as_deref(), Some("empty_input"));
        assert!(empty.message.is_some());

        let invalid = detect_platform("bukan-tautan".to_string());
        assert!(!invalid.supported);
        assert_eq!(invalid.error_code.as_deref(), Some("invalid_url"));
        assert!(invalid.message.is_some());

        let unsupported_path =
            detect_platform("https://www.pinterest.com/ideas/".to_string());
        assert!(!unsupported_path.supported);
        assert_eq!(
            unsupported_path.error_code.as_deref(),
            Some("unsupported_path")
        );
        assert!(unsupported_path.message.is_some());
    }
}
