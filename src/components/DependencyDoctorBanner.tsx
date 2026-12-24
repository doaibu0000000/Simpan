import { useCallback, useEffect, useState } from "react";
import { useToast } from "../hooks";
import {
  checkDependencies,
  checkYtDlpUpdateStatus,
  runYtDlpUpdate,
} from "../lib/tauri";
import type {
  DependencyHealthReport,
  YtDlpUpdateActionResult,
  YtDlpUpdateStatus,
} from "../types";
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

const BROWSER_PREVIEW_YTDLP_STATUS: YtDlpUpdateStatus = {
  installed: true,
  currentVersion: "2026.07.01",
  binaryPath: "~/.local/bin/yt-dlp (Preview)",
  freshness: "outdated",
  ageDays: 176,
  isOutdated: true,
  needsAttention: true,
  installMethod: "standalone",
  canSelfUpdate: true,
  recommendedCommand: "yt-dlp -U",
  summaryMessage:
    "Simulasi pratinjau: yt-dlp v2026.07.01 berusia ~176 hari. Jalankan pembaruan agar dukungan 7 platform tetap lancar.",
  platformOs: "linux",
};

export function DependencyDoctorBanner({
  isDesktopRuntime,
}: DependencyDoctorBannerProps) {
  const { pushToast } = useToast();
  const [report, setReport] = useState<DependencyHealthReport | null>(null);
  const [updateStatus, setUpdateStatus] = useState<YtDlpUpdateStatus | null>(
    () => (isDesktopRuntime ? null : BROWSER_PREVIEW_YTDLP_STATUS),
  );
  const [checking, setChecking] = useState<boolean>(isDesktopRuntime);
  const [updatingYtDlp, setUpdatingYtDlp] = useState<boolean>(false);
  const [updateResult, setUpdateResult] =
    useState<YtDlpUpdateActionResult | null>(null);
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
      const [depResult, ytStatus] = await Promise.all([
        checkDependencies(),
        checkYtDlpUpdateStatus().catch(() => null),
      ]);
      setReport(depResult);
      if (ytStatus) {
        setUpdateStatus(ytStatus);
      }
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

  const handleRunYtDlpUpdate = useCallback(async () => {
    if (updatingYtDlp) return;

    if (!isDesktopRuntime) {
      setUpdatingYtDlp(true);
      window.setTimeout(() => {
        const simulated: YtDlpUpdateActionResult = {
          ok: true,
          outcome: "updated",
          previousVersion: updateStatus?.currentVersion ?? "2026.07.01",
          newVersion: "2026.12.24",
          recommendedCommand: "yt-dlp -U",
          message:
            "Simulasi Preview Browser: yt-dlp berhasil diperbarui ke v2026.12.24.",
          rawOutput:
            "Updating to stable@2026.12.24 from yt-dlp/yt-dlp... Updated yt-dlp to stable@2026.12.24",
        };
        setUpdateResult(simulated);
        setUpdateStatus({
          ...BROWSER_PREVIEW_YTDLP_STATUS,
          currentVersion: "2026.12.24",
          freshness: "current",
          ageDays: 0,
          isOutdated: false,
          needsAttention: false,
          summaryMessage:
            "Simulasi pratinjau: yt-dlp v2026.12.24 tergolong baru (~0 hari) dan siap digunakan.",
        });
        setUpdatingYtDlp(false);
        pushToast({
          tone: "success",
          title: "Pembaruan yt-dlp (Preview)",
          message: simulated.message,
          durationMs: 4200,
        });
      }, 450);
      return;
    }

    setUpdatingYtDlp(true);
    setUpdateResult(null);
    try {
      const result = await runYtDlpUpdate();
      setUpdateResult(result);

      if (result.ok) {
        pushToast({
          tone: "success",
          title:
            result.outcome === "updated"
              ? "yt-dlp Berhasil Diperbarui"
              : "yt-dlp Sudah Terbaru",
          message: result.message,
          durationMs: 4800,
        });
        await runCheck();
      } else if (result.outcome === "managed_externally") {
        pushToast({
          tone: "warning",
          title: "Perbarui via Package Manager",
          message: result.message,
          durationMs: 6500,
        });
        setModalOpen(true);
      } else {
        pushToast({
          tone: "error",
          title: "Pembaruan yt-dlp Gagal",
          message: result.message,
          durationMs: 6000,
        });
      }
    } catch (err) {
      const message =
        err instanceof Error
          ? err.message
          : "Gagal menjalankan pembaruan yt-dlp.";
      setUpdateResult({
        ok: false,
        outcome: "failed",
        previousVersion: updateStatus?.currentVersion ?? null,
        newVersion: updateStatus?.currentVersion ?? null,
        recommendedCommand: updateStatus?.recommendedCommand ?? "yt-dlp -U",
        message,
        rawOutput: null,
      });
      pushToast({
        tone: "error",
        title: "Pembaruan yt-dlp Gagal",
        message,
        durationMs: 5500,
      });
    } finally {
      setUpdatingYtDlp(false);
    }
  }, [
    isDesktopRuntime,
    pushToast,
    runCheck,
    updateStatus?.currentVersion,
    updateStatus?.recommendedCommand,
    updatingYtDlp,
  ]);

  function renderBannerBody() {
    if (!isDesktopRuntime) {
      return (
        <div className="dep-banner is-info" role="status">
          <div className="dep-banner-left">
            <TerminalIcon className="dep-banner-icon" />
            <div className="dep-banner-copy">
              <strong>Dependency Doctor (Mode Preview Browser)</strong>
              <span>
                Pemeriksaan otomatis <code>yt-dlp</code>, versi terbaru, &amp;{" "}
                <code>ffmpeg</code> aktif saat aplikasi dijalankan di desktop
                Tauri.
              </span>
            </div>
          </div>
          <div className="dep-banner-actions">
            <button
              type="button"
              className="secondary-btn dep-action-btn"
              onClick={() => setModalOpen(true)}
            >
              Panduan &amp; Pembaruan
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
                Mengecek ketersediaan <code>yt-dlp</code> dan{" "}
                <code>ffmpeg</code> di sistem Anda.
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
              <RefreshIcon
                className={`btn-icon-sm${checking ? " is-spinning" : ""}`}
              />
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
      const ytdlpNeedsUpdate = Boolean(updateStatus?.needsAttention);
      const ytdlpOutdated = Boolean(updateStatus?.isOutdated);

      if (dismissedReady && !ytdlpOutdated) return null;

      return (
        <div
          className={`dep-banner ${ytdlpOutdated ? "is-warning" : "is-ready"}`}
          role={ytdlpOutdated ? "alert" : "status"}
        >
          <div className="dep-banner-left">
            {ytdlpOutdated ? (
              <AlertTriangleIcon className="dep-banner-icon" />
            ) : (
              <CheckCircleIcon className="dep-banner-icon" />
            )}
            <div className="dep-banner-copy">
              <strong>
                {ytdlpOutdated
                  ? "yt-dlp Sudah Usang — Disarankan Perbarui"
                  : "Engine Siap Digunakan"}
              </strong>
              <div className="dep-chip-group">
                {report.dependencies.map((dep) => (
                  <span key={dep.name} className="dep-pill is-ready">
                    {dep.name}
                    {dep.version ? ` ${dep.version}` : ""}
                  </span>
                ))}
                {ytdlpNeedsUpdate && updateStatus?.ageDays != null ? (
                  <span
                    className={`dep-pill ${ytdlpOutdated ? "is-missing" : "is-aging"}`}
                  >
                    {ytdlpOutdated ? "Usang" : "Cukup Lama"} (~
                    {updateStatus.ageDays} hari)
                  </span>
                ) : null}
              </div>
              {ytdlpOutdated && updateStatus ? (
                <span className="dep-banner-subnote">
                  {updateStatus.summaryMessage}
                </span>
              ) : null}
            </div>
          </div>
          <div className="dep-banner-actions">
            {ytdlpNeedsUpdate ? (
              <button
                type="button"
                className="primary-btn dep-action-btn inline-btn"
                onClick={() => void handleRunYtDlpUpdate()}
                disabled={updatingYtDlp || checking}
              >
                <RefreshIcon
                  className={`btn-icon-sm${updatingYtDlp ? " is-spinning" : ""}`}
                />
                {updatingYtDlp ? "Memperbarui..." : "Perbarui yt-dlp"}
              </button>
            ) : null}
            <button
              type="button"
              className="secondary-btn dep-action-btn inline-btn"
              onClick={() => setModalOpen(true)}
            >
              Bantuan Update
            </button>
            <button
              type="button"
              className="secondary-btn dep-action-btn inline-btn"
              onClick={() => void runCheck()}
              disabled={checking || updatingYtDlp}
            >
              <RefreshIcon
                className={`btn-icon-sm${checking ? " is-spinning" : ""}`}
              />
              {checking ? "Memeriksa..." : "Periksa Ulang"}
            </button>
            {!ytdlpOutdated ? (
              <button
                type="button"
                className="icon-btn"
                onClick={() => setDismissedReady(true)}
                aria-label="Sembunyikan banner status siap"
                title="Sembunyikan"
              >
                <CloseIcon className="btn-icon-sm" />
              </button>
            ) : null}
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
              Dependensi belum lengkap ({report.missing.join(" & ")} belum
              terpasang)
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
            <RefreshIcon
              className={`btn-icon-sm${checking ? " is-spinning" : ""}`}
            />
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
        updateStatus={updateStatus}
        updatingYtDlp={updatingYtDlp}
        updateResult={updateResult}
        checking={checking}
        isDesktopRuntime={isDesktopRuntime}
        onClose={() => setModalOpen(false)}
        onRecheck={() => void runCheck()}
        onRunYtDlpUpdate={() => void handleRunYtDlpUpdate()}
      />
    </>
  );
}
