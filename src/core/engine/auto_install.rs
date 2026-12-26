//! Pemasang otomatis murni Rust untuk dependensi inti Simpan (`yt-dlp` & `FFmpeg`).
//!
//! Bila pengguna membuka Simpan di komputer baru yang belum memiliki `yt-dlp` atau `FFmpeg`,
//! modul ini mengunduh dan memasang biner resmi secara otomatis tanpa hak Admin/UAC ke dalam
//! folder alat terkelola Simpan (`%APPDATA%\Simpan\tools` di Windows), lengkap dengan ekstraktor
//! ZIP murni Rust (`flate2`) dan fallback `winget` / `brew` sehingga pengguna langsung siap pakai.

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use flate2::read::DeflateDecoder;

use crate::core::dependencies::{
    check_all_dependencies, invalidate_binary_path_cache, managed_tools_dir, FFMPEG_BINARY,
    YT_DLP_BINARY,
};
use crate::core::http::build_high_throughput_agent;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Progres langsung pemasangan otomatis untuk ditampilkan pada pil status & modal UI.
#[derive(Debug, Clone)]
pub struct AutoInstallProgress {
    pub stage_label: String,
    pub percent: Option<u8>,
}

/// Ringkasan akhir setelah pemasangan otomatis selesai dijalankan.
#[derive(Debug, Clone)]
pub struct AutoInstallSummary {
    pub installed_items: Vec<String>,
    pub failed_items: Vec<(String, String)>,
    pub all_ready: bool,
}

/// Memasang seluruh dependensi yang belum terdeteksi (`yt-dlp`, `ffmpeg`) secara otomatis.
pub fn install_missing_dependencies<F>(
    missing: &[String],
    proxy_url: Option<&str>,
    mut on_progress: F,
) -> AutoInstallSummary
where
    F: FnMut(AutoInstallProgress),
{
    let tools_dir = managed_tools_dir();
    if let Err(err) = fs::create_dir_all(&tools_dir) {
        return AutoInstallSummary {
            installed_items: Vec::new(),
            failed_items: vec![(
                "folder".to_string(),
                format!("Gagal membuat folder alat Simpan: {err}"),
            )],
            all_ready: false,
        };
    }

    let need_ytdlp = missing
        .iter()
        .any(|m| m.eq_ignore_ascii_case(YT_DLP_BINARY));
    let need_ffmpeg = missing
        .iter()
        .any(|m| m.eq_ignore_ascii_case(FFMPEG_BINARY));

    let mut installed_items = Vec::new();
    let mut failed_items = Vec::new();

    if need_ytdlp {
        on_progress(AutoInstallProgress {
            stage_label: "Memasang yt-dlp otomatis...".to_string(),
            percent: Some(0),
        });
        match install_yt_dlp(&tools_dir, proxy_url, &mut on_progress) {
            Ok(()) => installed_items.push(YT_DLP_BINARY.to_string()),
            Err(err) => failed_items.push((YT_DLP_BINARY.to_string(), err)),
        }
    }

    if need_ffmpeg {
        on_progress(AutoInstallProgress {
            stage_label: "Memasang FFmpeg otomatis...".to_string(),
            percent: Some(0),
        });
        match install_ffmpeg(&tools_dir, proxy_url, &mut on_progress) {
            Ok(()) => installed_items.push(FFMPEG_BINARY.to_string()),
            Err(err) => failed_items.push((FFMPEG_BINARY.to_string(), err)),
        }
    }

    on_progress(AutoInstallProgress {
        stage_label: "Memverifikasi yt-dlp & FFmpeg...".to_string(),
        percent: Some(100),
    });

    invalidate_binary_path_cache();
    let statuses = check_all_dependencies();
    let all_ready = !statuses.is_empty() && statuses.iter().all(|s| s.installed);

    AutoInstallSummary {
        installed_items,
        failed_items,
        all_ready,
    }
}

