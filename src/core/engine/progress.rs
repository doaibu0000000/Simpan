use serde::{Deserialize, Serialize};

use crate::core::engine::download::{FINAL_FILEPATH_PREFIX, POSTPROCESS_PREFIX, PROGRESS_PREFIX};
use crate::core::models::{DownloadProgress, DownloadStatus};

const CLASSIC_POSTPROCESSORS: [&str; 7] = [
    "Merger",
    "ExtractAudio",
    "EmbedSubtitle",
    "EmbedThumbnail",
    "Metadata",
    "VideoRemuxer",
    "FixupM3u8",
];

/// Event terstruktur hasil parsing satu baris stdout dari proses `yt-dlp`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ParsedEngineLine {
    Progress {
        status: DownloadStatus,
        progress: DownloadProgress,
    },
    PostProcessing {
        status: String,
        postprocessor: Option<String>,
    },
    FinalFilepath(String),
}

impl ParsedEngineLine {
    /// Memetakan event hasil parsing ke `DownloadStatus` yang sesuai untuk state tugas.
    pub fn mapped_status(&self) -> Option<DownloadStatus> {
        match self {
            ParsedEngineLine::Progress { status, .. } => Some(*status),
            ParsedEngineLine::PostProcessing { status, .. } => {
                match status.trim().to_ascii_lowercase().as_str() {
                    "started" | "processing" => Some(DownloadStatus::Muxing),
                    _ => None,
                }
            }
            ParsedEngineLine::FinalFilepath(_) => None,
        }
    }
}

/// Mem-parsing satu baris output stdout `yt-dlp` menjadi `ParsedEngineLine`:
/// 1. Template terstruktur `SIMPAN_PROGRESS|<status>|<downloaded>|<total>|<estimate>|<speed>|<eta>`
/// 2. Template post-processing `SIMPAN_POSTPROCESS|<status>|<postprocessor>`
/// 3. Path file final `SIMPAN_FILEPATH|<filepath>`
/// 4. Fallback baris klasik `yt-dlp` (`[download] 42.5% of ~12.34MiB ...`, `[Merger] ...`)
///
/// Baris log biasa lainnya mengembalikan `None`.
pub fn parse_engine_output_line(task_id: &str, line: &str) -> Option<ParsedEngineLine> {
    // Jika yt-dlp memancarkan beberapa update dipisahkan '\r', ambil segmen non-kosong terakhir.
    let active_line = line
        .split('\r')
        .rev()
        .map(str::trim)
        .find(|segment| !segment.is_empty())?;

    if let Some(payload) = active_line.strip_prefix(PROGRESS_PREFIX) {
        return parse_structured_progress(task_id, payload);
    }

    if let Some(payload) = active_line.strip_prefix(POSTPROCESS_PREFIX) {
        return parse_structured_postprocess(payload);
    }

    if let Some(payload) = active_line.strip_prefix(FINAL_FILEPATH_PREFIX) {
        return parse_final_filepath(payload);
    }

    if let Some(rest) = active_line.strip_prefix("[download]") {
        return parse_classic_download_line(task_id, rest.trim());
    }

    parse_classic_postprocess_line(active_line)
}

