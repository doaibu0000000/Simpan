use std::path::PathBuf;

use crate::core::engine::audio::{
    audio_options_for_preset, build_audio_extraction_args, is_audio_preset, AudioQuality,
};
use crate::core::engine::fast_download::{FastDownloadPlan, PendingHydration};
use crate::core::engine::metadata::{append_optional_cookie_args, is_allowed_meta_cdn_video_url};
use crate::core::engine::EngineError;
use crate::core::models::{DownloadQualityPreset, DownloadRequest, Platform, SubtitleDownloadMode};
use crate::core::platform::detect_platform_url;
use crate::core::platform::tiktok::{
    build_tiktok_filename_stem, build_tiktok_video_format_selector, extract_tiktok_handle,
    TIKTOK_SOUND_OUTPUT_TEMPLATE, TIKTOK_VIDEO_OUTPUT_TEMPLATE, TIKTOK_VIDEO_SORT_SPEC,
};
use crate::core::storage::settings::{validate_proxy_url, validate_rate_limit};

/// Prefiks baris progress terstruktur yang dipancarkan `yt-dlp` (diparsing oleh PR #20).
pub const PROGRESS_PREFIX: &str = "SIMPAN_PROGRESS|";

/// Prefiks baris status post-processing / muxing FFmpeg dari `yt-dlp`.
pub const POSTPROCESS_PREFIX: &str = "SIMPAN_POSTPROCESS|";

/// Prefiks baris path file final yang dicetak `yt-dlp` setelah selesai muxing/move.
pub const FINAL_FILEPATH_PREFIX: &str = "SIMPAN_FILEPATH|";

/// Template progress mesin untuk `yt-dlp --progress-template`.
pub const YTDLP_PROGRESS_TEMPLATE: &str = "download:SIMPAN_PROGRESS|%(progress.status)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s";

/// Template status post-processing FFmpeg untuk `yt-dlp --progress-template`.
pub const YTDLP_POSTPROCESS_TEMPLATE: &str =
    "postprocess:SIMPAN_POSTPROCESS|%(progress.status)s|%(progress.postprocessor)s";

/// Template nama file default yang aman lintas OS (Windows/macOS/Linux).
pub const DEFAULT_OUTPUT_TEMPLATE: &str = "%(title).120B [%(id)s].%(ext)s";

const MAX_SANITIZED_STEM_CHARS: usize = 140;

const WINDOWS_RESERVED_NAMES: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Opsi konfigurasi untuk merakit argumen proses `yt-dlp` unduhan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadCommandOptions {
    pub url: String,
    pub output_dir: String,
    pub preset: DownloadQualityPreset,
    pub audio_quality: Option<AudioQuality>,
    pub custom_filename_stem: Option<String>,
    pub ffmpeg_location: Option<PathBuf>,
    pub embed_subtitles: bool,
    pub subtitle_mode: SubtitleDownloadMode,
    pub subtitle_lang: Option<String>,
    pub include_auto_subtitles: bool,
    pub embed_metadata: bool,
    pub embed_thumbnail: bool,
    pub allow_playlist: bool,
    pub playlist_items: Option<String>,
    /// Batas kecepatan unduhan opsional `yt-dlp --limit-rate` (mis. `"2M"`, `"500K"`).
    pub rate_limit: Option<String>,
    /// URL proxy opsional `yt-dlp --proxy` (`http://`, `https://`, `socks4://`, `socks5://`, `socks5h://`).
    pub proxy_url: Option<String>,
    /// Sumber cookies browser opsional `yt-dlp --cookies-from-browser`.
    pub cookies_from_browser: Option<String>,
    /// Path berkas Netscape `cookies.txt` opsional `yt-dlp --cookies`.
    pub cookies_file: Option<String>,
    /// Rencana unduhan paralel langsung murni Rust (opsional, dari URL stream hasil inspeksi).
    pub direct_plan: Option<FastDownloadPlan>,
    /// Pegangan hidrasi URL stream latar belakang bila pengguna mengklik SIMPAN sebelum hidrasi selesai.
    pub pending_hydration: Option<PendingHydration>,
}

impl DownloadCommandOptions {
    /// Menentukan mode subtitle efektif dengan kompatibilitas mundur terhadap `embed_subtitles`.
    pub fn effective_subtitle_mode(&self) -> SubtitleDownloadMode {
        if self.subtitle_mode != SubtitleDownloadMode::None {
            self.subtitle_mode
        } else if self.embed_subtitles {
            SubtitleDownloadMode::Embed
        } else {
            SubtitleDownloadMode::None
        }
    }
}

impl From<&DownloadRequest> for DownloadCommandOptions {
    fn from(req: &DownloadRequest) -> Self {
        let is_audio = is_audio_preset(&req.preset);
        Self {
            url: req.url.clone(),
            output_dir: req.output_dir.clone(),
            preset: req.preset.clone(),
            audio_quality: None,
            custom_filename_stem: None,
            ffmpeg_location: None,
            embed_subtitles: req.embed_subtitles,
            subtitle_mode: if req.embed_subtitles {
                SubtitleDownloadMode::Embed
            } else {
                SubtitleDownloadMode::None
            },
            subtitle_lang: req.subtitle_lang.clone(),
            include_auto_subtitles: false,
            embed_metadata: is_audio,
            embed_thumbnail: is_audio,
            allow_playlist: false,
            playlist_items: None,
            rate_limit: None,
            proxy_url: None,
            cookies_from_browser: None,
            cookies_file: None,
            direct_plan: None,
            pending_hydration: None,
        }
    }
}

