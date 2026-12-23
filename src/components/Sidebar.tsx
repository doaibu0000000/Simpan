import { SimpanLogoIcon, TabIcon } from "./Icons";
import { APP_NAV_TABS, type AppTabId } from "./navigation";

export interface SidebarProps {
  activeTab: AppTabId;
  onSelectTab: (tab: AppTabId) => void;
  isDesktopRuntime: boolean;
  queueCount?: number;
}

export function Sidebar({
  activeTab,
  onSelectTab,
  isDesktopRuntime,
  queueCount = 0,
}: SidebarProps) {
  return (
    <aside className="sidebar" aria-label="Navigasi utama Simpan">
      <div className="sidebar-brand">
        <div className="brand-mark" aria-hidden="true">
          <SimpanLogoIcon className="brand-mark-icon" />
        </div>
        <div className="brand-text">
          <div className="brand-title-row">
            <span className="brand-name">Simpan</span>
            <span className="version-pill">v0.1</span>
          </div>
          <span className="brand-tagline">Public Media Downloader</span>
        </div>
      </div>

      <nav className="sidebar-nav" role="tablist" aria-label="Menu utama">
        {APP_NAV_TABS.map((tab) => {
          const isActive = tab.id === activeTab;
          const showBadge = tab.id === "queue" && queueCount > 0;

          return (
            <button
              key={tab.id}
              type="button"
              role="tab"
              id={`nav-tab-${tab.id}`}
              aria-selected={isActive}
              aria-controls={`tab-panel-${tab.id}`}
              className={`nav-item${isActive ? " is-active" : ""}`}
              onClick={() => onSelectTab(tab.id)}
            >
              <TabIcon tabId={tab.id} className="nav-item-icon" />
              <span className="nav-item-label">{tab.label}</span>
              {showBadge && (
                <span className="nav-badge" aria-label={`${queueCount} item antrean`}>
                  {queueCount}
                </span>
              )}
            </button>
          );
        })}
      </nav>

      <div className="sidebar-footer">
        <div className="runtime-pill">
          <span
            className={`status-dot ${isDesktopRuntime ? "is-online" : "is-preview"}`}
            aria-hidden="true"
          />
          <span>{isDesktopRuntime ? "Runtime Desktop Tauri" : "Mode Browser Preview"}</span>
        </div>
        <p className="sidebar-scope-note">
          Khusus konten publik &amp; non-DRM via <code>yt-dlp</code> + <code>FFmpeg</code>.
        </p>
      </div>
    </aside>
  );
}
