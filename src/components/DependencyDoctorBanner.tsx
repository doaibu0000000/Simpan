import { useCallback, useEffect, useState } from "react";
import { checkDependencies } from "../lib/tauri";
import type { DependencyHealthReport } from "../types";
import { DependencyInstallModal } from "./DependencyInstallModal";
import {
  AlertTriangleIcon,
  CheckCircleIcon,
  CloseIcon,
  RefreshIcon,
  TerminalIcon,
} from "./Icons";

export interface DependencyDoctorBannerProps {
  isDesktopRuntime: boolean;
}

export function DependencyDoctorBanner({
  isDesktopRuntime,
}: DependencyDoctorBannerProps) {
  const [report, setReport] = useState<DependencyHealthReport | null>(null);
  const [checking, setChecking] = useState<boolean>(isDesktopRuntime);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [modalOpen, setModalOpen] = useState<boolean>(false);
  const [dismissedReady, setDismissedReady] = useState<boolean>(false);

  const runCheck = useCallback(async () => {
    if (!isDesktopRuntime) {
      setChecking(false);
      return;
    }

    setChecking(true);
    setErrorMessage(null);
    try {
      const result = await checkDependencies();
      setReport(result);
    } catch (err) {
      setErrorMessage(
        err instanceof Error
          ? err.message
          : "Gagal memeriksa status yt-dlp dan FFmpeg.",
      );
    } finally {
      setChecking(false);
    }
  }, [isDesktopRuntime]);

  useEffect(() => {
    void runCheck();
  }, [runCheck]);

  function renderBannerBody() {
    if (!isDesktopRuntime) {
      return (
        <div className="dep-banner is-info" role="status">
          <div className="dep-banner-left">
            <TerminalIcon className="dep-banner-icon" />
            <div className="dep-banner-copy">
              <strong>Dependency Doctor (Mode Preview Browser)</strong>
              <span>
                Pemeriksaan otomatis <code>yt-dlp</code> &amp; <code>ffmpeg</code> aktif
                saat aplikasi dijalankan di desktop Tauri.
              </span>
            </div>
          </div>
          <div className="dep-banner-actions">
            <button
              type="button"
              className="secondary-btn dep-action-btn"
              onClick={() => setModalOpen(true)}
            >
              Panduan Instalasi
            </button>
          </div>
        </div>
      );
    }

    if (checking && !report) {
      return (
        <div className="dep-banner is-info" role="status" aria-live="polite">
          <div className="dep-banner-left">
            <RefreshIcon className="dep-banner-icon is-spinning" />
            <div className="dep-banner-copy">
              <strong>Memeriksa dependensi lokal...</strong>
              <span>
                Mengecek ketersediaan <code>yt-dlp</code> dan <code>ffmpeg</code> di
                sistem Anda.
              </span>
            </div>
          </div>
        </div>
      );
    }

    if (errorMessage) {
      return (
        <div className="dep-banner is-warning" role="alert">
          <div className="dep-banner-left">
            <AlertTriangleIcon className="dep-banner-icon" />
            <div className="dep-banner-copy">
              <strong>Gagal memeriksa dependensi</strong>
              <span>{errorMessage}</span>
            </div>
          </div>
          <div className="dep-banner-actions">
            <button
              type="button"
              className="secondary-btn dep-action-btn inline-btn"
              onClick={() => void runCheck()}
              disabled={checking}
            >
              <RefreshIcon className={`btn-icon-sm${checking ? " is-spinning" : ""}`} />
              Coba Lagi
            </button>
            <button
              type="button"
              className="primary-btn dep-action-btn"
              onClick={() => setModalOpen(true)}
            >
              Panduan Instalasi
            </button>
          </div>
        </div>
      );
    }

    if (!report) return null;

    if (report.allReady) {
      if (dismissedReady) return null;

      return (
        <div className="dep-banner is-ready" role="status">
          <div className="dep-banner-left">
            <CheckCircleIcon className="dep-banner-icon" />
            <div className="dep-banner-copy">
              <strong>Engine Siap Digunakan</strong>
              <div className="dep-chip-group">
                {report.dependencies.map((dep) => (
                  <span key={dep.name} className="dep-pill is-ready">
                    {dep.name}
                    {dep.version ? ` ${dep.version}` : ""}
                  </span>
                ))}
              </div>
            </div>
          </div>
          <div className="dep-banner-actions">
            <button
              type="button"
              className="secondary-btn dep-action-btn inline-btn"
              onClick={() => void runCheck()}
              disabled={checking}
            >
              <RefreshIcon className={`btn-icon-sm${checking ? " is-spinning" : ""}`} />
              {checking ? "Memeriksa..." : "Periksa Ulang"}
            </button>
            <button
              type="button"
              className="icon-btn"
              onClick={() => setDismissedReady(true)}
              aria-label="Sembunyikan banner status siap"
              title="Sembunyikan"
            >
              <CloseIcon className="btn-icon-sm" />
            </button>
          </div>
        </div>
      );
    }

    return (
      <div className="dep-banner is-warning" role="alert">
        <div className="dep-banner-left">
          <AlertTriangleIcon className="dep-banner-icon" />
          <div className="dep-banner-copy">
            <strong>
              Dependensi belum lengkap ({report.missing.join(" & ")} belum terpasang)
            </strong>
            <div className="dep-chip-group">
              {report.dependencies.map((dep) => (
                <span
                  key={dep.name}
                  className={`dep-pill ${dep.installed ? "is-ready" : "is-missing"}`}
                >
                  {dep.name}:{" "}
                  {dep.installed ? dep.version ?? "Siap" : "Belum ditemukan"}
                </span>
              ))}
            </div>
          </div>
        </div>
        <div className="dep-banner-actions">
          <button
            type="button"
            className="secondary-btn dep-action-btn inline-btn"
            onClick={() => void runCheck()}
            disabled={checking}
          >
            <RefreshIcon className={`btn-icon-sm${checking ? " is-spinning" : ""}`} />
            {checking ? "Memeriksa..." : "Periksa Ulang"}
          </button>
          <button
            type="button"
            className="primary-btn dep-action-btn"
            onClick={() => setModalOpen(true)}
          >
            Panduan Instalasi
          </button>
        </div>
      </div>
    );
  }

  return (
    <>
      {renderBannerBody()}
      <DependencyInstallModal
        open={modalOpen}
        report={report}
        checking={checking}
        isDesktopRuntime={isDesktopRuntime}
        onClose={() => setModalOpen(false)}
        onRecheck={() => void runCheck()}
      />
    </>
  );
}
