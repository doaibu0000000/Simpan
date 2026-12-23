import { useState } from "react";
import {
  AppShell,
  DependencyDoctorBanner,
  DownloadView,
  TabPlaceholderView,
  ThemeToggle,
  type AppTabId,
} from "./components";
import { useTheme } from "./hooks";
import { isTauriRuntime } from "./lib/tauri";

export default function App() {
  const [activeTab, setActiveTab] = useState<AppTabId>("download");
  const { theme, toggleTheme } = useTheme();
  const isDesktopRuntime = isTauriRuntime();

  function renderActiveView() {
    switch (activeTab) {
      case "download":
        return <DownloadView />;
      case "queue":
        return (
          <TabPlaceholderView
            tabId="queue"
            headline="Belum ada tugas di antrean"
            summary="Antrean unduhan paralel berbasis Tokio dengan filter status dan kontrol batal/ulangi sedang disiapkan untuk Fase 5."
            roadmapHint="Fase 5 • PR #25 – #28"
            highlights={[
              "Batas unduhan paralel aman thread (default 2 tugas bersamaan)",
              "Filter cepat: Semua, Aktif, Menunggu, Selesai, dan Gagal",
              "Kontrol batal bersih, retry tugas gagal, dan buka folder hasil",
            ]}
            onGoToDownload={() => setActiveTab("download")}
          />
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
      headerActions={<ThemeToggle theme={theme} onToggle={toggleTheme} />}
      bannerSlot={<DependencyDoctorBanner isDesktopRuntime={isDesktopRuntime} />}
    >
      {renderActiveView()}
    </AppShell>
  );
}
