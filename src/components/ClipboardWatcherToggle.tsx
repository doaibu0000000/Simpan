import type { ClipboardPermissionState } from "../hooks";
import { ClipboardIcon } from "./Icons";

export interface ClipboardWatcherToggleProps {
  enabled: boolean;
  permissionState: ClipboardPermissionState;
  busy?: boolean;
  onToggle: () => void;
}

export function ClipboardWatcherToggle({
  enabled,
  permissionState,
  busy = false,
  onToggle,
}: ClipboardWatcherToggleProps) {
  const isBlocked =
    enabled &&
    (permissionState === "denied" || permissionState === "unsupported");

  const statusLabel = isBlocked
    ? "Izin Ditolak"
    : enabled
      ? "Aktif"
      : "Mati";

  const tooltip = isBlocked
    ? "Detektor Clipboard aktif, tetapi izin baca clipboard dibatasi browser/sistem. Klik untuk mematikan."
    : enabled
      ? "Detektor tautan clipboard aktif (hanya memeriksa 7 platform publik saat jendela fokus). Klik untuk mematikan."
      : "Aktifkan detektor tautan clipboard (opt-in, mati secara default demi privasi).";

  return (
    <button
      type="button"
      className={`header-clipboard-btn${enabled ? " is-active" : ""}${isBlocked ? " is-warning" : ""}`}
      onClick={onToggle}
      disabled={busy}
      aria-pressed={enabled}
      aria-label={`Detektor tautan clipboard: ${statusLabel}. Klik untuk ${enabled ? "mematikan" : "mengaktifkan"}.`}
      title={tooltip}
    >
      <span className="header-clipboard-icon-wrap" aria-hidden="true">
        <ClipboardIcon className="theme-toggle-icon" />
        <span
          className={`header-clipboard-dot${enabled ? " is-on" : ""}${isBlocked ? " is-warn" : ""}`}
        />
      </span>
      <span className="header-clipboard-label">
        Clipboard: <strong>{statusLabel}</strong>
      </span>
    </button>
  );
}
