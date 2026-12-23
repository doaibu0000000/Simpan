import { useEffect, useState } from "react";
import {
  AppShell,
  DependencyDoctorBanner,
  DownloadView,
  QueueView,
  TabPlaceholderView,
  ThemeToggle,
  type AppTabId,
} from "./components";
import { useTheme } from "./hooks";
import {
  getDownloadQueue,
  isTauriRuntime,
  listenQueueUpdated,
} from "./lib/tauri";

export default function App() {
  const [activeTab, setActiveTab] = useState<AppTabId>("download");
  const [queueBadgeCount, setQueueBadgeCount] = useState<number>(0);
  const { theme, toggleTheme } = useTheme();
  const isDesktopRuntime = isTauriRuntime();

  useEffect(() => {
    if (!isDesktopRuntime) return;

    let disposed = false;
    let unlistenQueue: (() => void) | null = null;

    async function initQueueBadge() {
      try {
        const snapshot = await getDownloadQueue();
        if (!disposed) {
          setQueueBadgeCount(snapshot.activeCount + snapshot.queuedCount);
        }
      } catch {
        // Abaikan jika backend belum merespons saat startup.
      }

      try {
        const unlisten = await listenQueueUpdated((snapshot) => {
          if (!disposed) {
            setQueueBadgeCount(snapshot.activeCount + snapshot.queuedCount);
          }
        });
        if (disposed) {
          unlisten();
          return;
        }
        unlistenQueue = unlisten;
      } catch {
        // Abaikan bila runtime event tidak tersedia.
      }
    }

    void initQueueBadge();

    return () => {
      disposed = true;
      if (unlistenQueue) {
        unlistenQueue();
      }
    };
  }, [isDesktopRuntime]);

  function renderActiveView() {
    switch (activeTab) {
      case "download":
        return <DownloadView />;
      case "queue":
        return (
          <QueueView onNavigateToDownload={() => setActiveTab("download")} />
        );
      case "history":
        return (
          <TabPlaceholderView
            tabId="history"
            headline="Riwayat unduhan masih kosong"
            summary="Daftar video dan audio yang selesai diunduh akan tersimpan secara lokal lengkap dengan pencarian judul dan filter 7 platform."
            roadmapHint="Fase 7 • PR #38 & #40"
            highlights={[
              "Pencarian instan berdasarkan judul & filter per platform",
              "Aksi cepat buka file, tampilkan di folder, atau unduh ulang",
              "Penyimpanan lokal persisten tanpa cloud atau akun",
            ]}
            onGoToDownload={() => setActiveTab("download")}
          />
        );
      case "settings":
        return (
          <TabPlaceholderView
            tabId="settings"
            headline="Pengaturan lokal segera hadir"
            summary="Halaman ini akan menghubungkan preferensi aplikasi seperti folder simpan default, preset kualitas, dan jumlah unduhan paralel ke konfigurasi lokal."
            roadmapHint="Fase 7 • PR #37 & #39"
            highlights={[
              "Pemilihan folder tujuan default dengan dialog sistem",
              "Preset kualitas default (Best, 1080p, 720p, Audio MP3/M4A)",
              "Pengaturan batas paralelisme, kecepatan, dan tema tampilan",
            ]}
            onGoToDownload={() => setActiveTab("download")}
          />
        );
    }
  }

  return (
    <AppShell
      activeTab={activeTab}
      onSelectTab={setActiveTab}
      isDesktopRuntime={isDesktopRuntime}
      queueCount={queueBadgeCount}
      headerActions={<ThemeToggle theme={theme} onToggle={toggleTheme} />}
      bannerSlot={<DependencyDoctorBanner isDesktopRuntime={isDesktopRuntime} />}
    >
      {renderActiveView()}
    </AppShell>
  );
}