/// Menyanitasi stem nama file agar aman di Windows, macOS, dan Linux:
/// - Menghapus karakter ilegal (`< > : " / \ | ? *`) dan control character.
/// - Mencegah path traversal (`..`) dan nama perangkat tercadang Windows (`CON`, `NUL`, dll.).
/// - Merapikan spasi berlebih, memangkas titik/spasi di tepi, dan membatasi panjang nama.
pub fn sanitize_filename_stem(raw: &str) -> String {
    let mut cleaned = String::with_capacity(raw.len());

    for ch in raw.chars() {
        let is_illegal =
            ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*');
        if is_illegal {
            cleaned.push(' ');
        } else {
            cleaned.push(ch);
        }
    }

    // Hilangkan urutan path traversal `..`
    while cleaned.contains("..") {
        cleaned = cleaned.replace("..", ".");
    }

    // Collapse repeated whitespace into a single space
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim_matches([' ', '.']);

    if trimmed.is_empty() {
        return "simpan-media".to_string();
    }

    // Safely truncate on UTF-8 char boundaries
    let mut truncated: String = trimmed.chars().take(MAX_SANITIZED_STEM_CHARS).collect();
    truncated = truncated.trim_end_matches([' ', '.']).to_string();

    if truncated.is_empty() {
        return "simpan-media".to_string();
    }

    let upper = truncated.to_ascii_uppercase();
    let base_upper = upper.split('.').next().unwrap_or("");
    if WINDOWS_RESERVED_NAMES.contains(&base_upper) {
        return format!("_{truncated}");
    }

    truncated
}

/// Memvalidasi ID format kustom agar hanya memuat karakter selector aman `yt-dlp`.
pub fn validate_custom_format_id(format_id: &str) -> Result<&str, EngineError> {
    let trimmed = format_id.trim();
    if trimmed.is_empty() || trimmed.len() > 64 || trimmed.starts_with('-') {
        return Err(EngineError::InvalidOrUnsupportedUrl {
            message: "ID format kustom tidak valid.".to_string(),
        });
    }

    let valid = trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'_' | b'.' | b'/'));
    if !valid {
        return Err(EngineError::InvalidOrUnsupportedUrl {
            message: "ID format kustom mengandung karakter yang tidak diizinkan.".to_string(),
        });
    }

    Ok(trimmed)
}

/// Memvalidasi kode bahasa subtitle (mis. `id`, `en`, `zh-Hans`, `id,en`).
pub fn validate_subtitle_lang(lang: &str) -> Result<&str, EngineError> {
    let trimmed = lang.trim();
    if trimmed.is_empty() || trimmed.len() > 48 || trimmed.starts_with('-') {
        return Err(EngineError::InvalidOrUnsupportedUrl {
            message: "Kode bahasa subtitle tidak valid.".to_string(),
        });
    }

    let valid = trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b','));
    if !valid {
        return Err(EngineError::InvalidOrUnsupportedUrl {
            message: "Kode bahasa subtitle mengandung karakter yang tidak diizinkan.".to_string(),
        });
    }

    Ok(trimmed)
}

/// Memvalidasi spesifikasi `--playlist-items` `yt-dlp` (mis. `"1"`, `"1,3"`, `"2-4"`, `"1,3-5"`).
/// Hanya mengizinkan indeks 1-based positif, koma, dan rentang `start-end` (`start <= end`)
/// untuk mencegah flag injection seperti `--exec=...`.
pub fn validate_playlist_items(spec: &str) -> Result<&str, EngineError> {
    let trimmed = spec.trim();
    if trimmed.is_empty() || trimmed.len() > 64 || trimmed.starts_with('-') {
        return Err(EngineError::InvalidOrUnsupportedUrl {
            message: "Spesifikasi pilihan item carousel/playlist tidak valid.".to_string(),
        });
    }

    if !trimmed
        .bytes()
        .all(|b| b.is_ascii_digit() || matches!(b, b',' | b'-'))
    {
        return Err(EngineError::InvalidOrUnsupportedUrl {
            message: "Spesifikasi pilihan item hanya boleh berisi angka, koma, dan tanda hubung."
                .to_string(),
        });
    }

    for part in trimmed.split(',') {
        if part.is_empty() {
            return Err(EngineError::InvalidOrUnsupportedUrl {
                message: "Spesifikasi pilihan item mengandung pemisah koma kosong.".to_string(),
            });
        }

        if let Some((start_str, end_str)) = part.split_once('-') {
            if start_str.is_empty() || end_str.is_empty() || end_str.contains('-') {
                return Err(EngineError::InvalidOrUnsupportedUrl {
                    message: "Rentang item carousel/playlist tidak valid.".to_string(),
                });
            }
            let start =
                start_str
                    .parse::<u32>()
                    .map_err(|_| EngineError::InvalidOrUnsupportedUrl {
                        message: "Nomor awal rentang item tidak valid.".to_string(),
                    })?;
            let end = end_str
                .parse::<u32>()
                .map_err(|_| EngineError::InvalidOrUnsupportedUrl {
                    message: "Nomor akhir rentang item tidak valid.".to_string(),
                })?;
            if start == 0 || end < start {
                return Err(EngineError::InvalidOrUnsupportedUrl {
                    message:
                        "Rentang item harus dimulai minimal dari 1 dengan batas akhir >= awal."
                            .to_string(),
                });
            }
        } else {
            let index = part
                .parse::<u32>()
                .map_err(|_| EngineError::InvalidOrUnsupportedUrl {
                    message: "Nomor item carousel/playlist tidak valid.".to_string(),
                })?;
            if index == 0 {
                return Err(EngineError::InvalidOrUnsupportedUrl {
                    message: "Nomor item carousel/playlist harus >= 1.".to_string(),
                });
            }
        }
    }

    Ok(trimmed)
}

