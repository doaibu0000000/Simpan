import type { ThemeMode } from "../hooks";
import { MoonIcon, SunIcon } from "./Icons";

export interface ThemeToggleProps {
  theme: ThemeMode;
  onToggle: () => void;
}

export function ThemeToggle({ theme, onToggle }: ThemeToggleProps) {
  const isDark = theme === "dark";
  const nextLabel = isDark ? "Ganti ke tema terang" : "Ganti ke tema gelap";

  return (
    <button
      type="button"
      className="theme-toggle-btn"
      onClick={onToggle}
      aria-label={nextLabel}
      aria-pressed={!isDark}
      title={nextLabel}
    >
      <span className="theme-toggle-icon-wrap" aria-hidden="true">
        {isDark ? (
          <SunIcon className="theme-toggle-icon" />
        ) : (
          <MoonIcon className="theme-toggle-icon" />
        )}
      </span>
      <span className="theme-toggle-label">{isDark ? "Terang" : "Gelap"}</span>
    </button>
  );
}
