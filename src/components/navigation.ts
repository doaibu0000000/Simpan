export type AppTabId = "download" | "queue" | "history" | "settings";

export interface NavTabItem {
  id: AppTabId;
  label: string;
  title: string;
  description: string;
}

export const APP_NAV_TABS: readonly NavTabItem[] = [
  {
    id: "download",
    label: "Download",
    title: "Unduh Media Publik",
    description:
      "Tempel tautan video atau audio publik (non-DRM) dari 7 platform media sosial.",
  },
  {
    id: "queue",
    label: "Antrean",
    title: "Antrean Unduhan",
    description:
      "Pantau progres unduhan aktif, tugas yang menunggu, serta kontrol jeda/batal.",
  },
  {
    id: "history",
    label: "Riwayat",
    title: "Riwayat Unduhan",
    description:
      "Telusuri file yang telah berhasil disimpan dan buka lokasinya dengan cepat.",
  },
  {
    id: "settings",
    label: "Pengaturan",
    title: "Pengaturan Aplikasi",
    description:
      "Atur folder tujuan default, kualitas pilihan, batas unduhan paralel, dan preferensi.",
  },
] as const;

export function getNavTab(id: AppTabId): NavTabItem {
  return APP_NAV_TABS.find((tab) => tab.id === id) ?? APP_NAV_TABS[0];
}
