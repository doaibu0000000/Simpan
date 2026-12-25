//! Formatter tampilan ramah manusia berbahasa Indonesia untuk ukuran berkas,
//! durasi, kecepatan unduhan, ETA, persentase, preset kualitas, dan waktu relatif.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::core::engine::audio::AudioQuality;
use crate::core::models::{DownloadQualityPreset, MediaKind, SubtitleDownloadMode};

/// Memformat durasi detik menjadi `MM:SS` atau `H:MM:SS`.
pub fn format_duration(seconds: Option<u64>) -> Option<String> {
    let total = seconds?;
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let secs = total % 60;

    if hours > 0 {
        Some(format!("{hours}:{minutes:02}:{secs:02}"))
    } else {
        Some(format!("{minutes:02}:{secs:02}"))
    }
}

/// Memformat ukuran byte menjadi string ringkas berbahasa Indonesia (mis. `24,8 MB`, `1,25 GB`).
pub fn format_bytes(bytes: Option<u64>) -> Option<String> {
    let b = bytes?;
    if b < 1024 {
        return Some(format!("{b} B"));
    }

    let kb = b as f64 / 1024.0;
    if kb < 1024.0 {
        let formatted = if kb >= 100.0 {
            format!("{}", kb.round() as u64)
        } else {
            format!("{kb:.1}").replace('.', ",")
        };
        return Some(format!("{formatted} KB"));
    }

    let mb = kb / 1024.0;
    if mb < 1024.0 {
        let formatted = if mb >= 100.0 {
            format!("{}", mb.round() as u64)
        } else {
            format!("{mb:.1}").replace('.', ",")
        };
        return Some(format!("{formatted} MB"));
    }

    let gb = mb / 1024.0;
    let formatted = format!("{gb:.2}").replace('.', ",");
    Some(format!("{formatted} GB"))
}

/// Memformat kecepatan unduhan dalam byte/detik (mis. `2,5 MB/dtk`).
pub fn format_speed(bytes_per_sec: Option<u64>) -> Option<String> {
    let b = bytes_per_sec?;
    if b == 0 {
        return None;
    }
    Some(format!("{}/dtk", format_bytes(Some(b))?))
}

/// Memformat estimasi sisa waktu (ETA) dalam detik.
pub fn format_eta(seconds: Option<u64>) -> Option<String> {
    let s = seconds?;
    format_duration(Some(s))
}

/// Memformat persentase progress unduhan yang dibatasi ke `0–100`.
pub fn format_percent(percent: Option<f64>) -> String {
    let Some(p) = percent else {
        return "0%".to_string();
    };
    if !p.is_finite() || p <= 0.0 {
        return "0%".to_string();
    }
    if p >= 100.0 {
        return "100%".to_string();
    }
    format!("{:.1}%", p.clamp(0.0, 100.0)).replace('.', ",")
}

/// Mengonversi `MediaKind` ke label ringkas berbahasa Indonesia.
pub const fn format_media_kind_label(kind: MediaKind) -> &'static str {
    match kind {
        MediaKind::Video => "Video",
        MediaKind::Audio => "Audio",
        MediaKind::Playlist => "Playlist",
        MediaKind::Carousel => "Carousel",
    }
}

/// Mengonversi `DownloadQualityPreset` ke label ringkas UI.
pub fn format_preset_label(preset: &DownloadQualityPreset) -> String {
    match preset {
        DownloadQualityPreset::Best => "Terbaik".to_string(),
        DownloadQualityPreset::P1080 => "1080p HD".to_string(),
        DownloadQualityPreset::P720 => "720p HD".to_string(),
        DownloadQualityPreset::P480 => "480p SD".to_string(),
        DownloadQualityPreset::AudioMp3 => "Audio MP3".to_string(),
        DownloadQualityPreset::AudioM4a => "Audio M4A".to_string(),
        DownloadQualityPreset::SubtitleOnly => "Subtitle SRT".to_string(),
        DownloadQualityPreset::Custom(id) => {
            let base = id.split(['+', '/']).next().unwrap_or(id).trim();
            match base {
                "313" | "401" => "2160p 4K".to_string(),
                "271" | "400" => "1440p 2K".to_string(),
                "137" | "299" | "248" | "399" => "1080p MP4".to_string(),
                "136" | "298" | "247" | "398" => "720p MP4".to_string(),
                "135" | "244" | "397" => "480p MP4".to_string(),
                "18" | "134" | "243" | "396" => "360p MP4".to_string(),
                "133" | "242" | "395" => "240p MP4".to_string(),
                "160" | "278" | "394" => "144p MP4".to_string(),
                "141" => "M4A 256 kbps".to_string(),
                "140" | "140-drc" => "M4A 128 kbps".to_string(),
                "139" | "139-drc" => "M4A 48 kbps".to_string(),
                _ => format!("Format #{base}"),
            }
        }
    }
}

