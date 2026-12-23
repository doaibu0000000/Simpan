import { useId } from "react";
import type { MediaFetchErrorCode, MediaFetchErrorPayload } from "../types";
import { AlertTriangleIcon, CloseIcon, RefreshIcon } from "./Icons";

type ErrorTone = "danger" | "warning";

export interface ErrorPresentation {
  tone: ErrorTone;
  badge: string;
  title: string;
  suggestion: string;
}

const ERROR_PRESENTATIONS: Record<MediaFetchErrorCode, ErrorPresentation> = {
  drm_protected: {
    tone: "warning",
    badge: "Non-DRM Scope",
    title: "Konten Dilindungi DRM",
    suggestion:
      "Simpan hanya mendukung konten publik non-DRM dan tidak menyediakan bypass proteksi DRM (Widevine, PlayReady, atau FairPlay).",
  },
  private_or_auth_required: {
    tone: "warning",
    badge: "Konten Publik Saja",
    title: "Konten Privat atau Memerlukan Login",
    suggestion:
      "Pastikan tautan mengarah ke video/postingan publik yang dapat diakses tanpa login, keanggotaan khusus, atau paywall.",
  },
  yt_dlp_not_found: {
    tone: "danger",
    badge: "Dependensi Kurang",
    title: "Binary yt-dlp Belum Terpasang",
    suggestion:
      "Buka banner Dependency Doctor di bagian atas layar untuk melihat panduan pemasangan yt-dlp & FFmpeg sesuai sistem operasi Anda.",
  },
  ffmpeg_not_found: {
    tone: "danger",
    badge: "Dependensi Kurang",
    title: "Binary FFmpeg Belum Terpasang",
    suggestion:
      "FFmpeg diperlukan untuk ekstraksi audio MP3/M4A, embed cover thumbnail, dan muxing video HD. Buka Dependency Doctor untuk panduan pemasangan.",
  },
  geo_restricted: {
    tone: "warning",
    badge: "Geo-Restricted",
    title: "Konten Dibatasi Wilayah",
    suggestion:
      "Platform sumber membatasi akses video ini berdasarkan wilayah geografis, sehingga metadata tidak dapat diambil secara publik.",
  },
  media_unavailable: {
    tone: "danger",
    badge: "Tidak Tersedia",
    title: "Media Tidak Ditemukan atau Sudah Dihapus",
    suggestion:
      "Video mungkin telah dihapus, diubah menjadi privat, atau tautan tidak lagi aktif. Coba periksa kembali tautan pada platform aslinya.",
  },
  rate_limited: {
    tone: "warning",
    badge: "Batas Sementara",
    title: "Permintaan Dibatasi Sementara (HTTP 429)",
    suggestion:
      "Platform sumber sedang membatasi permintaan dari jaringan Anda. Tunggu beberapa saat lalu klik Coba Lagi.",
  },
  timed_out: {
    tone: "warning",
    badge: "Timeout",
    title: "Waktu Pemeriksaan Media Habis",
    suggestion:
      "Respons dari platform terlalu lambat atau koneksi terputus sementara. Periksa koneksi internet Anda lalu klik Coba Lagi.",
  },
  invalid_or_unsupported_url: {
    tone: "danger",
    badge: "URL Tidak Didukung",
    title: "Tautan Tidak Valid atau Belum Didukung",
    suggestion:
      "Pastikan tautan berasal dari 7 platform publik Simpan (TikTok, YouTube, Instagram, Facebook, X, Pinterest, atau Threads).",
  },
  invalid_metadata_json: {
    tone: "danger",
    badge: "Metadata Error",
    title: "Metadata Media Tidak Dapat Dibaca",
    suggestion:
      "Respons dari yt-dlp tidak sesuai format yang diharapkan. Pastikan versi yt-dlp Anda terbaru lalu coba lagi.",
  },
  process_failed: {
    tone: "danger",
    badge: "Gagal Memproses",
    title: "Gagal Memeriksa Informasi Media",
    suggestion:
      "Terjadi kendala saat menjalankan yt-dlp di latar belakang. Periksa koneksi internet Anda atau tekan Coba Lagi.",
  },
};

export interface InspectErrorAlertProps {
  error: MediaFetchErrorPayload;
  /** URL ternormalisasi terakhir yang diperiksa (opsional, ditampilkan sebagai konteks). */
  url?: string | null;
  /** Dipanggil saat pengguna menekan "Coba Lagi" (hanya muncul bila `error.isRetryable === true`). */
  onRetry?: () => void;
  /** Dipanggil saat pengguna menutup alert error. */
  onDismiss?: () => void;
  disabled?: boolean;
}

export function getErrorPresentation(code: MediaFetchErrorCode): ErrorPresentation {
  return ERROR_PRESENTATIONS[code] ?? ERROR_PRESENTATIONS.process_failed;
}

export function InspectErrorAlert({
  error,
  url,
  onRetry,
  onDismiss,
  disabled = false,
}: InspectErrorAlertProps) {
  const titleId = useId();
  const presentation = getErrorPresentation(error.code);
  const showRetry = Boolean(error.isRetryable && onRetry);

  return (
    <section
      className={`card inspect-error-alert is-${presentation.tone}`}
      role="alert"
      aria-live="assertive"
      aria-labelledby={titleId}
      data-error-code={error.code}
    >
      <div className="inspect-error-main">
        <div className="inspect-error-icon-wrap" aria-hidden="true">
          <AlertTriangleIcon className="inspect-error-icon" />
        </div>

        <div className="inspect-error-body">
          <div className="inspect-error-header-row">
            <h3 id={titleId} className="inspect-error-title">
              {presentation.title}
            </h3>
            <span className={`inspect-error-badge is-${presentation.tone}`}>
              {presentation.badge}
            </span>
          </div>

          <p className="inspect-error-message">{error.message}</p>
          <p className="inspect-error-suggestion">{presentation.suggestion}</p>

          {url ? (
            <div className="inspect-error-url-row">
              <span className="inspect-error-url-label">Tautan:</span>
              <code className="inspect-error-url-code" title={url}>
                {url}
              </code>
            </div>
          ) : null}
        </div>
      </div>

      <div className="inspect-error-actions">
        {showRetry ? (
          <button
            type="button"
            className="primary-btn inline-btn inspect-error-btn"
            onClick={onRetry}
            disabled={disabled}
          >
            <RefreshIcon className="btn-icon-sm" />
            <span>Coba Lagi</span>
          </button>
        ) : null}

        {onDismiss ? (
          <button
            type="button"
            className="secondary-btn inline-btn inspect-error-btn"
            onClick={onDismiss}
            disabled={disabled}
          >
            <CloseIcon className="btn-icon-sm" />
            <span>Tutup</span>
          </button>
        ) : null}
      </div>
    </section>
  );
}
