import { type FormEvent, useEffect, useState } from "react";
import {
  androidGetCookiesConfigured,
  androidSaveCookiesText,
} from "../lib/androidBridge";
import { buildDiagnosticsReport } from "../lib/diagnostics";
import {
  DEFAULT_APP_SETTINGS,
  DEFAULT_OUTPUT_TEMPLATE,
  normalizeProxyUrlClient,
  normalizeRateLimitClient,
  validateFilenameTemplateClient,
  validateProxyUrlClient,
  validateRateLimitClient,
} from "../lib/settings";
import type {
  AppSettings,
  AudioQuality,
  DependencyHealthReport,
  YtDlpUpdateStatus,
} from "../types";
import { CloseIcon, CopyIcon, RefreshIcon } from "./Icons";

export interface SettingsModalProps {
  open: boolean;
  settings: AppSettings;
  activeTheme: "light" | "dark";
  isDesktopRuntime: boolean;
  isAndroid?: boolean;
  defaultExpandAdvanced?: boolean;
  dependencies: DependencyHealthReport | null;
  ytDlpStatus: YtDlpUpdateStatus | null;
  isUpdatingYtDlp?: boolean;
  onClose: () => void;
  onSave: (next: AppSettings) => Promise<void> | void;
  onReset: () => Promise<void> | void;
  onUpdateYtDlp: () => Promise<void> | void;
  onOpenInstallGuide: () => void;
  onCopiedDiagnostics: () => void;
}

const COOKIE_BROWSER_OPTIONS = [
  { label: "None (Public only)", value: "" },
  { label: "Google Chrome", value: "chrome" },
  { label: "Microsoft Edge", value: "edge" },
  { label: "Mozilla Firefox", value: "firefox" },
  { label: "Brave", value: "brave" },
  { label: "Opera", value: "opera" },
  { label: "Vivaldi", value: "vivaldi" },
  { label: "Safari", value: "safari" },
] as const;

const SPEED_LIMIT_PRESETS = [
  { label: "Unlimited (Full Speed)", value: "" },
  { label: "500 KB/s", value: "500K" },
  { label: "1 MB/s", value: "1M" },
  { label: "2 MB/s", value: "2M" },
  { label: "5 MB/s", value: "5M" },
  { label: "10 MB/s", value: "10M" },
  { label: "Custom...", value: "__custom__" },
] as const;