/// Mengonversi `AudioQuality` ke label ramah pengguna.
pub const fn format_audio_quality_label(quality: AudioQuality) -> &'static str {
    match quality {
        AudioQuality::Best => "Terbaik (VBR 0)",
        AudioQuality::Kbps320 => "320 kbps",
        AudioQuality::Kbps192 => "192 kbps",
        AudioQuality::Kbps128 => "128 kbps",
    }
}

/// Mengonversi `SubtitleDownloadMode` ke label ramah pengguna.
pub const fn format_subtitle_mode_label(mode: SubtitleDownloadMode) -> &'static str {
    match mode {
        SubtitleDownloadMode::None => "Tanpa subtitle",
        SubtitleDownloadMode::SrtFile => "Simpan berkas .SRT",
        SubtitleDownloadMode::Embed => "Tanamkan di video",
    }
}

/// Mengembalikan waktu Unix saat ini dalam milidetik.
pub fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Memformat timestamp Unix (ms) menjadi label waktu relatif berbahasa Indonesia.
pub fn format_relative_timestamp(epoch_ms: u64, now_ms: u64) -> String {
    if epoch_ms == 0 {
        return "Baru saja".to_string();
    }

    let diff_secs = now_ms.saturating_sub(epoch_ms) / 1000;
    if diff_secs < 45 {
        return "Baru saja".to_string();
    }

    let diff_mins = diff_secs / 60;
    if diff_mins < 60 {
        return format!("{diff_mins} menit lalu");
    }

    let diff_hours = diff_mins / 60;
    if diff_hours < 24 {
        return format!("{diff_hours} jam lalu");
    }

    let diff_days = diff_hours / 24;
    if diff_days == 1 {
        return "Kemarin".to_string();
    }
    if diff_days < 30 {
        return format!("{diff_days} hari lalu");
    }

    let diff_months = diff_days / 30;
    if diff_months < 12 {
        return format!("{diff_months} bulan lalu");
    }

    let diff_years = diff_days / 365;
    format!("{diff_years} tahun lalu")
}

/// Memformat timestamp Unix (detik) menjadi tanggal UTC ringkas `YYYY-MM-DD HH:MM UTC`
/// (algoritma kalender Howard Hinnant, bebas dependensi eksternal).
pub fn format_utc_timestamp(epoch_secs: u64) -> String {
    let days = (epoch_secs / 86_400) as i64;
    let secs_of_day = epoch_secs % 86_400;
    let hours = secs_of_day / 3600;
    let minutes = (secs_of_day % 3600) / 60;
    let seconds = secs_of_day % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };

    format!("{year:04}-{m:02}-{d:02}T{hours:02}:{minutes:02}:{seconds:02}Z")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_durations_bytes_speed_and_percent() {
        assert_eq!(format_duration(None), None);
        assert_eq!(format_duration(Some(65)).as_deref(), Some("01:05"));
        assert_eq!(format_duration(Some(3661)).as_deref(), Some("1:01:01"));

        assert_eq!(format_bytes(Some(512)).as_deref(), Some("512 B"));
        assert_eq!(format_bytes(Some(2048)).as_deref(), Some("2,0 KB"));
        assert_eq!(
            format_bytes(Some(25 * 1024 * 1024)).as_deref(),
            Some("25,0 MB")
        );
        assert_eq!(
            format_bytes(Some(2 * 1024 * 1024 * 1024)).as_deref(),
            Some("2,00 GB")
        );

        assert_eq!(format_speed(Some(2_097_152)).as_deref(), Some("2,0 MB/dtk"));
        assert_eq!(format_speed(Some(0)), None);

        assert_eq!(format_percent(None), "0%");
        assert_eq!(format_percent(Some(42.56)), "42,6%");
        assert_eq!(format_percent(Some(100.0)), "100%");
    }

    #[test]
    fn formats_relative_and_utc_timestamps() {
        let base = 1_700_000_000_000u64;
        assert_eq!(format_relative_timestamp(base, base + 10_000), "Baru saja");
        assert_eq!(
            format_relative_timestamp(base, base + 180_000),
            "3 menit lalu"
        );
        assert_eq!(
            format_relative_timestamp(base, base + 7_200_000),
            "2 jam lalu"
        );
        assert_eq!(
            format_relative_timestamp(base, base + 90_000_000),
            "Kemarin"
        );
        assert_eq!(format_utc_timestamp(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_utc_timestamp(1_700_000_000), "2023-11-14T22:13:20Z");
    }
}
