use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use simpan::core::engine::audio::AudioQuality;
use simpan::core::engine::download::{
    build_download_args, sanitize_filename_stem, DownloadCommandOptions,
};
use simpan::core::engine::formats::{
    build_quality_presets_for_platform, is_silent_short_video_or_gif, normalize_media_info,
};
use simpan::core::engine::metadata::{RawYtDlpFormat, RawYtDlpMetadata};
use simpan::core::engine::progress::{parse_engine_output_line, ParsedEngineLine};
use simpan::core::filesystem::{
    resolve_existing_file_path, resolve_reveal_target, resolve_unique_filename_stem,
    resolve_unique_path, RevealTarget,
};
use simpan::core::models::{DownloadQualityPreset, DownloadStatus, Platform, SubtitleDownloadMode};
use simpan::core::platform::detect_platform_url;

static FS_TEST_SEQ: AtomicU64 = AtomicU64::new(1);

struct TempDirGuard {
    dir: PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let id = FS_TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = env::temp_dir().join(format!(
            "simpan_int_fs_{prefix}_{}_{}",
            std::process::id(),
            id
        ));
        fs::create_dir_all(&dir).expect("create temp test dir");
        Self { dir }
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn base_options(url: &str) -> DownloadCommandOptions {
    DownloadCommandOptions {
        url: url.to_string(),
        output_dir: "C:/Downloads/Simpan".to_string(),
        preset: DownloadQualityPreset::P1080,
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
fn sanitize_filename_stem_handles_unicode_traversal_control_chars_and_all_windows_reserved_names() {
    // Karakter ilegal & kontrol dibersihkan tanpa memutus UTF-8 multibyte (emoji/CJK/aksen)
    let raw_unicode = "  Video: \"Belajar Rust 🦀\" <Part 1/2> \x00\x07 | 日本語? *  ";
    let sanitized = sanitize_filename_stem(raw_unicode);
    assert_eq!(sanitized, "Video Belajar Rust 🦀 Part 1 2 日本語");

    // Path traversal diruntuhkan aman
    assert_eq!(sanitize_filename_stem("../../../etc/passwd"), "etc passwd");
    assert_eq!(sanitize_filename_stem("....   ...."), "simpan-media");
    assert_eq!(sanitize_filename_stem("<>:\"/\\|?*"), "simpan-media");
    assert_eq!(sanitize_filename_stem(""), "simpan-media");

    // Pemotongan panjang menjaga batas karakter UTF-8 aman (<= 140 char)
    let long_emoji = "🎬".repeat(200);
    let truncated = sanitize_filename_stem(&long_emoji);
    assert_eq!(truncated.chars().count(), 140);

    // Seluruh nama perangkat tercadang Windows (termasuk variasi huruf kecil & bertitik)
    for reserved in [
        "CON", "prn", "Aux", "nul", "COM1", "com9", "LPT1", "lpt9", "con.txt", "NUL.mp4",
    ] {
        let safe = sanitize_filename_stem(reserved);
        assert!(
            safe.starts_with('_'),
            "expected Windows reserved name '{reserved}' to be prefixed, got '{safe}'"
        );
    }
}

#[test]
fn filesystem_collision_resolution_and_reveal_target_handle_existing_and_missing_paths() {
    let guard = TempDirGuard::new("collisions");

    // Siapkan 3 file yang bertabrakan -> stem unik berikutnya harus "Klip Uji (3)"
    fs::write(guard.dir.join("Klip Uji.mp4"), b"0").expect("write base file");
    fs::write(guard.dir.join("Klip Uji (1).mp4"), b"1").expect("write (1)");
    fs::write(guard.dir.join("Klip Uji (2).mp4"), b"2").expect("write (2)");

    let stem = resolve_unique_filename_stem(&guard.dir, "Klip: Uji?", "mp4");
    assert_eq!(stem, "Klip Uji (3)");

    let full_path = resolve_unique_path(&guard.dir, "Klip: Uji?", ".MP4");
    assert_eq!(full_path, guard.dir.join("Klip Uji (3).mp4"));

    // File eksisting -> resolve_existing_file_path & RevealTarget::File
    let existing = guard.dir.join("Klip Uji.mp4");
    assert_eq!(
        resolve_existing_file_path(&existing.to_string_lossy()).expect("existing file"),
        existing
    );
    assert_eq!(
        resolve_reveal_target(Some(&existing.to_string_lossy()), None).expect("reveal file"),
        RevealTarget::File(existing)
    );

    // File hilang tetapi folder induknya masih ada -> fallback RevealTarget::Directory(parent)
    let missing_file = guard.dir.join("sudah-dipindah.mp4");
    assert!(resolve_existing_file_path(&missing_file.to_string_lossy()).is_err());
    assert_eq!(
        resolve_reveal_target(Some(&missing_file.to_string_lossy()), None).expect("parent dir"),
        RevealTarget::Directory(guard.dir.clone())
    );

    // Output path tidak ada di disk sama sekali -> fallback ke fallback_dir yang valid
    assert_eq!(
        resolve_reveal_target(
            Some("/definitely/missing/dir/video.mp4"),
            Some(&guard.dir.to_string_lossy()),
        )
        .expect("fallback dir"),
        RevealTarget::Directory(guard.dir.clone())
    );
}

#[test]
fn download_args_block_flag_injection_and_position_all_flags_before_separator() {
    // 1. Flag injection pada URL, custom format, subtitle_lang, playlist_items, rate_limit, dan proxy
    let mut bad_url = base_options("--exec=whoami");
    assert!(build_download_args(&bad_url).is_err());

    bad_url = base_options("https://www.youtube.com/watch?v=dQw4w9WgXcQ");
    bad_url.preset = DownloadQualityPreset::Custom("--exec=calc".to_string());
    assert!(build_download_args(&bad_url).is_err());

    let mut bad_sub = base_options("https://www.youtube.com/watch?v=dQw4w9WgXcQ");
    bad_sub.subtitle_mode = SubtitleDownloadMode::SrtFile;
    bad_sub.subtitle_lang = Some("--postprocessor-args=bad".to_string());
    assert!(build_download_args(&bad_sub).is_err());

    let mut bad_items = base_options("https://www.instagram.com/p/Cx9AbC12345/");
    bad_items.playlist_items = Some("1;--exec=calc".to_string());
    assert!(build_download_args(&bad_items).is_err());

    let mut bad_rate = base_options("https://www.youtube.com/watch?v=dQw4w9WgXcQ");
    bad_rate.rate_limit = Some("--exec=calc".to_string());
    assert!(build_download_args(&bad_rate).is_err());

    let mut bad_proxy = base_options("https://www.youtube.com/watch?v=dQw4w9WgXcQ");
    bad_proxy.proxy_url = Some("file:///etc/passwd".to_string());
    assert!(build_download_args(&bad_proxy).is_err());

    // 2. Kombinasi lengkap audio MP3 + metadata + thumbnail + rate limit + proxy valid
    let mut rich_opts = base_options("https://www.youtube.com/watch?v=dQw4w9WgXcQ");
    rich_opts.preset = DownloadQualityPreset::AudioMp3;
    rich_opts.audio_quality = Some(AudioQuality::Kbps320);
    rich_opts.embed_metadata = true;
    rich_opts.embed_thumbnail = true;
    rich_opts.rate_limit = Some("2.5m".to_string());
    rich_opts.proxy_url = Some("HTTPS://proxy.example.com:8443".to_string());

    let args = build_download_args(&rich_opts).expect("build rich audio args");
    let sep_idx = args.iter().position(|a| a == "--").expect("separator --");
    assert_eq!(
        args.get(sep_idx + 1).map(String::as_str),
        Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ")
    );
    assert!(args[..sep_idx].contains(&"-x".to_string()));
    assert!(args[..sep_idx].contains(&"--audio-format".to_string()));
    assert!(args[..sep_idx].contains(&"mp3".to_string()));
    assert!(args[..sep_idx].contains(&"--audio-quality".to_string()));
    assert!(args[..sep_idx].contains(&"320K".to_string()));
    assert!(args[..sep_idx].contains(&"--embed-metadata".to_string()));
    assert!(args[..sep_idx].contains(&"--embed-thumbnail".to_string()));
    assert!(args[..sep_idx].contains(&"--limit-rate".to_string()));
    assert!(args[..sep_idx].contains(&"2.5M".to_string()));
    assert!(args[..sep_idx].contains(&"--proxy".to_string()));
    assert!(args[..sep_idx].contains(&"https://proxy.example.com:8443".to_string()));
}

#[test]
fn progress_parser_handles_structured_cr_bursts_clamping_na_tokens_and_postprocessing() {
    // Beberapa frame dalam satu baris dipisahkan '\r' -> ambil frame terakhir
    let cr_burst = "SIMPAN_PROGRESS|downloading|1000|10000|NA|500|18\rSIMPAN_PROGRESS|downloading|5000|10000|NA|2500.6|2.4\r";
    let parsed = parse_engine_output_line("t-cr", cr_burst).expect("parse CR burst");
    match parsed {
        ParsedEngineLine::Progress { status, progress } => {
            assert_eq!(status, DownloadStatus::Downloading);
            assert_eq!(progress.task_id, "t-cr");
            assert!((progress.percent - 50.0).abs() < 0.01);
            assert_eq!(progress.downloaded_bytes, 5000);
            assert_eq!(progress.total_bytes, Some(10000));
            assert_eq!(progress.speed_bytes_per_sec, Some(2501));
            assert_eq!(progress.eta_seconds, Some(2));
        }
        other => panic!("unexpected parsed variant: {other:?}"),
    }

    // Overflow downloaded > total di-clamp ke 100%, fallback total_bytes_estimate
    let overflow = "SIMPAN_PROGRESS|downloading|12000|NA|10000|None|unknown";
    match parse_engine_output_line("t-ov", overflow).expect("parse overflow") {
        ParsedEngineLine::Progress { progress, .. } => {
            assert_eq!(progress.percent, 100.0);
            assert_eq!(progress.total_bytes, Some(10000));
            assert_eq!(progress.speed_bytes_per_sec, None);
            assert_eq!(progress.eta_seconds, None);
        }
        other => panic!("unexpected variant: {other:?}"),
    }

    // Status finished memaksa 100%, status error memetakan Failed
    let finished = "SIMPAN_PROGRESS|finished|8000|NA|NA|NA|0";
    match parse_engine_output_line("t-fin", finished).expect("parse finished") {
        ParsedEngineLine::Progress { status, progress } => {
            assert_eq!(status, DownloadStatus::Downloading);
            assert_eq!(progress.percent, 100.0);
        }
        other => panic!("unexpected variant: {other:?}"),
    }

    let failed = "SIMPAN_PROGRESS|error|512|4096|NA|NA|NA";
    let parsed_failed = parse_engine_output_line("t-err", failed).expect("parse error");
    assert_eq!(parsed_failed.mapped_status(), Some(DownloadStatus::Failed));

    // Post-processing & FinalFilepath dengan spasi & Unicode
    let pp_start = parse_engine_output_line("t-pp", "SIMPAN_POSTPROCESS|started|ExtractAudio")
        .expect("parse postprocess");
    assert_eq!(pp_start.mapped_status(), Some(DownloadStatus::Muxing));

    let pp_done = parse_engine_output_line("t-pp", "SIMPAN_POSTPROCESS|finished|ExtractAudio")
        .expect("parse postprocess finished");
    assert_eq!(pp_done.mapped_status(), None);

    let filepath = parse_engine_output_line(
        "t-fp",
        "SIMPAN_FILEPATH|C:\\Users\\Simpan\\Downloads\\Musik Nusantara 🎵 [abc].mp3",
    )
    .expect("parse filepath");
    assert_eq!(
        filepath,
        ParsedEngineLine::FinalFilepath(
            "C:\\Users\\Simpan\\Downloads\\Musik Nusantara 🎵 [abc].mp3".to_string()
        )
    );
    assert_eq!(filepath.mapped_status(), None);
}

#[test]
fn progress_parser_handles_classic_ytdlp_lines_units_hms_eta_and_noise() {
    // Classic line dengan MiB & ETA MM:SS
    let line_mib = "[download]  42.5% of ~10.00MiB at  2.00MiB/s ETA 00:05";
    match parse_engine_output_line("t-c1", line_mib).expect("parse classic MiB") {
        ParsedEngineLine::Progress { status, progress } => {
            assert_eq!(status, DownloadStatus::Downloading);
            assert!((progress.percent - 42.5).abs() < 0.01);
            assert_eq!(progress.total_bytes, Some(10 * 1024 * 1024));
            assert_eq!(progress.speed_bytes_per_sec, Some(2 * 1024 * 1024));
            assert_eq!(progress.eta_seconds, Some(5));
        }
        other => panic!("unexpected variant: {other:?}"),
    }

    // Classic line dengan GiB, KiB/s, dan ETA HH:MM:SS
    let line_gib = "[download] 12.0% of 1.50GiB at 512.00KiB/s ETA 01:02:03";
    match parse_engine_output_line("t-c2", line_gib).expect("parse classic GiB") {
        ParsedEngineLine::Progress { progress, .. } => {
            assert_eq!(progress.eta_seconds, Some(3723));
            assert_eq!(progress.speed_bytes_per_sec, Some(512 * 1024));
            assert!(progress.total_bytes.unwrap_or(0) > 1_500_000_000);
        }
        other => panic!("unexpected variant: {other:?}"),
    }

    // Classic postprocessor lines memetakan Muxing
    for (line, expected_pp) in [
        ("[Merger] Merging formats into \"out.mp4\"", "Merger"),
        ("[ExtractAudio] Destination: song.mp3", "ExtractAudio"),
        (
            "[EmbedSubtitle] Embedding subtitles in \"video.mp4\"",
            "EmbedSubtitle",
        ),
    ] {
        let parsed = parse_engine_output_line("t-cpp", line)
            .unwrap_or_else(|| panic!("expected postprocessor match for '{line}'"));
        assert_eq!(parsed.mapped_status(), Some(DownloadStatus::Muxing));
        assert_eq!(
            parsed,
            ParsedEngineLine::PostProcessing {
                status: "started".to_string(),
                postprocessor: Some(expected_pp.to_string()),
            }
        );
    }

    // Baris log biasa / tidak relevan mengembalikan None
    assert_eq!(parse_engine_output_line("t-n", ""), None);
    assert_eq!(
        parse_engine_output_line("t-n", "[youtube] Extracting URL: https://..."),
        None
    );
    assert_eq!(
        parse_engine_output_line("t-n", "SIMPAN_PROGRESS|incomplete|123"),
        None
    );
    assert_eq!(parse_engine_output_line("t-n", "SIMPAN_FILEPATH|NA"), None);
}

#[test]
fn format_normalizer_handles_tiktok_portrait_video_and_x_silent_gif_presets() {
    // 1. Video vertikal TikTok (1080x1920) dengan audio + storyboard mhtml yang harus dibuang
    let tiktok_parsed = detect_platform_url(
        "https://www.tiktok.com/@kreator.id/video/7345678901234567890?is_from_webapp=1",
    )
    .expect("parse tiktok url");
    let tiktok_raw = RawYtDlpMetadata {
        id: "7345678901234567890".to_string(),
        title: Some("Tips FFmpeg Cepat #editing #fyp".to_string()),
        uploader: Some("@kreator.id".to_string()),
        duration: Some(28.4),
        formats: vec![
            RawYtDlpFormat {
                format_id: "sb0".to_string(),
                ext: Some("mhtml".to_string()),
                vcodec: Some("none".to_string()),
                acodec: Some("none".to_string()),
                ..Default::default()
            },
            RawYtDlpFormat {
                format_id: "h264_1080".to_string(),
                ext: Some("mp4".to_string()),
                width: Some(1080),
                height: Some(1920),
                fps: Some(60.0),
                vcodec: Some("avc1".to_string()),
                acodec: Some("mp4a".to_string()),
                filesize: Some(9_200_000),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let tiktok_media = normalize_media_info(&tiktok_raw, &tiktok_parsed);
    assert_eq!(tiktok_media.platform, Platform::TikTok);
    assert_eq!(tiktok_media.formats.len(), 1);
    assert!(!is_silent_short_video_or_gif(&tiktok_media.formats));

    let tiktok_presets =
        build_quality_presets_for_platform(&tiktok_media.formats, Platform::TikTok);
    assert!(tiktok_presets
        .iter()
        .any(|p| p.preset == DownloadQualityPreset::Best && p.label.contains("Vertikal")));
    assert!(tiktok_presets
        .iter()
        .any(|p| p.preset == DownloadQualityPreset::AudioMp3 && p.label.contains("Sound TikTok")));

    // 2. GIF animasi senyap di X (video MP4 tanpa audio) -> tidak ada preset audio-only
    let x_parsed = detect_platform_url("https://x.com/rustlang/status/1890123456789012345")
        .expect("parse x url");
    let x_raw = RawYtDlpMetadata {
        id: "1890123456789012345".to_string(),
        title: Some("Rust Lang on X: \"Loop animasi cepat https://t.co/demoGif\"".to_string()),
        uploader: Some("@rustlang".to_string()),
        duration: Some(3.0),
        formats: vec![RawYtDlpFormat {
            format_id: "mp4-gif".to_string(),
            ext: Some("mp4".to_string()),
            width: Some(480),
            height: Some(480),
            fps: Some(25.0),
            vcodec: Some("avc1".to_string()),
            acodec: Some("none".to_string()),
            filesize: Some(420_000),
            ..Default::default()
        }],
        ..Default::default()
    };

    let x_media = normalize_media_info(&x_raw, &x_parsed);
    assert_eq!(x_media.platform, Platform::X);
    assert_eq!(x_media.title, "Loop animasi cepat");
    assert!(is_silent_short_video_or_gif(&x_media.formats));

    let x_presets = build_quality_presets_for_platform(&x_media.formats, Platform::X);
    assert!(!x_presets.is_empty());
    assert!(x_presets.iter().all(|p| !p.is_audio_only));
}
