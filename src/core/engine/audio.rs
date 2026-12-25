use serde::{Deserialize, Serialize};

use crate::core::engine::EngineError;
use crate::core::models::DownloadQualityPreset;

/// Format kontainer audio-only yang didukung Simpan melalui FFmpeg.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioFormat {
    Mp3,
    M4a,
}

impl AudioFormat {
    pub const fn ext(self) -> &'static str {
        match self {
            AudioFormat::Mp3 => "mp3",
            AudioFormat::M4a => "m4a",
        }
    }

    /// Selector format `yt-dlp` yang dioptimalkan untuk setiap kontainer audio.
    pub const fn ytdlp_format_selector(self) -> &'static str {
        match self {
            AudioFormat::Mp3 => "ba/b",
            AudioFormat::M4a => "ba[ext=m4a]/ba/b",
        }
    }

    /// Baik MP3 (ID3v2 APIC) maupun M4A (MP4 `covr`) mendukung embed cover thumbnail.
    pub const fn supports_thumbnail_embedding(self) -> bool {
        true
    }
}

/// Pilihan kualitas/bitrate untuk ekstraksi audio via `yt-dlp --audio-quality`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioQuality {
    #[default]
    Best,
    Kbps320,
    Kbps192,
    Kbps128,
}

impl AudioQuality {
    pub const fn ytdlp_arg(self) -> &'static str {
        match self {
            AudioQuality::Best => "0",
            AudioQuality::Kbps320 => "320K",
            AudioQuality::Kbps192 => "192K",
            AudioQuality::Kbps128 => "128K",
        }
    }
}

/// Konfigurasi ekstraksi audio-only (MP3/M4A) beserta embed metadata & cover thumbnail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioExtractionOptions {
    pub format: AudioFormat,
    pub quality: AudioQuality,
    pub embed_metadata: bool,
    pub embed_thumbnail: bool,
    /// Konversi thumbnail `.webp` ke `.jpg` agar cover art tampil universal di Windows/macOS/mobile.
    pub convert_thumbnails_to_jpg: bool,
}

impl AudioExtractionOptions {
    pub fn new(format: AudioFormat) -> Self {
        Self {
            format,
            quality: AudioQuality::Best,
            embed_metadata: true,
            embed_thumbnail: true,
            convert_thumbnails_to_jpg: true,
        }
    }
}

/// Memeriksa apakah `DownloadQualityPreset` adalah mode ekstraksi audio-only.
pub fn is_audio_preset(preset: &DownloadQualityPreset) -> bool {
    matches!(
        preset,
        DownloadQualityPreset::AudioMp3 | DownloadQualityPreset::AudioM4a
    )
}

/// Mengonversi `DownloadQualityPreset` audio menjadi `AudioExtractionOptions`.
pub fn audio_options_for_preset(
    preset: &DownloadQualityPreset,
    quality: Option<AudioQuality>,
    embed_metadata: bool,
    embed_thumbnail: bool,
) -> Option<AudioExtractionOptions> {
    let format = match preset {
        DownloadQualityPreset::AudioMp3 => AudioFormat::Mp3,
        DownloadQualityPreset::AudioM4a => AudioFormat::M4a,
        _ => return None,
    };

    Some(AudioExtractionOptions {
        format,
        quality: quality.unwrap_or_default(),
        embed_metadata,
        embed_thumbnail,
        convert_thumbnails_to_jpg: true,
    })
}

/// Memastikan binary FFmpeg tersedia sebelum menjalankan ekstraksi audio / embed cover art.
pub fn ensure_ffmpeg_for_audio(ffmpeg_available: bool) -> Result<(), EngineError> {
    if ffmpeg_available {
        Ok(())
    } else {
        Err(EngineError::FfmpegNotFound)
    }
}

