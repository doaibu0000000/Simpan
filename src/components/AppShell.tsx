import type { ReactNode } from "react";
import { getNavTab, type AppTabId } from "./navigation";
import { Sidebar } from "./Sidebar";

export interface AppShellProps {
  activeTab: AppTabId;
  onSelectTab: (tab: AppTabId) => void;
  isDesktopRuntime: boolean;
  queueCount?: number;
  /** Callback opsional untuk membuka modal ringkasan pintasan keyboard (`?`). */
  onOpenShortcutsModal?: () => void;
  /** Slot header kanan (disiapkan untuk Theme Toggle di PR #06 dan aksi global lainnya). */
  headerActions?: ReactNode;
  /** Slot banner atas area konten (disiapkan untuk Dependency Doctor banner di PR #05). */
  bannerSlot?: ReactNode;
  children: ReactNode;
}

export function AppShell({
  activeTab,
  onSelectTab,
  isDesktopRuntime,
  queueCount = 0,
  onOpenShortcutsModal,
  headerActions,
  bannerSlot,
  children,
}: AppShellProps) {
  const currentTab = getNavTab(activeTab);

  return (
    <div className="app-shell">
      <a href="#main-content" className="skip-to-content-link">
        Lewati ke konten utama
      </a>

      <Sidebar
        activeTab={activeTab}
        onSelectTab={onSelectTab}
        isDesktopRuntime={isDesktopRuntime}
        queueCount={queueCount}
        onOpenShortcutsModal={onOpenShortcutsModal}
      />

      <div className="shell-main">
        <header className="shell-header">
          <div className="shell-header-copy">
            <h1 className="shell-title">{currentTab.title}</h1>
            <p className="shell-subtitle">{currentTab.description}</p>
          </div>

          <div
            className="shell-header-actions"
            data-slot="header-actions"
            aria-label="Aksi header"
          >
            {headerActions}
          </div>
        </header>

        {bannerSlot ? (
          <div className="shell-banner-slot" data-slot="dependency-banner">
            {bannerSlot}
          </div>
        ) : null}

        <main
          id={`tab-panel-${activeTab}`}
          role="tabpanel"
          aria-labelledby={`nav-tab-${activeTab}`}
          className="shell-content"
        >
          <div
            id="main-content"
            tabIndex={-1}
            className="shell-content-inner"
          >
            {children}
          </div>
        </main>
      </div>
    </div>
  );
}