/// Merakit argumen CLI `yt-dlp` yang aman untuk mengunduh konten publik & muxing via FFmpeg.
pub fn build_download_args(options: &DownloadCommandOptions) -> Result<Vec<String>, EngineError> {
    let parsed_url =
        detect_platform_url(&options.url).map_err(|err| EngineError::InvalidOrUnsupportedUrl {
            message: err.message(),
        })?;

    let output_dir = options.output_dir.trim();
    if output_dir.is_empty() {
        return Err(EngineError::ProcessFailed {
            stderr: "Folder tujuan unduhan belum ditentukan.".to_string(),
        });
    }

    let is_tiktok = parsed_url.platform == Platform::TikTok;
    let is_audio = is_audio_preset(&options.preset);
    let validated_playlist_items = match options
        .playlist_items
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(spec) => Some(validate_playlist_items(spec)?.to_string()),
        None => None,
    };
    let is_multi_item_selection = validated_playlist_items
        .as_deref()
        .map(|spec| spec.contains(',') || spec.contains('-'))
        .unwrap_or(false);

    let output_template = match options.custom_filename_stem.as_deref() {
        Some(stem) if !stem.trim().is_empty() => {
            let effective_stem = if is_tiktok {
                let handle = extract_tiktok_handle(&parsed_url.normalized_url);
                build_tiktok_filename_stem(
                    Some(stem),
                    handle.as_deref(),
                    parsed_url.content_id.as_deref(),
                    is_audio,
                )
            } else {
                stem.to_string()
            };
            let sanitized = sanitize_filename_stem(&effective_stem);
            if is_multi_item_selection {
                format!("{sanitized} - %(playlist_index)s.%(ext)s")
            } else {
                format!("{sanitized}.%(ext)s")
            }
        }
        _ if is_tiktok && is_audio => TIKTOK_SOUND_OUTPUT_TEMPLATE.to_string(),
        _ if is_tiktok => TIKTOK_VIDEO_OUTPUT_TEMPLATE.to_string(),
        _ => DEFAULT_OUTPUT_TEMPLATE.to_string(),
    };

    let is_subtitle_only = options.preset == DownloadQualityPreset::SubtitleOnly;
    let subtitle_only_lang = if is_subtitle_only {
        let lang = options
            .subtitle_lang
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("id");
        Some(validate_subtitle_lang(lang)?.to_string())
    } else {
        None
    };

    let print_filepath_spec = if let Some(ref lang) = subtitle_only_lang {
        let primary = lang.split(',').next().unwrap_or("id").trim();
        format!("after_video:{FINAL_FILEPATH_PREFIX}%(requested_subtitles.{primary}.filepath)s")
    } else {
        format!("after_move:{FINAL_FILEPATH_PREFIX}%(filepath)s")
    };

    let mut args = vec![
        "--newline".to_string(),
        "--no-color".to_string(),
        "--progress".to_string(),
        "--windows-filenames".to_string(),
        "--progress-template".to_string(),
        YTDLP_PROGRESS_TEMPLATE.to_string(),
        "--progress-template".to_string(),
        YTDLP_POSTPROCESS_TEMPLATE.to_string(),
        "--print".to_string(),
        print_filepath_spec,
        "--paths".to_string(),
        output_dir.to_string(),
        "-o".to_string(),
        output_template,
    ];

    // Akselerasi paralel & ukuran chunk optimal saat fallback memakai `yt-dlp`
    if !is_subtitle_only {
        args.extend([
            "--concurrent-fragments".to_string(),
            "8".to_string(),
            "--http-chunk-size".to_string(),
            "10M".to_string(),
            "--buffer-size".to_string(),
            "16K".to_string(),
        ]);
    }

    if let Some(items_spec) = validated_playlist_items {
        args.push("--playlist-items".to_string());
        args.push(items_spec);
    } else if !options.allow_playlist {
        args.push("--no-playlist".to_string());
    }

    if let Some(ffmpeg_loc) = &options.ffmpeg_location {
        let loc_str = ffmpeg_loc.to_string_lossy().trim().to_string();
        if !loc_str.is_empty() {
            args.push("--ffmpeg-location".to_string());
            args.push(loc_str);
        }
    }

    if let Some(raw_rate) = options
        .rate_limit
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let valid_rate = validate_rate_limit(raw_rate)
            .map_err(|message| EngineError::InvalidOrUnsupportedUrl { message })?;
        args.push("--limit-rate".to_string());
        args.push(valid_rate);
    }

    if let Some(raw_proxy) = options
        .proxy_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let valid_proxy = validate_proxy_url(raw_proxy)
            .map_err(|message| EngineError::InvalidOrUnsupportedUrl { message })?;
        args.push("--proxy".to_string());
        args.push(valid_proxy);
    }

    append_optional_cookie_args(
        &mut args,
        options.cookies_from_browser.as_deref(),
        options.cookies_file.as_deref(),
    )?;

    let audio_mode = audio_options_for_preset(
        &options.preset,
        options.audio_quality,
        options.embed_metadata,
        options.embed_thumbnail,
    );

    if let Some(valid_lang) = subtitle_only_lang {
        args.push("--skip-download".to_string());
        args.push("--write-subs".to_string());
        if options.include_auto_subtitles {
            args.push("--write-auto-subs".to_string());
        }
        args.push("--sub-format".to_string());
        args.push("srt/best".to_string());
        args.push("--convert-subs".to_string());
        args.push("srt".to_string());
        args.push("--sub-langs".to_string());
        args.push(valid_lang);
    } else if let Some(audio_opts) = audio_mode {
        args.extend(build_audio_extraction_args(&audio_opts));
    } else {
        append_video_format_args(&mut args, &options.preset, parsed_url.platform)?;

        let effective_sub_mode = options.effective_subtitle_mode();
        if effective_sub_mode != SubtitleDownloadMode::None {
            let lang = options
                .subtitle_lang
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("id,en");
            let valid_lang = validate_subtitle_lang(lang)?;
            args.push("--write-subs".to_string());
            if options.include_auto_subtitles {
                args.push("--write-auto-subs".to_string());
            }

            match effective_sub_mode {
                SubtitleDownloadMode::SrtFile => {
                    args.push("--sub-format".to_string());
                    args.push("srt/best".to_string());
                    args.push("--convert-subs".to_string());
                    args.push("srt".to_string());
                }
                SubtitleDownloadMode::Embed => {
                    args.push("--embed-subs".to_string());
                }
                SubtitleDownloadMode::None => {}
            }

            args.push("--sub-langs".to_string());
            args.push(valid_lang.to_string());
        }

        if options.embed_metadata {
            args.push("--embed-metadata".to_string());
        }

        if options.embed_thumbnail {
            args.push("--embed-thumbnail".to_string());
        }
    }

    // Separator `--` memastikan URL tidak pernah dapat ditafsirkan sebagai flag CLI.
    args.push("--".to_string());
    args.push(parsed_url.normalized_url);

    Ok(args)
}