fn parse_structured_progress(task_id: &str, payload: &str) -> Option<ParsedEngineLine> {
    let parts: Vec<&str> = payload.split('|').collect();
    if parts.len() < 6 {
        return None;
    }

    let raw_status = parts[0].trim().to_ascii_lowercase();
    let status = match raw_status.as_str() {
        "downloading" | "finished" => DownloadStatus::Downloading,
        "error" => DownloadStatus::Failed,
        _ => return None,
    };

    let downloaded_bytes = parse_optional_u64(parts[1]).unwrap_or(0);
    let total_bytes = parse_optional_u64(parts[2])
        .filter(|&b| b > 0)
        .or_else(|| parse_optional_u64(parts[3]).filter(|&b| b > 0));
    let speed_bytes_per_sec = parse_optional_u64(parts[4]);
    let eta_seconds = parse_optional_u64(parts[5]);

    let percent = if raw_status == "finished" {
        100.0
    } else if let Some(total) = total_bytes {
        ((downloaded_bytes as f64 / total as f64) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    Some(ParsedEngineLine::Progress {
        status,
        progress: DownloadProgress {
            task_id: task_id.to_string(),
            percent,
            downloaded_bytes,
            total_bytes,
            speed_bytes_per_sec,
            eta_seconds,
        },
    })
}

fn parse_structured_postprocess(payload: &str) -> Option<ParsedEngineLine> {
    let mut parts = payload.splitn(2, '|');
    let status = parts.next()?.trim();
    if status.is_empty() || is_missing_token(status) {
        return None;
    }

    let postprocessor = parts
        .next()
        .map(str::trim)
        .filter(|value| !value.is_empty() && !is_missing_token(value))
        .map(ToString::to_string);

    Some(ParsedEngineLine::PostProcessing {
        status: status.to_string(),
        postprocessor,
    })
}

fn parse_final_filepath(payload: &str) -> Option<ParsedEngineLine> {
    let path = payload.trim();
    if path.is_empty() || is_missing_token(path) {
        return None;
    }

    Some(ParsedEngineLine::FinalFilepath(path.to_string()))
}

fn parse_classic_download_line(task_id: &str, body: &str) -> Option<ParsedEngineLine> {
    let mut tokens = body.split_whitespace();
    let pct_token = tokens.next()?;
    let pct_raw = pct_token.strip_suffix('%')?;
    let pct_val: f64 = pct_raw.parse().ok()?;
    if !pct_val.is_finite() {
        return None;
    }
    let percent = pct_val.clamp(0.0, 100.0);

    let total_bytes = extract_token_after(body, " of ").and_then(parse_human_byte_size);
    let downloaded_bytes = total_bytes
        .map(|total| ((total as f64) * (percent / 100.0)).round() as u64)
        .unwrap_or(0);

    let speed_bytes_per_sec = extract_token_after(body, " at ")
        .and_then(|token| token.strip_suffix("/s"))
        .and_then(parse_human_byte_size);

    let eta_seconds = extract_token_after(body, " ETA ").and_then(parse_eta_hms);

    Some(ParsedEngineLine::Progress {
        status: DownloadStatus::Downloading,
        progress: DownloadProgress {
            task_id: task_id.to_string(),
            percent,
            downloaded_bytes,
            total_bytes,
            speed_bytes_per_sec,
            eta_seconds,
        },
    })
}

fn parse_classic_postprocess_line(line: &str) -> Option<ParsedEngineLine> {
    let rest = line.strip_prefix('[')?;
    let (tag, detail) = rest.split_once(']')?;
    let tag_trimmed = tag.trim();
    if detail.trim().is_empty() {
        return None;
    }

    if CLASSIC_POSTPROCESSORS
        .iter()
        .any(|known| known.eq_ignore_ascii_case(tag_trimmed))
    {
        return Some(ParsedEngineLine::PostProcessing {
            status: "started".to_string(),
            postprocessor: Some(tag_trimmed.to_string()),
        });
    }

    None
}

fn extract_token_after<'a>(haystack: &'a str, marker: &str) -> Option<&'a str> {
    let idx = haystack.find(marker)?;
    haystack[idx + marker.len()..].split_whitespace().next()
}

fn is_missing_token(token: &str) -> bool {
    matches!(
        token.trim().to_ascii_lowercase().as_str(),
        "" | "na" | "n/a" | "none" | "null" | "unknown"
    )
}

fn parse_optional_u64(raw: &str) -> Option<u64> {
    let trimmed = raw.trim();
    if is_missing_token(trimmed) {
        return None;
    }

    let value: f64 = trimmed.parse().ok()?;
    if !value.is_finite() || value < 0.0 {
        return None;
    }

    Some(value.round() as u64)
}

