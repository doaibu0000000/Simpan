//! Atomic local JSON persistence for application settings (`settings.json`)
//! and download history (`history.json`) inside the OS app config directory.

pub mod history;
pub mod settings;

pub use history::{
    resolve_history_path, HistoryEntry, HistoryFilter, HistoryQueryResult, HistoryStore,
    DEFAULT_MAX_HISTORY_ENTRIES, HISTORY_FILENAME,
};
pub use settings::{
    normalize_settings, resolve_app_config_dir, resolve_settings_path, validate_filename_template,
    validate_proxy_url, validate_rate_limit, validate_settings, AppSettings, SettingsStore,
    SETTINGS_FILENAME,
};