fn install_yt_dlp<F>(
    tools_dir: &Path,
    proxy_url: Option<&str>,
    on_progress: &mut F,
) -> Result<(), String>
where
    F: FnMut(AutoInstallProgress),
{
    #[cfg(windows)]
    let (url, target_name) = (
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe",
        "yt-dlp.exe",
    );

    #[cfg(target_os = "macos")]
    let (url, target_name) = (
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos",
        "yt-dlp",
    );

    #[cfg(all(unix, not(target_os = "macos")))]
    let (url, target_name) = {
        let asset = if cfg!(target_arch = "aarch64") {
            "yt-dlp_linux_aarch64"
        } else {
            "yt-dlp_linux"
        };
        (
            if asset == "yt-dlp_linux_aarch64" {
                "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux_aarch64"
            } else {
                "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux"
            },
            "yt-dlp",
        )
    };

    let dest = tools_dir.join(target_name);
    let direct_res = download_file_with_progress(
        url,
        &dest,
        1024 * 1024, // minimal 1 MiB agar bukan halaman HTML error
        proxy_url,
        |pct| {
            on_progress(AutoInstallProgress {
                stage_label: "Mengunduh yt-dlp otomatis...".to_string(),
                percent: pct,
            });
        },
    );

    if direct_res.is_ok() {
        make_executable(&dest)?;
        return Ok(());
    }

    // Cadangan via package manager OS (winget di Windows, brew di macOS)
    #[cfg(windows)]
    {
        on_progress(AutoInstallProgress {
            stage_label: "Memasang yt-dlp via winget...".to_string(),
            percent: None,
        });
        if run_silent_command(
            "winget",
            &[
                "install",
                "-e",
                "--id",
                "yt-dlp.yt-dlp",
                "--accept-source-agreements",
                "--accept-package-agreements",
                "--silent",
            ],
        )
        .is_ok()
        {
            return Ok(());
        }
    }

    #[cfg(target_os = "macos")]
    {
        on_progress(AutoInstallProgress {
            stage_label: "Memasang yt-dlp via Homebrew...".to_string(),
            percent: None,
        });
        if run_brew_install("yt-dlp").is_ok() {
            return Ok(());
        }
    }

    direct_res
}