export function SettingsModal({
  open,
  settings,
  activeTheme,
  isDesktopRuntime,
  isAndroid = false,
  defaultExpandAdvanced = false,
  dependencies,
  ytDlpStatus,
  isUpdatingYtDlp = false,
  onClose,
  onSave,
  onReset,
  onUpdateYtDlp,
  onOpenInstallGuide,
  onCopiedDiagnostics,
}: SettingsModalProps) {
  const [draft, setDraft] = useState<AppSettings>(settings);
  const [customSpeedMode, setCustomSpeedMode] = useState(false);
  const [isSaving, setIsSaving] = useState(false);
  const [androidCookiesText, setAndroidCookiesText] = useState("");
  const [androidCookiesSaved, setAndroidCookiesSaved] = useState(false);
  const [androidCookiesFeedback, setAndroidCookiesFeedback] = useState<
    string | null
  >(null);

  useEffect(() => {
    if (!open) return;
    setDraft(settings);
    const normalized = normalizeRateLimitClient(settings.downloadRateLimit) ?? "";
    const isKnownPreset = SPEED_LIMIT_PRESETS.some(
      (p) => p.value !== "__custom__" && p.value === normalized,
    );
    setCustomSpeedMode(Boolean(normalized) && !isKnownPreset);
    if (isAndroid) {
      setAndroidCookiesSaved(androidGetCookiesConfigured());
      setAndroidCookiesText("");
      setAndroidCookiesFeedback(null);
    }
  }, [open, settings, isAndroid]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, onClose]);

  if (!open) return null;

  const filenameError = validateFilenameTemplateClient(draft.filenameTemplate);
  const rateLimitError = validateRateLimitClient(draft.downloadRateLimit);
  const proxyError = validateProxyUrlClient(draft.proxyUrl);
  const hasValidationErrors = Boolean(
    filenameError || rateLimitError || proxyError,
  );

  const normalizedRate = normalizeRateLimitClient(draft.downloadRateLimit) ?? "";
  const speedSelectValue = customSpeedMode
    ? "__custom__"
    : SPEED_LIMIT_PRESETS.some(
          (p) => p.value !== "__custom__" && p.value === normalizedRate,
        )
      ? normalizedRate
      : "__custom__";

  async function handleSubmit(event: FormEvent) {
    event.preventDefault();
    if (hasValidationErrors || isSaving) return;
    setIsSaving(true);
    try {
      await onSave({
        ...draft,
        filenameTemplate: draft.filenameTemplate.trim() || DEFAULT_OUTPUT_TEMPLATE,
        downloadRateLimit: normalizeRateLimitClient(draft.downloadRateLimit),
        proxyUrl: normalizeProxyUrlClient(draft.proxyUrl),
        cookiesFromBrowser: draft.cookiesFromBrowser?.trim() || null,
        cookiesFile: draft.cookiesFile?.trim() || null,
      });
      onClose();
    } finally {
      setIsSaving(false);
    }
  }

  async function handleCopyDiagnostics() {
    const report = buildDiagnosticsReport({
      isDesktopRuntime,
      settings: draft,
      dependencies,
      ytDlpStatus,
      activeTheme,
    });
    try {
      await navigator.clipboard.writeText(report);
      onCopiedDiagnostics();
    } catch {
      // Ignore if clipboard API is blocked in test/sandboxed environments.
    }
  }

  const ytDep = dependencies?.dependencies.find((d) => d.name === "yt-dlp");
  const ffmpegDep = dependencies?.dependencies.find((d) => d.name === "ffmpeg");

  return (
    <div
      className="modal-overlay"
      role="dialog"
      aria-modal="true"
      aria-label="Settings"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <form className="modal-card is-compact" onSubmit={(e) => void handleSubmit(e)}>
        <div className="modal-header">
          <h2 className="modal-title">Settings</h2>
          <button
            type="button"
            className="modal-close-btn"
            onClick={onClose}
            aria-label="Close settings"
          >
            <CloseIcon className="btn-icon-sm" />
          </button>
        </div>

        <div className="modal-body">
          {/* Speed limit */}
          <div className="field-group">
            <label className="field-label" htmlFor="settings-speed-limit">
              Single download speed limit
            </label>
            <select
              id="settings-speed-limit"
              className="field-select"
              value={speedSelectValue}
              onChange={(e) => {
                const val = e.target.value;
                if (val === "__custom__") {
                  setCustomSpeedMode(true);
                } else {
                  setCustomSpeedMode(false);
                  setDraft((prev) => ({
                    ...prev,
                    downloadRateLimit: val || null,
                  }));
                }
              }}
            >
              {SPEED_LIMIT_PRESETS.map((opt) => (
                <option key={opt.label} value={opt.value}>
                  {opt.label}
                </option>
              ))}
            </select>
            {customSpeedMode ? (
              <input
                type="text"
                className="field-input"
                placeholder="e.g. 2.5M or 800K"
                value={draft.downloadRateLimit ?? ""}
                onChange={(e) =>
                  setDraft((prev) => ({
                    ...prev,
                    downloadRateLimit: e.target.value || null,
                  }))
                }
              />
            ) : null}
            {rateLimitError ? (
              <span className="field-error">{rateLimitError}</span>
            ) : null}
          </div>

          {/* Parallel downloads & Audio quality */}
          <div className="field-row">
            <div className="field-group" style={{ flex: 1 }}>
              <label className="field-label" htmlFor="settings-concurrency">
                Parallel downloads
              </label>
              <select
                id="settings-concurrency"
                className="field-select"
                value={draft.maxConcurrentDownloads}
                onChange={(e) =>
                  setDraft((prev) => ({
                    ...prev,
                    maxConcurrentDownloads: Number(e.target.value),
                  }))
                }
              >
                {[1, 2, 3, 4, 5, 6].map((n) => (
                  <option key={n} value={n}>
                    {n} {n === 1 ? "download" : "downloads"}
                  </option>
                ))}
              </select>
            </div>

            <div className="field-group" style={{ flex: 1 }}>
              <label className="field-label" htmlFor="settings-audio-quality">
                Audio quality
              </label>
              <select
                id="settings-audio-quality"
                className="field-select"
                value={draft.defaultAudioQuality}
                onChange={(e) =>
                  setDraft((prev) => ({
                    ...prev,
                    defaultAudioQuality: e.target.value as AudioQuality,
                  }))
                }
              >
                <option value="best">Best (VBR 0)</option>
                <option value="kbps320">320 kbps</option>
                <option value="kbps192">192 kbps</option>
                <option value="kbps128">128 kbps</option>
              </select>
            </div>
          </div>

          {/* Theme */}
          <div className="field-group">
            <label className="field-label" htmlFor="settings-theme">
              Appearance
            </label>
            <select
              id="settings-theme"
              className="field-select"
              value={draft.theme ?? "dark"}
              onChange={(e) => {
                const val = e.target.value;
                setDraft((prev) => ({
                  ...prev,
                  theme: val === "light" ? "light" : "dark",
                }));
              }}
            >
              <option value="dark">Dark (AlurStudio Default)</option>
              <option value="light">Light</option>
            </select>
          </div>

          {/* Clean checkboxes */}
          <label className="checkbox-row">
            <input
              type="checkbox"
              checked={draft.clipboardWatcherEnabled}
              onChange={(e) =>
                setDraft((prev) => ({
                  ...prev,
                  clipboardWatcherEnabled: e.target.checked,
                }))
              }
            />
            <span>Auto-detect copied video links (clipboard watcher)</span>
          </label>

          <label className="checkbox-row">
            <input
              type="checkbox"
              checked={draft.embedMetadata && draft.embedThumbnail}
              onChange={(e) =>
                setDraft((prev) => ({
                  ...prev,
                  embedMetadata: e.target.checked,
                  embedThumbnail: e.target.checked,
                }))
              }
            />
            <span>Embed title metadata &amp; cover thumbnail in MP3/M4A</span>
          </label>

          {/* Advanced collapsible */}
          <details
            className="settings-advanced-details"
            open={defaultExpandAdvanced || undefined}
          >
            <summary>Advanced, Cookies, Proxy &amp; Dependencies</summary>
            <div className="settings-advanced-content">
              {!isAndroid ? (
                <>
                  <div className="field-group">
                    <label
                      className="field-label"
                      htmlFor="settings-cookies-browser"
                    >
                      Session cookies (optional — helps Instagram &amp; Facebook)
                    </label>
                    <select
                      id="settings-cookies-browser"
                      className="field-select"
                      value={draft.cookiesFromBrowser ?? ""}
                      onChange={(e) =>
                        setDraft((prev) => ({
                          ...prev,
                          cookiesFromBrowser: e.target.value || null,
                        }))
                      }
                    >
                      {COOKIE_BROWSER_OPTIONS.map((opt) => (
                        <option key={opt.label} value={opt.value}>
                          {opt.label}
                        </option>
                      ))}
                    </select>
                    <span className="field-hint">
                      Reads local cookies directly from your browser when a
                      platform enforces a login wall on public Reels or posts.
                    </span>
                  </div>

                  <div className="field-group">
                    <label
                      className="field-label"
                      htmlFor="settings-cookies-file"
                    >
                      Cookies file path (optional Netscape cookies.txt)
                    </label>
                    <input
                      id="settings-cookies-file"
                      type="text"
                      className="field-input"
                      placeholder="C:\path\to\cookies.txt (overrides browser selector)"
                      value={draft.cookiesFile ?? ""}
                      onChange={(e) =>
                        setDraft((prev) => ({
                          ...prev,
                          cookiesFile: e.target.value || null,
                        }))
                      }
                    />
                  </div>
                </>
              ) : (
                <div className="field-group">
                  <label
                    className="field-label"
                    htmlFor="settings-android-cookies"
                  >
                    Optional cookies.txt (for Instagram &amp; Facebook login
                    walls) —{" "}
                    <strong>
                      {androidCookiesSaved ? "Active" : "Not configured"}
                    </strong>
                  </label>
                  <textarea
                    id="settings-android-cookies"
                    className="field-textarea cookies-textarea"
                    rows={3}
                    placeholder="# Netscape HTTP Cookie File&#10;Paste exported cookies.txt here (stored privately on device)..."
                    value={androidCookiesText}
                    onChange={(e) => setAndroidCookiesText(e.target.value)}
                  />
                  <div className="field-row">
                    <button
                      type="button"
                      className="btn-ghost-sm"
                      disabled={!androidCookiesText.trim()}
                      onClick={() => {
                        const ok = androidSaveCookiesText(androidCookiesText);
                        if (ok) {
                          setAndroidCookiesSaved(true);
                          setAndroidCookiesText("");
                          setAndroidCookiesFeedback(
                            "Cookies saved locally on device.",
                          );
                        } else {
                          setAndroidCookiesFeedback(
                            "Failed to save cookies.txt.",
                          );
                        }
                      }}
                    >
                      Save cookies
                    </button>
                    {androidCookiesSaved ? (
                      <button
                        type="button"
                        className="btn-ghost-sm"
                        onClick={() => {
                          androidSaveCookiesText("");
                          setAndroidCookiesSaved(false);
                          setAndroidCookiesFeedback("Cookies cleared.");
                        }}
                      >
                        Clear cookies
                      </button>
                    ) : null}
                  </div>
                  {androidCookiesFeedback ? (
                    <span className="field-hint">{androidCookiesFeedback}</span>
                  ) : null}
                </div>
              )}

              <div className="field-group">
                <label className="field-label" htmlFor="settings-template">
                  Filename template
                </label>
                <input
                  id="settings-template"
                  type="text"
                  className="field-input"
                  value={draft.filenameTemplate}
                  placeholder={DEFAULT_OUTPUT_TEMPLATE}
                  onChange={(e) =>
                    setDraft((prev) => ({
                      ...prev,
                      filenameTemplate: e.target.value,
                    }))
                  }
                />
                {filenameError ? (
                  <span className="field-error">{filenameError}</span>
                ) : null}
              </div>

              <div className="field-group">
                <label className="field-label" htmlFor="settings-proxy">
                  Proxy URL (optional)
                </label>
                <input
                  id="settings-proxy"
                  type="text"
                  className="field-input"
                  placeholder="http://127.0.0.1:8080 or socks5://127.0.0.1:1080"
                  value={draft.proxyUrl ?? ""}
                  onChange={(e) =>
                    setDraft((prev) => ({
                      ...prev,
                      proxyUrl: e.target.value || null,
                    }))
                  }
                />
                {proxyError ? (
                  <span className="field-error">{proxyError}</span>
                ) : null}
              </div>

              <div className="dep-status-box">
                <div className="field-row">
                  <span>
                    <strong>yt-dlp:</strong>{" "}
                    {ytDep?.installed
                      ? `v${ytDlpStatus?.currentVersion ?? ytDep.version ?? "installed"}`
                      : isDesktopRuntime
                        ? "Not found"
                        : "Browser preview"}
                  </span>
                  <button
                    type="button"
                    className="btn-ghost-sm"
                    disabled={isUpdatingYtDlp || !isDesktopRuntime}
                    onClick={() => void onUpdateYtDlp()}
                  >
                    <RefreshIcon
                      className={`btn-icon-sm${isUpdatingYtDlp ? " is-spinning" : ""}`}
                    />
                    <span>{isUpdatingYtDlp ? "Updating..." : "Update"}</span>
                  </button>
                </div>
                <div className="field-row">
                  <span>
                    <strong>FFmpeg:</strong>{" "}
                    {ffmpegDep?.installed
                      ? `v${ffmpegDep.version ?? "installed"}`
                      : isDesktopRuntime
                        ? "Not found"
                        : "Browser preview"}
                  </span>
                  <button
                    type="button"
                    className="btn-ghost-sm"
                    onClick={onOpenInstallGuide}
                  >
                    Install guide
                  </button>
                </div>
              </div>

              <div>
                <button
                  type="button"
                  className="btn-secondary"
                  onClick={() => void handleCopyDiagnostics()}
                >
                  <CopyIcon className="btn-icon-sm" />
                  <span>Copy diagnostics</span>
                </button>
              </div>
            </div>
          </details>
        </div>

        <div className="modal-footer">
          <button
            type="button"
            className="btn-ghost-sm"
            style={{ marginRight: "auto" }}
            onClick={() => {
              setDraft(DEFAULT_APP_SETTINGS);
              setCustomSpeedMode(false);
              void onReset();
            }}
          >
            Reset defaults
          </button>
          <button type="button" className="btn-secondary" onClick={onClose}>
            Cancel
          </button>
          <button
            type="submit"
            className="btn-primary"
            disabled={hasValidationErrors || isSaving}
          >
            {isSaving ? "Saving..." : "Save"}
          </button>
        </div>
      </form>
    </div>
  );
}