/// Merakit argumen CLI `yt-dlp` untuk ekstraksi audio MP3/M4A lengkap dengan
/// metadata judul/artis dan cover thumbnail via FFmpeg.
pub fn build_audio_extraction_args(opts: &AudioExtractionOptions) -> Vec<String> {
    let mut args = vec![
        "-f".to_string(),
        opts.format.ytdlp_format_selector().to_string(),
        "-x".to_string(),
        "--audio-format".to_string(),
        opts.format.ext().to_string(),
        "--audio-quality".to_string(),
        opts.quality.ytdlp_arg().to_string(),
    ];

    if opts.embed_metadata {
        args.push("--embed-metadata".to_string());
    }

    if opts.embed_thumbnail && opts.format.supports_thumbnail_embedding() {
        args.push("--embed-thumbnail".to_string());
        if opts.convert_thumbnails_to_jpg {
            args.push("--convert-thumbnails".to_string());
            args.push("jpg".to_string());
        }
    }

    args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_mp3_extraction_args_with_metadata_and_jpg_cover_art() {
        let mut opts = AudioExtractionOptions::new(AudioFormat::Mp3);
        opts.quality = AudioQuality::Kbps320;

        let args = build_audio_extraction_args(&opts);
        assert_eq!(
            args,
            vec![
                "-f",
                "ba/b",
                "-x",
                "--audio-format",
                "mp3",
                "--audio-quality",
                "320K",
                "--embed-metadata",
                "--embed-thumbnail",
                "--convert-thumbnails",
                "jpg",
            ]
        );
    }

    #[test]
    fn builds_m4a_extraction_args_and_respects_disabled_embedding_flags() {
        let opts = AudioExtractionOptions {
            format: AudioFormat::M4a,
            quality: AudioQuality::Kbps192,
            embed_metadata: false,
            embed_thumbnail: false,
            convert_thumbnails_to_jpg: true,
        };

        let args = build_audio_extraction_args(&opts);
        assert_eq!(
            args,
            vec![
                "-f",
                "ba[ext=m4a]/ba/b",
                "-x",
                "--audio-format",
                "m4a",
                "--audio-quality",
                "192K",
            ]
        );
        assert!(!args.contains(&"--embed-metadata".to_string()));
        assert!(!args.contains(&"--embed-thumbnail".to_string()));
        assert!(!args.contains(&"--convert-thumbnails".to_string()));
    }

    #[test]
    fn maps_audio_presets_and_rejects_video_presets() {
        assert!(is_audio_preset(&DownloadQualityPreset::AudioMp3));
        assert!(is_audio_preset(&DownloadQualityPreset::AudioM4a));
        assert!(!is_audio_preset(&DownloadQualityPreset::P1080));

        let mp3 = audio_options_for_preset(
            &DownloadQualityPreset::AudioMp3,
            Some(AudioQuality::Kbps128),
            true,
            true,
        )
        .expect("MP3 preset should map");
        assert_eq!(mp3.format, AudioFormat::Mp3);
        assert_eq!(mp3.quality, AudioQuality::Kbps128);

        assert!(audio_options_for_preset(&DownloadQualityPreset::Best, None, true, true).is_none());
    }

    #[test]
    fn ensure_ffmpeg_guard_and_audio_quality_serialization_work() {
        assert!(ensure_ffmpeg_for_audio(true).is_ok());
        assert_eq!(
            ensure_ffmpeg_for_audio(false),
            Err(EngineError::FfmpegNotFound)
        );

        let json = serde_json::to_string(&AudioQuality::Kbps320).unwrap();
        assert_eq!(json, "\"kbps320\"");
        let parsed: AudioQuality = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, AudioQuality::Kbps320);
    }

    #[test]
    fn missing_ffmpeg_error_explains_requirement_and_thumbnail_conversion_can_be_disabled() {
        let err = ensure_ffmpeg_for_audio(false)
            .expect_err("missing FFmpeg must fail audio extraction guard");
        assert_eq!(err, EngineError::FfmpegNotFound);
        assert!(err.user_message().to_ascii_lowercase().contains("ffmpeg"));

        let mut opts = AudioExtractionOptions::new(AudioFormat::Mp3);
        opts.convert_thumbnails_to_jpg = false;
        let args = build_audio_extraction_args(&opts);
        assert!(args.contains(&"--embed-thumbnail".to_string()));
        assert!(!args.contains(&"--convert-thumbnails".to_string()));
    }
}