fn install_ffmpeg<F>(
    tools_dir: &Path,
    proxy_url: Option<&str>,
    on_progress: &mut F,
) -> Result<(), String>
where
    F: FnMut(AutoInstallProgress),
{
    #[cfg(windows)]
    {
        let mirrors = [
            "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip",
            "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip",
        ];

        let temp_zip = tools_dir.join(format!(".simpan-ffmpeg-{}.zip", std::process::id()));
        let mut last_err = String::new();

        for url in mirrors {
            let dl = download_file_with_progress(
                url,
                &temp_zip,
                8 * 1024 * 1024, // arsip FFmpeg resmi > 8 MiB
                proxy_url,
                |pct| {
                    on_progress(AutoInstallProgress {
                        stage_label: "Mengunduh FFmpeg otomatis...".to_string(),
                        percent: pct.map(|p| ((p as u16 * 85) / 100) as u8),
                    });
                },
            );

            match dl {
                Ok(()) => {
                    on_progress(AutoInstallProgress {
                        stage_label: "Mengekstrak FFmpeg...".to_string(),
                        percent: Some(90),
                    });
                    let extracted = extract_named_files_from_zip(
                        &temp_zip,
                        tools_dir,
                        &["ffmpeg.exe", "ffprobe.exe"],
                    );
                    let _ = fs::remove_file(&temp_zip);
                    match extracted {
                        Ok(count) if count >= 1 && tools_dir.join("ffmpeg.exe").is_file() => {
                            return Ok(());
                        }
                        Ok(_) => {
                            last_err =
                                "Arsip FFmpeg tidak berisi berkas ffmpeg.exe yang diharapkan."
                                    .to_string();
                        }
                        Err(err) => {
                            last_err = err;
                        }
                    }
                }
                Err(err) => {
                    let _ = fs::remove_file(&temp_zip);
                    last_err = err;
                }
            }
        }

        // Cadangan otomatis via winget bila unduhan langsung terblokir firewall
        on_progress(AutoInstallProgress {
            stage_label: "Memasang FFmpeg via winget...".to_string(),
            percent: None,
        });
        if run_silent_command(
            "winget",
            &[
                "install",
                "-e",
                "--id",
                "Gyan.FFmpeg",
                "--accept-source-agreements",
                "--accept-package-agreements",
                "--silent",
            ],
        )
        .is_ok()
        {
            return Ok(());
        }

        Err(if last_err.is_empty() {
            "Gagal mengunduh atau memasang FFmpeg secara otomatis.".to_string()
        } else {
            last_err
        })
    }

    #[cfg(target_os = "macos")]
    {
        let _ = (tools_dir, proxy_url);
        on_progress(AutoInstallProgress {
            stage_label: "Memasang FFmpeg via Homebrew...".to_string(),
            percent: None,
        });
        run_brew_install("ffmpeg")
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let url = if cfg!(target_arch = "aarch64") {
            "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-linuxarm64-gpl.tar.xz"
        } else {
            "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-linux64-gpl.tar.xz"
        };
        let temp_tar = tools_dir.join(format!(".simpan-ffmpeg-{}.tar.xz", std::process::id()));
        let dl = download_file_with_progress(url, &temp_tar, 8 * 1024 * 1024, proxy_url, |pct| {
            on_progress(AutoInstallProgress {
                stage_label: "Mengunduh FFmpeg otomatis...".to_string(),
                percent: pct.map(|p| ((p as u16 * 85) / 100) as u8),
            });
        });
        dl?;

        on_progress(AutoInstallProgress {
            stage_label: "Mengekstrak FFmpeg...".to_string(),
            percent: Some(90),
        });
        let extract_dir = tools_dir.join(format!(".simpan-ff-extract-{}", std::process::id()));
        let _ = fs::create_dir_all(&extract_dir);
        let tar_res = Command::new("tar")
            .args(["-xJf"])
            .arg(&temp_tar)
            .args(["-C"])
            .arg(&extract_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output();
        let _ = fs::remove_file(&temp_tar);

        let moved = match tar_res {
            Ok(out) if out.status.success() => {
                move_extracted_unix_binaries(&extract_dir, tools_dir)
            }
            Ok(out) => Err(format!(
                "Gagal mengekstrak arsip FFmpeg: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            )),
            Err(err) => Err(format!(
                "Gagal menjalankan tar untuk ekstraksi FFmpeg: {err}"
            )),
        };
        let _ = fs::remove_dir_all(&extract_dir);
        moved
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn move_extracted_unix_binaries(extract_dir: &Path, tools_dir: &Path) -> Result<(), String> {
    let mut found_ffmpeg = false;
    let mut stack = vec![extract_dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                if name == "ffmpeg" || name == "ffprobe" {
                    let target = tools_dir.join(name);
                    fs::copy(&p, &target).map_err(|err| format!("Gagal menyalin {name}: {err}"))?;
                    make_executable(&target)?;
                    if name == "ffmpeg" {
                        found_ffmpeg = true;
                    }
                }
            }
        }
    }
    if found_ffmpeg {
        Ok(())
    } else {
        Err("Berkas ffmpeg tidak ditemukan di dalam arsip.".to_string())
    }
}

#[cfg(target_os = "macos")]
fn run_brew_install(formula: &str) -> Result<(), String> {
    let brew_bin = [
        Path::new("/opt/homebrew/bin/brew"),
        Path::new("/usr/local/bin/brew"),
        Path::new("brew"),
    ]
    .into_iter()
    .find(|p| p.is_file() || *p == Path::new("brew"))
    .unwrap_or(Path::new("brew"));

    let out = Command::new(brew_bin)
        .args(["install", formula])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|err| format!("Gagal menjalankan Homebrew untuk memasang {formula}: {err}"))?;

    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "Homebrew gagal memasang {formula}: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

#[cfg(windows)]
fn run_silent_command(program: &str, args: &[&str]) -> Result<(), String> {
    use std::os::windows::process::CommandExt;

    let out = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|err| format!("Gagal menjalankan {program}: {err}"))?;

    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{program} keluar dengan kode {:?}: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

fn make_executable(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(path)
            .map_err(|err| format!("Gagal membaca izin berkas: {err}"))?
            .permissions();
        perms.set_mode(0o755);
        fs::set_permissions(path, perms)
            .map_err(|err| format!("Gagal mengatur izin eksekusi: {err}"))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

/// Mengunduh berkas secara atomik (`.part` -> rename) dengan pelaporan progres berkala.
fn download_file_with_progress<F>(
    url: &str,
    dest: &Path,
    min_bytes: u64,
    proxy_url: Option<&str>,
    mut on_percent: F,
) -> Result<(), String>
where
    F: FnMut(Option<u8>),
{
    let agent = build_high_throughput_agent(proxy_url);
    let resp = agent
        .get(url)
        .call()
        .map_err(|err| format!("Gagal mengunduh dari {url}: {err}"))?;

    let total_bytes: Option<u64> = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
        .filter(|&n| n > 0);

    let part_path = PathBuf::from(format!("{}.part", dest.display()));
    let mut file = File::create(&part_path).map_err(|err| {
        format!(
            "Gagal membuat berkas sementara '{}': {err}",
            part_path.display()
        )
    })?;

    let mut reader = resp.into_body().into_reader();
    let mut buf = vec![0u8; 128 * 1024];
    let mut downloaded: u64 = 0;
    let mut last_emit = Instant::now() - Duration::from_secs(1);

    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if let Err(err) = file.write_all(&buf[..n]) {
                    drop(file);
                    let _ = fs::remove_file(&part_path);
                    return Err(format!("Gagal menulis berkas unduhan: {err}"));
                }
                downloaded += n as u64;
                if last_emit.elapsed() >= Duration::from_millis(120) {
                    let pct = total_bytes.map(|tot| ((downloaded * 100) / tot).min(100) as u8);
                    on_percent(pct);
                    last_emit = Instant::now();
                }
            }
            Err(err) => {
                drop(file);
                let _ = fs::remove_file(&part_path);
                return Err(format!("Unduhan terputus di tengah jalan: {err}"));
            }
        }
    }

    if let Err(err) = file.flush() {
        drop(file);
        let _ = fs::remove_file(&part_path);
        return Err(format!("Gagal menyelesaikan penulisan berkas: {err}"));
    }
    drop(file);

    if downloaded < min_bytes {
        let _ = fs::remove_file(&part_path);
        return Err(format!(
            "Ukuran berkas hasil unduhan terlalu kecil ({downloaded} byte), kemungkinan tautan diblokir."
        ));
    }

    on_percent(Some(100));
    let _ = fs::remove_file(dest);
    fs::rename(&part_path, dest).map_err(|err| {
        let _ = fs::remove_file(&part_path);
        format!("Gagal memindahkan berkas ke '{}': {err}", dest.display())
    })
}

// ---------------------------------------------------------------------------
// Ekstraktor ZIP minimal murni Rust (Stored & Deflate via `flate2`) — 0 crate baru
// ---------------------------------------------------------------------------

fn read_u16_le(slice: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([slice[off], slice[off + 1]])
}

fn read_u32_le(slice: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([slice[off], slice[off + 1], slice[off + 2], slice[off + 3]])
}

/// Mengekstrak berkas tertentu (dicocokkan berdasarkan nama akhir / basename, tidak peka huruf besar)
/// dari arsip ZIP standar ke dalam `dest_dir` menggunakan `flate2` murni Rust.
pub fn extract_named_files_from_zip(
    zip_path: &Path,
    dest_dir: &Path,
    wanted_basenames: &[&str],
) -> Result<usize, String> {
    let mut file = File::open(zip_path).map_err(|err| format!("Gagal membuka arsip ZIP: {err}"))?;
    let file_len = file
        .metadata()
        .map_err(|err| format!("Gagal membaca ukuran arsip ZIP: {err}"))?
        .len();

    if file_len < 22 {
        return Err("Berkas ZIP terlalu kecil atau rusak.".to_string());
    }

    // 1. Cari End of Central Directory Record (EOCD: 0x06054b50) di 66 KB terakhir
    let tail_len = file_len.min(65_557) as usize;
    file.seek(SeekFrom::End(-(tail_len as i64)))
        .map_err(|err| format!("Gagal mencari header ZIP: {err}"))?;
    let mut tail = vec![0u8; tail_len];
    file.read_exact(&mut tail)
        .map_err(|err| format!("Gagal membaca akhir berkas ZIP: {err}"))?;

    let eocd_pos = (0..=tail_len.saturating_sub(22))
        .rev()
        .find(|&i| read_u32_le(&tail, i) == 0x0605_4b50)
        .ok_or_else(|| "Signature End-of-Central-Directory ZIP tidak ditemukan.".to_string())?;

    let cd_entries = read_u16_le(&tail, eocd_pos + 10) as usize;
    let cd_size = read_u32_le(&tail, eocd_pos + 12) as usize;
    let cd_offset = read_u32_le(&tail, eocd_pos + 16) as u64;

    if cd_offset + (cd_size as u64) > file_len {
        return Err("Offset Central Directory ZIP melampaui ukuran berkas.".to_string());
    }

    // 2. Baca Central Directory dan temukan entri yang diminta
    file.seek(SeekFrom::Start(cd_offset))
        .map_err(|err| format!("Gagal membaca Central Directory ZIP: {err}"))?;
    let mut cd = vec![0u8; cd_size];
    file.read_exact(&mut cd)
        .map_err(|err| format!("Gagal memuat daftar berkas ZIP: {err}"))?;

    let mut pos = 0usize;
    let mut extracted = 0usize;

    for _ in 0..cd_entries {
        if pos + 46 > cd.len() || read_u32_le(&cd, pos) != 0x0201_4b50 {
            break;
        }
        let method = read_u16_le(&cd, pos + 10);
        let comp_size = read_u32_le(&cd, pos + 20) as u64;
        let name_len = read_u16_le(&cd, pos + 28) as usize;
        let extra_len = read_u16_le(&cd, pos + 30) as usize;
        let comment_len = read_u16_le(&cd, pos + 32) as usize;
        let local_header_off = read_u32_le(&cd, pos + 42) as u64;

        let name_start = pos + 46;
        let name_end = name_start + name_len;
        if name_end > cd.len() {
            break;
        }
        let entry_name = String::from_utf8_lossy(&cd[name_start..name_end]);
        pos = name_end + extra_len + comment_len;

        let basename = entry_name
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(entry_name.as_ref());

        let Some(&matched_name) = wanted_basenames
            .iter()
            .find(|w| w.eq_ignore_ascii_case(basename))
        else {
            continue;
        };

        // 3. Baca Local File Header (0x04034b50) untuk menentukan offset data terkompresi
        file.seek(SeekFrom::Start(local_header_off))
            .map_err(|err| format!("Gagal menuju entri ZIP '{basename}': {err}"))?;
        let mut lfh = [0u8; 30];
        file.read_exact(&mut lfh)
            .map_err(|err| format!("Gagal membaca Local File Header '{basename}': {err}"))?;
        if read_u32_le(&lfh, 0) != 0x0403_4b50 {
            return Err(format!("Local File Header ZIP '{basename}' tidak valid."));
        }
        let lfh_name_len = read_u16_le(&lfh, 26) as u64;
        let lfh_extra_len = read_u16_le(&lfh, 28) as u64;
        let data_off = local_header_off + 30 + lfh_name_len + lfh_extra_len;

        file.seek(SeekFrom::Start(data_off))
            .map_err(|err| format!("Gagal menuju payload ZIP '{basename}': {err}"))?;

        let target_path = dest_dir.join(matched_name);
        let part_path = PathBuf::from(format!("{}.part", target_path.display()));
        let mut out_file = File::create(&part_path).map_err(|err| {
            format!("Gagal membuat berkas hasil ekstraksi '{matched_name}': {err}")
        })?;

        let mut limited = (&mut file).take(comp_size);
        let copy_res: io::Result<u64> = match method {
            0 => io::copy(&mut limited, &mut out_file),
            8 => {
                let mut decoder = DeflateDecoder::new(limited);
                io::copy(&mut decoder, &mut out_file)
            }
            other => {
                drop(out_file);
                let _ = fs::remove_file(&part_path);
                return Err(format!(
                    "Metode kompresi ZIP {other} pada '{basename}' tidak didukung."
                ));
            }
        };

        if let Err(err) = copy_res.and_then(|_| out_file.flush()) {
            drop(out_file);
            let _ = fs::remove_file(&part_path);
            return Err(format!("Gagal mengekstrak '{matched_name}': {err}"));
        }
        drop(out_file);

        let _ = fs::remove_file(&target_path);
        fs::rename(&part_path, &target_path).map_err(|err| {
            let _ = fs::remove_file(&part_path);
            format!("Gagal menyimpan '{matched_name}': {err}")
        })?;
        make_executable(&target_path)?;
        extracted += 1;
    }

    Ok(extracted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::DeflateEncoder;
    use flate2::Compression;

    /// Membangun arsip ZIP valid minimal berisi entri Stored (method 0) dan Deflate (method 8)
    /// untuk memverifikasi ekstraktor ZIP murni Rust secara deterministik tanpa jaringan.
    fn build_test_zip(entries: &[(&str, &[u8], bool)]) -> Vec<u8> {
        let mut buf = Vec::new();
        let mut central = Vec::new();

        for &(name, data, deflate) in entries {
            let local_off = buf.len() as u32;
            let (method, payload): (u16, Vec<u8>) = if deflate {
                let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
                enc.write_all(data).expect("deflate write");
                (8, enc.finish().expect("deflate finish"))
            } else {
                (0, data.to_vec())
            };
            let crc = 0u32;
            let comp_len = payload.len() as u32;
            let uncomp_len = data.len() as u32;
            let name_bytes = name.as_bytes();

            // Local file header
            buf.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            buf.extend_from_slice(&20u16.to_le_bytes());
            buf.extend_from_slice(&0u16.to_le_bytes());
            buf.extend_from_slice(&method.to_le_bytes());
            buf.extend_from_slice(&0u16.to_le_bytes());
            buf.extend_from_slice(&0u16.to_le_bytes());
            buf.extend_from_slice(&crc.to_le_bytes());
            buf.extend_from_slice(&comp_len.to_le_bytes());
            buf.extend_from_slice(&uncomp_len.to_le_bytes());
            buf.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            buf.extend_from_slice(&0u16.to_le_bytes());
            buf.extend_from_slice(name_bytes);
            buf.extend_from_slice(&payload);

            // Central directory header
            central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&method.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&comp_len.to_le_bytes());
            central.extend_from_slice(&uncomp_len.to_le_bytes());
            central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&local_off.to_le_bytes());
            central.extend_from_slice(name_bytes);
        }

        let cd_off = buf.len() as u32;
        let cd_len = central.len() as u32;
        buf.extend_from_slice(&central);

        // End of central directory
        buf.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        buf.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        buf.extend_from_slice(&cd_len.to_le_bytes());
        buf.extend_from_slice(&cd_off.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf
    }

    #[test]
    fn pure_rust_zip_extractor_extracts_stored_and_deflated_ffmpeg_binaries() {
        let dir = std::env::temp_dir().join(format!("simpan_zip_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create test dir");

        let zip_path = dir.join("ffmpeg-test.zip");
        let ffmpeg_payload = b"MZ-FAKE-FFMPEG-BINARY-DEFLATED-CONTENT-0123456789".repeat(64);
        let ffprobe_payload = b"MZ-FAKE-FFPROBE-STORED-BINARY".to_vec();
        let zip_bytes = build_test_zip(&[
            ("ffmpeg-7.1/README.txt", b"ignored readme", false),
            ("ffmpeg-7.1/bin/ffmpeg.exe", &ffmpeg_payload, true),
            ("ffmpeg-7.1/bin/ffprobe.exe", &ffprobe_payload, false),
        ]);
        fs::write(&zip_path, zip_bytes).expect("write test zip");

        let count = extract_named_files_from_zip(&zip_path, &dir, &["ffmpeg.exe", "ffprobe.exe"])
            .expect("zip extract must succeed");
        assert_eq!(count, 2);
        assert_eq!(fs::read(dir.join("ffmpeg.exe")).unwrap(), ffmpeg_payload);
        assert_eq!(fs::read(dir.join("ffprobe.exe")).unwrap(), ffprobe_payload);
        assert!(!dir.join("README.txt").exists());

        let _ = fs::remove_dir_all(&dir);
    }
}
