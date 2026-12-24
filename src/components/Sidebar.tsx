import { type KeyboardEvent as ReactKeyboardEvent, useMemo } from "react";
import { getPrimaryModifierLabel } from "../hooks";
import { KeyboardIcon, SimpanLogoIcon, TabIcon } from "./Icons";
import { APP_NAV_TABS, type AppTabId } from "./navigation";

export interface SidebarProps {
  activeTab: AppTabId;
  onSelectTab: (tab: AppTabId) => void;
  isDesktopRuntime: boolean;
  queueCount?: number;
  /** Membuka modal ringkasan pintasan keyboard (`?`). */
  onOpenShortcutsModal?: () => void;
}

export function Sidebar({
  activeTab,
  onSelectTab,
  isDesktopRuntime,
  queueCount = 0,
  onOpenShortcutsModal,
}: SidebarProps) {
  const modKey = useMemo(() => getPrimaryModifierLabel(), []);

  function handleTabKeyDown(
    event: ReactKeyboardEvent<HTMLButtonElement>,
    index: number,
  ) {
    let nextIndex: number | null = null;
    if (event.key === "ArrowDown" || event.key === "ArrowRight") {
      nextIndex = (index + 1) % APP_NAV_TABS.length;
    } else if (event.key === "ArrowUp" || event.key === "ArrowLeft") {
      nextIndex = (index - 1 + APP_NAV_TABS.length) % APP_NAV_TABS.length;
    } else if (event.key === "Home") {
      nextIndex = 0;
    } else if (event.key === "End") {
      nextIndex = APP_NAV_TABS.length - 1;
    }

    if (nextIndex === null) return;
    event.preventDefault();
    const targetTab = APP_NAV_TABS[nextIndex];
    onSelectTab(targetTab.id);

    const nav = event.currentTarget.closest('[role="tablist"]');
    const tabs = nav?.querySelectorAll<HTMLButtonElement>('[role="tab"]');
    tabs?.[nextIndex]?.focus();
  }

  return (
    <aside className="sidebar" aria-label="Navigasi utama Simpan">
      <div className="sidebar-brand">
        <div className="brand-mark" aria-hidden="true">
          <SimpanLogoIcon className="brand-mark-icon" />
        </div>
        <div className="brand-text">
          <div className="brand-title-row">
            <span className="brand-name">Simpan</span>
            <span className="version-pill">v1.0</span>
          </div>
          <span className="brand-tagline">Public Media Downloader</span>
        </div>
      </div>

      <nav
        className="sidebar-nav"
        role="tablist"
        aria-label="Menu utama"
        aria-orientation="vertical"
      >
        {APP_NAV_TABS.map((tab, index) => {
          const isActive = tab.id === activeTab;
          const showBadge = tab.id === "queue" && queueCount > 0;
          const shortcutNumber = index + 1;

          return (
            <button
              key={tab.id}
              type="button"
              role="tab"
              id={`nav-tab-${tab.id}`}
              tabIndex={isActive ? 0 : -1}
              aria-selected={isActive}
              aria-controls={`tab-panel-${tab.id}`}
              aria-keyshortcuts={`Control+${shortcutNumber} Meta+${shortcutNumber}`}
              title={`${tab.label} (${modKey}+${shortcutNumber})`}
              className={`nav-item${isActive ? " is-active" : ""}`}
              onClick={() => onSelectTab(tab.id)}
              onKeyDown={(event) => handleTabKeyDown(event, index)}
            >
              <TabIcon tabId={tab.id} className="nav-item-icon" />
              <span className="nav-item-label">{tab.label}</span>
              <span className="nav-item-trailing">
                {showBadge && (
                  <span
                    className="nav-badge"
                    aria-label={`${queueCount} item antrean`}
                  >
                    {queueCount}
                  </span>
                )}
                <kbd className="nav-shortcut-hint" aria-hidden="true">
                  {modKey}+{shortcutNumber}
                </kbd>
              </span>
            </button>
          );
        })}
      </nav>

      <div className="sidebar-footer">
        {onOpenShortcutsModal ? (
          <button
            type="button"
            className="sidebar-shortcuts-btn"
            onClick={onOpenShortcutsModal}
            aria-haspopup="dialog"
            aria-keyshortcuts="? Control+/ Meta+/"
            title={`Pintasan Keyboard (${modKey}+/ atau ?)`}
          >
            <span className="sidebar-shortcuts-left">
              <KeyboardIcon className="sidebar-shortcuts-icon" />
              <span>Pintasan Keyboard</span>
            </span>
            <kbd className="sidebar-shortcuts-kbd" aria-hidden="true">
              ?
            </kbd>
          </button>
        ) : null}

        <div className="runtime-pill">
          <span
            className={`status-dot ${isDesktopRuntime ? "is-online" : "is-preview"}`}
            aria-hidden="true"
          />
          <span>
            {isDesktopRuntime ? "Runtime Desktop Tauri" : "Mode Browser Preview"}
          </span>
        </div>
        <p className="sidebar-scope-note">
          Khusus konten publik &amp; non-DRM via <code>yt-dlp</code> +{" "}
          <code>FFmpeg</code>.
        </p>
      </div>
    </aside>
  );
}