/// Mengganti target URL pada argumen `build_download_args` dengan URL stream CDN Meta yang
/// telah tervalidasi (khusus fallback publik Threads saat `yt-dlp` belum mendukung domain Threads).
pub fn build_download_args_for_direct_stream(
    options: &DownloadCommandOptions,
    direct_stream_url: &str,
) -> Result<Vec<String>, EngineError> {
    if !is_allowed_meta_cdn_video_url(direct_stream_url) {
        return Err(EngineError::InvalidOrUnsupportedUrl {
            message: "URL stream langsung tidak berasal dari domain CDN media yang valid."
                .to_string(),
        });
    }
    let mut args = build_download_args(options)?;
    if let Some(last) = args.last_mut() {
        *last = direct_stream_url.trim().to_string();
    }
    Ok(args)
}

fn append_video_format_args(
    args: &mut Vec<String>,
    preset: &DownloadQualityPreset,
    platform: Platform,
) -> Result<(), EngineError> {
    if platform == Platform::TikTok {
        if let Some(tiktok_selector) = build_tiktok_video_format_selector(preset) {
            args.extend([
                "-f".to_string(),
                tiktok_selector,
                "-S".to_string(),
                TIKTOK_VIDEO_SORT_SPEC.to_string(),
                "--merge-output-format".to_string(),
                "mp4".to_string(),
            ]);
            return Ok(());
        }
    }

    // Facebook, X (Twitter), dan Pinterest sering menyediakan GIF animasi / klip pendek
    // tanpa trek audio (`acodec=none`). Tambahkan fallback `/bv*` agar `yt-dlp` tetap
    // berhasil mengunduh video-only/GIF tanpa error format tidak tersedia.
    if matches!(
        platform,
        Platform::Facebook | Platform::X | Platform::Pinterest
    ) {
        if let Some(short_selector) = build_short_clip_or_gif_format_selector(preset) {
            args.extend([
                "-f".to_string(),
                short_selector,
                "--merge-output-format".to_string(),
                "mp4".to_string(),
            ]);
            return Ok(());
        }
    }

    match preset {
        DownloadQualityPreset::Best => {
            args.extend([
                "-f".to_string(),
                "bv*+ba/b".to_string(),
                "--merge-output-format".to_string(),
                "mp4".to_string(),
            ]);
        }
        DownloadQualityPreset::P1080 => {
            args.extend([
                "-f".to_string(),
                "bv*[height<=1080]+ba/b[height<=1080]/b".to_string(),
                "--merge-output-format".to_string(),
                "mp4".to_string(),
            ]);
        }
        DownloadQualityPreset::P720 => {
            args.extend([
                "-f".to_string(),
                "bv*[height<=720]+ba/b[height<=720]/b".to_string(),
                "--merge-output-format".to_string(),
                "mp4".to_string(),
            ]);
        }
        DownloadQualityPreset::P480 => {
            args.extend([
                "-f".to_string(),
                "bv*[height<=480]+ba/b[height<=480]/b".to_string(),
                "--merge-output-format".to_string(),
                "mp4".to_string(),
            ]);
        }
        DownloadQualityPreset::Custom(format_id) => {
            let valid_id = validate_custom_format_id(format_id)?;
            args.extend([
                "-f".to_string(),
                valid_id.to_string(),
                "--merge-output-format".to_string(),
                "mp4".to_string(),
            ]);
        }
        DownloadQualityPreset::AudioMp3
        | DownloadQualityPreset::AudioM4a
        | DownloadQualityPreset::SubtitleOnly => {}
    }

    Ok(())
}