/// Mem-parsing ukuran byte bergaya manusia dari output klasik `yt-dlp`
/// (mis. `~12.34MiB`, `2.50MiB`, `512KiB`, `1.2GB`, `800B`).
pub fn parse_human_byte_size(raw: &str) -> Option<u64> {
    let cleaned = raw.trim().trim_start_matches('~').trim();
    if is_missing_token(cleaned) {
        return None;
    }

    let split_idx = cleaned
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(cleaned.len());

    let number_part = &cleaned[..split_idx];
    let unit_part = cleaned[split_idx..].trim();
    if number_part.is_empty() {
        return None;
    }

    let num: f64 = number_part.parse().ok()?;
    if !num.is_finite() || num < 0.0 {
        return None;
    }

    let multiplier: f64 = match unit_part.to_ascii_lowercase().as_str() {
        "" | "b" => 1.0,
        "kib" => 1024.0,
        "mib" => 1024.0 * 1024.0,
        "gib" => 1024.0 * 1024.0 * 1024.0,
        "tib" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        "kb" => 1_000.0,
        "mb" => 1_000_000.0,
        "gb" => 1_000_000_000.0,
        "tb" => 1_000_000_000_000.0,
        _ => return None,
    };

    Some((num * multiplier).round() as u64)
}

/// Mem-parsing format durasi ETA `MM:SS` atau `HH:MM:SS` menjadi detik.
pub fn parse_eta_hms(raw: &str) -> Option<u64> {
    let trimmed = raw.trim();
    if is_missing_token(trimmed) {
        return None;
    }

    let parts: Vec<u64> = trimmed
        .split(':')
        .map(|part| part.parse::<u64>().ok())
        .collect::<Option<Vec<_>>>()?;

    match parts.as_slice() {
        [minutes, seconds] => Some(minutes.saturating_mul(60).saturating_add(*seconds)),
        [hours, minutes, seconds] => Some(
            hours
                .saturating_mul(3600)
                .saturating_add(minutes.saturating_mul(60))
                .saturating_add(*seconds),
        ),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_structured_downloading_progress_with_total_and_floats() {
        let line = "SIMPAN_PROGRESS|downloading|5242880|10485760|11000000|2621440.6|2.4";
        let parsed =
            parse_engine_output_line("task-01", line).expect("should parse structured progress");

        assert_eq!(parsed.mapped_status(), Some(DownloadStatus::Downloading));
        match parsed {
            ParsedEngineLine::Progress { status, progress } => {
                assert_eq!(status, DownloadStatus::Downloading);
                assert_eq!(progress.task_id, "task-01");
                assert!((progress.percent - 50.0).abs() < 0.001);
                assert_eq!(progress.downloaded_bytes, 5_242_880);
                assert_eq!(progress.total_bytes, Some(10_485_760));
                assert_eq!(progress.speed_bytes_per_sec, Some(2_621_441));
                assert_eq!(progress.eta_seconds, Some(2));
            }
            other => panic!("expected Progress, got {other:?}"),
        }
    }

    #[test]
    fn parses_structured_progress_with_na_and_estimate_fallback() {
        let line = "SIMPAN_PROGRESS|downloading|2500000.2|NA|10000000|None|NA";
        let parsed = parse_engine_output_line("task-02", line)
            .expect("should fall back to total_bytes_estimate");

        match parsed {
            ParsedEngineLine::Progress { status, progress } => {
                assert_eq!(status, DownloadStatus::Downloading);
                assert_eq!(progress.downloaded_bytes, 2_500_000);
                assert_eq!(progress.total_bytes, Some(10_000_000));
                assert!((progress.percent - 25.0).abs() < 0.001);
                assert_eq!(progress.speed_bytes_per_sec, None);
                assert_eq!(progress.eta_seconds, None);
            }
            other => panic!("expected Progress, got {other:?}"),
        }

        // Ketika total & estimate sama-sama NA, percent = 0.0 dan tidak panic
        let unknown_total = "SIMPAN_PROGRESS|downloading|1024|NA|NA|512|NA";
        match parse_engine_output_line("task-02", unknown_total).unwrap() {
            ParsedEngineLine::Progress { progress, .. } => {
                assert_eq!(progress.percent, 0.0);
                assert_eq!(progress.total_bytes, None);
                assert_eq!(progress.downloaded_bytes, 1024);
                assert_eq!(progress.speed_bytes_per_sec, Some(512));
            }
            other => panic!("expected Progress, got {other:?}"),
        }
    }

    #[test]
    fn parses_structured_finished_progress_clamped_to_100() {
        let line = "\rSIMPAN_PROGRESS|finished|15000000|14900000|NA|NA|0\r\n";
        let parsed =
            parse_engine_output_line("task-03", line).expect("should parse finished progress");

        match parsed {
            ParsedEngineLine::Progress { status, progress } => {
                assert_eq!(status, DownloadStatus::Downloading);
                assert_eq!(progress.percent, 100.0);
                assert_eq!(progress.downloaded_bytes, 15_000_000);
                assert_eq!(progress.total_bytes, Some(14_900_000));
                assert_eq!(progress.eta_seconds, Some(0));
            }
            other => panic!("expected Progress, got {other:?}"),
        }
    }

    #[test]
    fn parses_structured_postprocess_and_maps_active_stage_to_muxing() {
        let started = parse_engine_output_line("task-04", "SIMPAN_POSTPROCESS|started|Merger")
            .expect("should parse Merger started");
        assert_eq!(started.mapped_status(), Some(DownloadStatus::Muxing));
        assert_eq!(
            started,
            ParsedEngineLine::PostProcessing {
                status: "started".to_string(),
                postprocessor: Some("Merger".to_string()),
            }
        );

        let extract =
            parse_engine_output_line("task-04", "SIMPAN_POSTPROCESS|processing|ExtractAudio")
                .expect("should parse ExtractAudio processing");
        assert_eq!(extract.mapped_status(), Some(DownloadStatus::Muxing));

        let finished =
            parse_engine_output_line("task-04", "SIMPAN_POSTPROCESS|finished|FFmpegEmbedSubtitle")
                .expect("should parse postprocess finished");
        assert_eq!(finished.mapped_status(), None);

        let na_pp = parse_engine_output_line("task-04", "SIMPAN_POSTPROCESS|started|NA")
            .expect("should handle NA postprocessor name");
        assert_eq!(
            na_pp,
            ParsedEngineLine::PostProcessing {
                status: "started".to_string(),
                postprocessor: None,
            }
        );
    }

    #[test]
    fn parses_final_filepath_on_windows_and_unix() {
        let win = parse_engine_output_line(
            "task-05",
            r"SIMPAN_FILEPATH|C:\Users\Dev Vis\Downloads\Demo Video [dQw4w9WgXcQ].mp4",
        )
        .expect("should parse Windows filepath");
        assert_eq!(
            win,
            ParsedEngineLine::FinalFilepath(
                r"C:\Users\Dev Vis\Downloads\Demo Video [dQw4w9WgXcQ].mp4".to_string()
            )
        );
        assert_eq!(win.mapped_status(), None);

        let unix = parse_engine_output_line(
            "task-05",
            "SIMPAN_FILEPATH|/home/agung/Downloads/Simpan | Clip [abc].mp4",
        )
        .expect("should preserve pipe characters inside filepath");
        assert_eq!(
            unix,
            ParsedEngineLine::FinalFilepath(
                "/home/agung/Downloads/Simpan | Clip [abc].mp4".to_string()
            )
        );

        assert_eq!(
            parse_engine_output_line("task-05", "SIMPAN_FILEPATH|NA"),
            None
        );
        assert_eq!(
            parse_engine_output_line("task-05", "SIMPAN_FILEPATH|   "),
            None
        );
    }

    #[test]
    fn parses_classic_ytdlp_download_and_merger_fallback_lines() {
        let classic = "[download]  42.5% of ~12.34MiB at 2.50MiB/s ETA 00:03";
        let parsed =
            parse_engine_output_line("task-06", classic).expect("should parse classic download");

        match parsed {
            ParsedEngineLine::Progress { status, progress } => {
                assert_eq!(status, DownloadStatus::Downloading);
                assert!((progress.percent - 42.5).abs() < 0.001);
                assert_eq!(progress.total_bytes, Some(12_939_428));
                assert_eq!(progress.speed_bytes_per_sec, Some(2_621_440));
                assert_eq!(progress.eta_seconds, Some(3));
                assert!(progress.downloaded_bytes > 5_400_000);
            }
            other => panic!("expected Progress, got {other:?}"),
        }

        let unknown_speed = "[download]  80.0% of 10.00MiB at Unknown B/s ETA 01:02:03";
        match parse_engine_output_line("task-06", unknown_speed).unwrap() {
            ParsedEngineLine::Progress { progress, .. } => {
                assert_eq!(progress.speed_bytes_per_sec, None);
                assert_eq!(progress.eta_seconds, Some(3723));
            }
            other => panic!("expected Progress, got {other:?}"),
        }

        let merger =
            parse_engine_output_line("task-06", r#"[Merger] Merging formats into "video.mp4""#)
                .expect("should parse classic [Merger] line");
        assert_eq!(merger.mapped_status(), Some(DownloadStatus::Muxing));
        assert_eq!(
            merger,
            ParsedEngineLine::PostProcessing {
                status: "started".to_string(),
                postprocessor: Some("Merger".to_string()),
            }
        );
    }

    #[test]
    fn ignores_unrelated_log_and_non_progress_lines() {
        let ignored_lines = [
            "",
            "   \r\n ",
            "[youtube] Extracting URL: https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "[info] dQw4w9WgXcQ: Downloading 1 format(s): 137+140",
            "[download] Destination: /tmp/video.mp4",
            "[download] /tmp/video.mp4 has already been downloaded",
            "WARNING: Falling back to generic extractor",
            "SIMPAN_PROGRESS|unknown_state|0|100|NA|NA|NA",
            "SIMPAN_PROGRESS|downloading|incomplete_fields",
        ];

        for line in ignored_lines {
            assert_eq!(
                parse_engine_output_line("task-07", line),
                None,
                "expected line '{line}' to return None"
            );
        }
    }

    #[test]
    fn helper_parsers_handle_sizes_and_eta_formats() {
        assert_eq!(parse_human_byte_size("512B"), Some(512));
        assert_eq!(parse_human_byte_size("1.00KiB"), Some(1024));
        assert_eq!(parse_human_byte_size("~2.00MiB"), Some(2 * 1024 * 1024));
        assert_eq!(parse_human_byte_size("1.5MB"), Some(1_500_000));
        assert_eq!(parse_human_byte_size("Unknown"), None);

        assert_eq!(parse_eta_hms("00:45"), Some(45));
        assert_eq!(parse_eta_hms("02:15"), Some(135));
        assert_eq!(parse_eta_hms("1:02:15"), Some(3735));
        assert_eq!(parse_eta_hms("Unknown"), None);
    }

    #[test]
    fn parses_latest_carriage_return_segment_and_error_status() {
        let cr_line = "SIMPAN_PROGRESS|downloading|100|1000|NA|100|9\rSIMPAN_PROGRESS|downloading|750|1000|NA|250|1";
        match parse_engine_output_line("task-08", cr_line).unwrap() {
            ParsedEngineLine::Progress { status, progress } => {
                assert_eq!(status, DownloadStatus::Downloading);
                assert_eq!(progress.downloaded_bytes, 750);
                assert!((progress.percent - 75.0).abs() < 0.01);
                assert_eq!(progress.eta_seconds, Some(1));
            }
            other => panic!("expected Progress, got {other:?}"),
        }

        let err_line = "SIMPAN_PROGRESS|error|250|1000|NA|NA|NA";
        let parsed = parse_engine_output_line("task-08", err_line).unwrap();
        assert_eq!(parsed.mapped_status(), Some(DownloadStatus::Failed));
    }
}