/// Merakit selector format `yt-dlp` yang aman untuk video pendek & GIF tanpa audio
/// di Facebook, X (Twitter), dan Pinterest (termasuk fallback `/bv*` ketika tidak ada trek audio).
pub fn build_short_clip_or_gif_format_selector(preset: &DownloadQualityPreset) -> Option<String> {
    match preset {
        DownloadQualityPreset::Best => Some("bv*+ba/b/bv*".to_string()),
        DownloadQualityPreset::P1080 => {
            Some("bv*[height<=1080]+ba/b[height<=1080]/bv*[height<=1080]/b/bv*".to_string())
        }
        DownloadQualityPreset::P720 => {
            Some("bv*[height<=720]+ba/b[height<=720]/bv*[height<=720]/b/bv*".to_string())
        }
        DownloadQualityPreset::P480 => {
            Some("bv*[height<=480]+ba/b[height<=480]/bv*[height<=480]/b/bv*".to_string())
        }
        DownloadQualityPreset::AudioMp3
        | DownloadQualityPreset::AudioM4a
        | DownloadQualityPreset::SubtitleOnly
        | DownloadQualityPreset::Custom(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::models::Platform;

    fn base_options(preset: DownloadQualityPreset) -> DownloadCommandOptions {
        DownloadCommandOptions {
            url: "https://youtu.be/dQw4w9WgXcQ?si=tracking123".to_string(),
            output_dir: "C:/Users/demo/Downloads".to_string(),
            preset,
            audio_quality: None,
            custom_filename_stem: None,
            ffmpeg_location: None,
            embed_subtitles: false,
            subtitle_mode: SubtitleDownloadMode::None,
            subtitle_lang: None,
            include_auto_subtitles: false,
            embed_metadata: false,
            embed_thumbnail: false,
            allow_playlist: false,
            playlist_items: None,
            rate_limit: None,
            proxy_url: None,
            cookies_from_browser: None,
            cookies_file: None,
            direct_plan: None,
            pending_hydration: None,
        }
    }

    #[test]
    fn sanitize_filename_stem_strips_illegal_chars_traversal_and_reserved_names() {
        assert_eq!(
            sanitize_filename_stem("  Video: <Test> / Demo? *2026*...  "),
            "Video Test Demo 2026"
        );
        assert_eq!(sanitize_filename_stem("../../etc/passwd"), "etc passwd");
        assert_eq!(sanitize_filename_stem("CON"), "_CON");
        assert_eq!(sanitize_filename_stem("nul.txt"), "_nul.txt");
        assert_eq!(sanitize_filename_stem("   ...  ???  "), "simpan-media");

        let long_name = "a".repeat(220);
        assert_eq!(
            sanitize_filename_stem(&long_name).chars().count(),
            MAX_SANITIZED_STEM_CHARS
        );
    }

    #[test]
    fn build_download_args_constructs_video_muxing_and_progress_templates() {
        let mut opts = base_options(DownloadQualityPreset::P1080);
        opts.ffmpeg_location = Some(PathBuf::from("C:/ffmpeg/bin"));
        opts.custom_filename_stem = Some("Tutorial: Rust/Tauri?".to_string());

        let args = build_download_args(&opts).expect("build video download args");

        assert!(args.contains(&"--newline".to_string()));
        assert!(args.contains(&"--no-playlist".to_string()));
        assert!(args.contains(&YTDLP_PROGRESS_TEMPLATE.to_string()));
        assert!(args.contains(&YTDLP_POSTPROCESS_TEMPLATE.to_string()));
        assert!(args.contains(&"bv*[height<=1080]+ba/b[height<=1080]/b".to_string()));
        assert!(args.contains(&"--merge-output-format".to_string()));
        assert!(args.contains(&"mp4".to_string()));
        assert!(args.contains(&"--ffmpeg-location".to_string()));
        assert!(args.contains(&"C:/ffmpeg/bin".to_string()));
        assert!(args.contains(&"Tutorial Rust Tauri.%(ext)s".to_string()));

        // Pastikan `--` berada tepat sebelum URL ternormalisasi di akhir
        let len = args.len();
        assert_eq!(args[len - 2], "--");
        assert_eq!(args[len - 1], "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
    }

    #[test]
    fn build_download_args_constructs_audio_extraction_flags() {
        let mp3_args = build_download_args(&base_options(DownloadQualityPreset::AudioMp3)).unwrap();
        assert!(mp3_args.contains(&"-x".to_string()));
        assert!(mp3_args.contains(&"--audio-format".to_string()));
        assert!(mp3_args.contains(&"mp3".to_string()));
        assert!(!mp3_args.contains(&"--merge-output-format".to_string()));

        let m4a_args = build_download_args(&base_options(DownloadQualityPreset::AudioM4a)).unwrap();
        assert!(m4a_args.contains(&"ba[ext=m4a]/ba/b".to_string()));
        assert!(m4a_args.contains(&"m4a".to_string()));

        let mut sub_opts = base_options(DownloadQualityPreset::SubtitleOnly);
        sub_opts.subtitle_lang = Some("id".to_string());
        sub_opts.include_auto_subtitles = true;
        let sub_args = build_download_args(&sub_opts).unwrap();
        assert!(sub_args.contains(&"--skip-download".to_string()));
        assert!(sub_args.contains(&"--write-subs".to_string()));
        assert!(sub_args.contains(&"--write-auto-subs".to_string()));
        assert!(sub_args.contains(&"--convert-subs".to_string()));
        assert!(sub_args.contains(&"srt".to_string()));
        assert!(sub_args.contains(&"--sub-langs".to_string()));
        assert!(sub_args.contains(&"id".to_string()));
        assert!(sub_args
            .iter()
            .any(|a| a
                .starts_with("after_video:SIMPAN_FILEPATH|%(requested_subtitles.id.filepath)s")));
        assert!(!sub_args.contains(&"-f".to_string()));
    }

    #[test]
    fn build_download_args_handles_subtitles_and_metadata_options() {
        let mut opts = base_options(DownloadQualityPreset::Best);
        opts.embed_subtitles = true;
        opts.subtitle_lang = Some("id,en".to_string());
        opts.embed_metadata = true;
        opts.embed_thumbnail = true;

        let args = build_download_args(&opts).unwrap();
        assert!(args.contains(&"--write-subs".to_string()));
        assert!(args.contains(&"--embed-subs".to_string()));
        assert!(args.contains(&"id,en".to_string()));
        assert!(args.contains(&"--embed-metadata".to_string()));
        assert!(args.contains(&"--embed-thumbnail".to_string()));
    }

    #[test]
    fn build_download_args_embeds_metadata_and_jpg_thumbnail_for_audio_requests() {
        let req = DownloadRequest {
            url: "https://youtu.be/dQw4w9WgXcQ".to_string(),
            platform: Platform::YouTube,
            output_dir: "/tmp/music".to_string(),
            preset: DownloadQualityPreset::AudioMp3,
            embed_subtitles: true,
            subtitle_lang: Some("id".to_string()),
        };

        let mut opts = DownloadCommandOptions::from(&req);
        opts.audio_quality = Some(AudioQuality::Kbps320);

        let args = build_download_args(&opts).expect("build MP3 download args");
        assert!(args.contains(&"--audio-format".to_string()));
        assert!(args.contains(&"mp3".to_string()));
        assert!(args.contains(&"320K".to_string()));
        assert!(args.contains(&"--embed-metadata".to_string()));
        assert!(args.contains(&"--embed-thumbnail".to_string()));
        assert!(args.contains(&"--convert-thumbnails".to_string()));
        assert!(args.contains(&"jpg".to_string()));
        // Audio-only tidak menambahkan flag subtitle video
        assert!(!args.contains(&"--embed-subs".to_string()));
    }

    #[test]
    fn build_download_args_rejects_invalid_url_empty_dir_and_unsafe_custom_format() {
        let mut bad_url = base_options(DownloadQualityPreset::Best);
        bad_url.url = "https://example.com/unknown".to_string();
        assert!(matches!(
            build_download_args(&bad_url),
            Err(EngineError::InvalidOrUnsupportedUrl { .. })
        ));

        let mut empty_dir = base_options(DownloadQualityPreset::Best);
        empty_dir.output_dir = "   ".to_string();
        assert!(matches!(
            build_download_args(&empty_dir),
            Err(EngineError::ProcessFailed { .. })
        ));

        let bad_custom = base_options(DownloadQualityPreset::Custom("--exec=calc".to_string()));
        assert!(matches!(
            build_download_args(&bad_custom),
            Err(EngineError::InvalidOrUnsupportedUrl { .. })
        ));

        let valid_custom = base_options(DownloadQualityPreset::Custom("137+140".to_string()));
        let custom_args = build_download_args(&valid_custom).unwrap();
        assert!(custom_args.contains(&"137+140".to_string()));
    }

    #[test]
    fn download_command_options_converts_from_download_request() {
        let req = DownloadRequest {
            url: "https://www.tiktok.com/@creator/video/7345678901234567890".to_string(),
            platform: Platform::TikTok,
            output_dir: "/tmp/downloads".to_string(),
            preset: DownloadQualityPreset::P720,
            embed_subtitles: false,
            subtitle_lang: None,
        };

        let opts = DownloadCommandOptions::from(&req);
        let args = build_download_args(&opts).expect("build args from DownloadRequest");
        assert!(args.contains(
            &"bv*[width<=720]+ba/bv*[height<=720]+ba/b[width<=720]/b[height<=720]/b".to_string()
        ));
        assert!(args.contains(&"-S".to_string()));
        assert!(args.contains(&TIKTOK_VIDEO_SORT_SPEC.to_string()));
        assert!(args.contains(&TIKTOK_VIDEO_OUTPUT_TEMPLATE.to_string()));
        assert_eq!(
            args.last().map(String::as_str),
            Some("https://www.tiktok.com/@creator/video/7345678901234567890")
        );
    }

    #[test]
    fn build_download_args_refines_tiktok_vertical_video_and_sound_naming() {
        let mut video_opts = base_options(DownloadQualityPreset::P1080);
        video_opts.url = "https://www.tiktok.com/@kreator.id/video/7345678901234567890".to_string();
        video_opts.custom_filename_stem = Some("Vibe Senja Bandung #fyp #viral".to_string());

        let video_args =
            build_download_args(&video_opts).expect("build TikTok vertical video args");
        assert!(video_args.contains(
            &"bv*[width<=1080]+ba/bv*[height<=1080]+ba/b[width<=1080]/b[height<=1080]/b"
                .to_string()
        ));
        assert!(video_args.contains(&TIKTOK_VIDEO_SORT_SPEC.to_string()));
        assert!(video_args.contains(&"@kreator.id - Vibe Senja Bandung.%(ext)s".to_string()));

        // Ekstraksi sound publik TikTok dengan custom stem mendapat penamaan rapi `(Sound TikTok)`
        let mut sound_opts = base_options(DownloadQualityPreset::AudioMp3);
        sound_opts.url = "https://www.tiktok.com/@kreator.id/video/7345678901234567890".to_string();
        sound_opts.custom_filename_stem = Some("Gitar Akustik Pagi #fyp".to_string());
        sound_opts.embed_metadata = true;
        sound_opts.embed_thumbnail = true;

        let sound_args = build_download_args(&sound_opts).expect("build TikTok sound args");
        assert!(sound_args.contains(&"--audio-format".to_string()));
        assert!(sound_args.contains(&"mp3".to_string()));
        assert!(sound_args
            .contains(&"@kreator.id - Gitar Akustik Pagi (Sound TikTok).%(ext)s".to_string()));
        assert!(!sound_args.contains(&TIKTOK_VIDEO_SORT_SPEC.to_string()));

        // Ekstraksi sound TikTok tanpa custom stem memakai template TIKTOK_SOUND_OUTPUT_TEMPLATE
        let mut default_sound_opts = base_options(DownloadQualityPreset::AudioM4a);
        default_sound_opts.url = "https://vm.tiktok.com/ZM8abc123/".to_string();
        let default_sound_args =
            build_download_args(&default_sound_opts).expect("build default TikTok sound args");
        assert!(default_sound_args.contains(&TIKTOK_SOUND_OUTPUT_TEMPLATE.to_string()));
    }

    #[test]
    fn validate_subtitle_lang_rejects_unsafe_inputs_and_accepts_valid_codes() {
        assert_eq!(validate_subtitle_lang("id").unwrap(), "id");
        assert_eq!(
            validate_subtitle_lang("zh-Hans,en_US").unwrap(),
            "zh-Hans,en_US"
        );

        for unsafe_lang in ["", "   ", "--exec=calc", "-id", "id en", "id;whoami"] {
            assert!(
                validate_subtitle_lang(unsafe_lang).is_err(),
                "expected '{unsafe_lang}' to be rejected"
            );
        }

        let mut opts = base_options(DownloadQualityPreset::Best);
        opts.embed_subtitles = true;
        opts.subtitle_lang = Some("--exec=calc".to_string());
        assert!(matches!(
            build_download_args(&opts),
            Err(EngineError::InvalidOrUnsupportedUrl { .. })
        ));
    }

    #[test]
    fn build_download_args_supports_p480_preset_and_allow_playlist() {
        let mut opts = base_options(DownloadQualityPreset::P480);
        opts.allow_playlist = true;

        let args = build_download_args(&opts).expect("build P480 playlist args");
        assert!(args.contains(&"bv*[height<=480]+ba/b[height<=480]/b".to_string()));
        assert!(args.contains(&"--merge-output-format".to_string()));
        assert!(args.contains(&"mp4".to_string()));
        assert!(!args.contains(&"--no-playlist".to_string()));
    }

    #[test]
    fn build_download_args_supports_srt_file_and_auto_subtitles_for_youtube() {
        let mut srt_opts = base_options(DownloadQualityPreset::P1080);
        srt_opts.subtitle_mode = SubtitleDownloadMode::SrtFile;
        srt_opts.subtitle_lang = Some("id,en".to_string());
        srt_opts.include_auto_subtitles = true;

        let srt_args = build_download_args(&srt_opts).expect("build SRT subtitle args");
        assert!(srt_args.contains(&"--write-subs".to_string()));
        assert!(srt_args.contains(&"--write-auto-subs".to_string()));
        assert!(srt_args.contains(&"--sub-format".to_string()));
        assert!(srt_args.contains(&"srt/best".to_string()));
        assert!(srt_args.contains(&"--convert-subs".to_string()));
        assert!(srt_args.contains(&"srt".to_string()));
        assert!(srt_args.contains(&"--sub-langs".to_string()));
        assert!(srt_args.contains(&"id,en".to_string()));
        assert!(!srt_args.contains(&"--embed-subs".to_string()));

        let mut embed_opts = base_options(DownloadQualityPreset::Best);
        embed_opts.subtitle_mode = SubtitleDownloadMode::Embed;
        embed_opts.subtitle_lang = Some("id".to_string());
        embed_opts.include_auto_subtitles = true;

        let embed_args = build_download_args(&embed_opts).expect("build embed subtitle args");
        assert!(embed_args.contains(&"--write-subs".to_string()));
        assert!(embed_args.contains(&"--write-auto-subs".to_string()));
        assert!(embed_args.contains(&"--embed-subs".to_string()));
        assert!(!embed_args.contains(&"--convert-subs".to_string()));

        // Mode audio-only harus mengabaikan opsi subtitle.
        let mut audio_opts = base_options(DownloadQualityPreset::AudioMp3);
        audio_opts.subtitle_mode = SubtitleDownloadMode::SrtFile;
        audio_opts.subtitle_lang = Some("id".to_string());
        let audio_args = build_download_args(&audio_opts).expect("build audio args");
        assert!(!audio_args.contains(&"--write-subs".to_string()));
        assert!(!audio_args.contains(&"--convert-subs".to_string()));
    }

    #[test]
    fn build_download_args_omits_auto_subs_for_manual_srt_and_defaults_blank_lang() {
        let mut opts = base_options(DownloadQualityPreset::P720);
        opts.subtitle_mode = SubtitleDownloadMode::SrtFile;
        opts.include_auto_subtitles = false;
        opts.subtitle_lang = Some("   ".to_string());

        let args = build_download_args(&opts).expect("build manual SRT args");
        assert!(args.contains(&"--write-subs".to_string()));
        assert!(args.contains(&"--sub-format".to_string()));
        assert!(args.contains(&"srt/best".to_string()));
        assert!(args.contains(&"--convert-subs".to_string()));
        assert!(args.contains(&"srt".to_string()));
        assert!(args.contains(&"--sub-langs".to_string()));
        assert!(args.contains(&"id,en".to_string()));
        assert!(!args.contains(&"--write-auto-subs".to_string()));
        assert!(!args.contains(&"--embed-subs".to_string()));
    }

    #[test]
    fn build_download_args_preserves_custom_format_id_for_tiktok() {
        let mut opts = base_options(DownloadQualityPreset::Custom("137".to_string()));
        opts.url = "https://www.tiktok.com/@kreator.id/video/7345678901234567890".to_string();

        let args = build_download_args(&opts).expect("build custom format TikTok args");
        assert!(args.contains(&"-f".to_string()));
        assert!(args.contains(&"137".to_string()));
        assert!(args.contains(&"--merge-output-format".to_string()));
        assert!(args.contains(&"mp4".to_string()));
        assert!(!args.contains(&TIKTOK_VIDEO_SORT_SPEC.to_string()));
    }

    #[test]
    fn validate_playlist_items_accepts_valid_specs_and_rejects_unsafe_inputs() {
        for valid in ["1", " 2 ", "1,3", "1-3", "1,3-5,8"] {
            assert!(
                validate_playlist_items(valid).is_ok(),
                "expected '{valid}' to be valid"
            );
        }

        for invalid in [
            "",
            "   ",
            "0",
            "1,0",
            "3-1",
            "-1",
            "1-",
            "1--2",
            "1,",
            ",2",
            "--exec=calc",
            "1;whoami",
            "1 2",
        ] {
            assert!(
                validate_playlist_items(invalid).is_err(),
                "expected '{invalid}' to be rejected"
            );
        }
    }

    #[test]
    fn build_download_args_includes_playlist_items_and_omits_no_playlist_for_carousel() {
        let mut opts = base_options(DownloadQualityPreset::P1080);
        opts.url = "https://www.instagram.com/p/Cx9AbC12345/".to_string();
        opts.custom_filename_stem = Some("Carousel Liburan".to_string());
        opts.playlist_items = Some("1,3".to_string());

        let args = build_download_args(&opts).expect("build carousel multi-item args");
        assert!(args.contains(&"--playlist-items".to_string()));
        assert!(args.contains(&"1,3".to_string()));
        assert!(!args.contains(&"--no-playlist".to_string()));
        assert!(args.contains(&"Carousel Liburan - %(playlist_index)s.%(ext)s".to_string()));

        // Single-item selection menjaga nama file tunggal yang rapi.
        let mut single_item = base_options(DownloadQualityPreset::Best);
        single_item.url = "https://www.threads.com/@simpan/post/CuX_uyAB012".to_string();
        single_item.custom_filename_stem = Some("Threads Klip #2".to_string());
        single_item.playlist_items = Some("2".to_string());

        let single_args =
            build_download_args(&single_item).expect("build single-item threads args");
        assert!(single_args.contains(&"--playlist-items".to_string()));
        assert!(single_args.contains(&"2".to_string()));
        assert!(!single_args.contains(&"--no-playlist".to_string()));
        assert!(single_args.contains(&"Threads Klip #2.%(ext)s".to_string()));

        // Input playlist_items berbahaya harus ditolak.
        let mut unsafe_opts = base_options(DownloadQualityPreset::Best);
        unsafe_opts.playlist_items = Some("--exec=calc".to_string());
        assert!(matches!(
            build_download_args(&unsafe_opts),
            Err(EngineError::InvalidOrUnsupportedUrl { .. })
        ));
    }

    #[test]
    fn build_download_args_uses_silent_gif_safe_fallback_for_fb_x_and_pinterest() {
        let mut x_opts = base_options(DownloadQualityPreset::Best);
        x_opts.url = "https://x.com/rustlang/status/1890123456789012345".to_string();
        let x_args = build_download_args(&x_opts).expect("build X GIF/video args");
        assert!(x_args.contains(&"bv*+ba/b/bv*".to_string()));

        let mut pin_opts = base_options(DownloadQualityPreset::P720);
        pin_opts.url = "https://www.pinterest.com/pin/1234567890123456/".to_string();
        let pin_args = build_download_args(&pin_opts).expect("build Pinterest 720p args");
        assert!(pin_args
            .contains(&"bv*[height<=720]+ba/b[height<=720]/bv*[height<=720]/b/bv*".to_string()));

        let mut fb_opts = base_options(DownloadQualityPreset::P1080);
        fb_opts.url = "https://www.facebook.com/reel/987654321098765".to_string();
        let fb_args = build_download_args(&fb_opts).expect("build Facebook reel args");
        assert!(fb_args
            .contains(&"bv*[height<=1080]+ba/b[height<=1080]/bv*[height<=1080]/b/bv*".to_string()));

        assert!(
            build_short_clip_or_gif_format_selector(&DownloadQualityPreset::AudioMp3).is_none()
        );
        assert!(
            build_short_clip_or_gif_format_selector(&DownloadQualityPreset::Custom(
                "http-720".to_string()
            ))
            .is_none()
        );
    }

    #[test]
    fn build_short_clip_or_gif_format_selector_covers_p480_and_audio_m4a() {
        assert_eq!(
            build_short_clip_or_gif_format_selector(&DownloadQualityPreset::P480).as_deref(),
            Some("bv*[height<=480]+ba/b[height<=480]/bv*[height<=480]/b/bv*")
        );
        assert!(
            build_short_clip_or_gif_format_selector(&DownloadQualityPreset::AudioM4a).is_none()
        );

        let mut x_480_opts = base_options(DownloadQualityPreset::P480);
        x_480_opts.url = "https://x.com/rustlang/status/1890123456789012345".to_string();
        let x_480_args = build_download_args(&x_480_opts).expect("build X 480p args");
        assert!(x_480_args
            .contains(&"bv*[height<=480]+ba/b[height<=480]/bv*[height<=480]/b/bv*".to_string()));

        let mut fb_m4a_opts = base_options(DownloadQualityPreset::AudioM4a);
        fb_m4a_opts.url = "https://www.facebook.com/reel/987654321098765".to_string();
        let fb_m4a_args = build_download_args(&fb_m4a_opts).expect("build Facebook M4A args");
        assert!(fb_m4a_args.contains(&"-x".to_string()));
        assert!(fb_m4a_args.contains(&"--audio-format".to_string()));
        assert!(fb_m4a_args.contains(&"m4a".to_string()));
        assert!(!fb_m4a_args.contains(&"bv*+ba/b/bv*".to_string()));
    }

    #[test]
    fn build_download_args_includes_validated_limit_rate_and_proxy_and_rejects_unsafe_values() {
        let mut opts = base_options(DownloadQualityPreset::P1080);
        opts.rate_limit = Some("2.5m".to_string());
        opts.proxy_url = Some("socks5://127.0.0.1:1080".to_string());

        let args = build_download_args(&opts).expect("build args with rate limit and proxy");
        let rate_pos = args
            .iter()
            .position(|a| a == "--limit-rate")
            .expect("--limit-rate flag");
        assert_eq!(args.get(rate_pos + 1).map(String::as_str), Some("2.5M"));

        let proxy_pos = args
            .iter()
            .position(|a| a == "--proxy")
            .expect("--proxy flag");
        assert_eq!(
            args.get(proxy_pos + 1).map(String::as_str),
            Some("socks5://127.0.0.1:1080")
        );

        let sep_pos = args.iter().position(|a| a == "--").expect("-- separator");
        assert!(rate_pos < sep_pos);
        assert!(proxy_pos < sep_pos);

        // Input flag injection atau skema proxy ilegal harus ditolak
        let mut bad_rate = base_options(DownloadQualityPreset::Best);
        bad_rate.rate_limit = Some("--exec=calc".to_string());
        assert!(matches!(
            build_download_args(&bad_rate),
            Err(EngineError::InvalidOrUnsupportedUrl { .. })
        ));

        let mut bad_proxy = base_options(DownloadQualityPreset::Best);
        bad_proxy.proxy_url = Some("file:///etc/passwd".to_string());
        assert!(matches!(
            build_download_args(&bad_proxy),
            Err(EngineError::InvalidOrUnsupportedUrl { .. })
        ));
    }
}
