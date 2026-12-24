import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { CarouselMediaItem, MediaInfo, PlaylistInfo } from "../../types";
import { MultiMediaPicker } from "../MultiMediaPicker";
import { PlaylistPicker } from "../PlaylistPicker";

const SAMPLE_PLAYLIST: PlaylistInfo = {
  id: "PLSimpan2026",
  title: "Seri Tutorial Rust & Tauri v2",
  url: "https://www.youtube.com/playlist?list=PLSimpan2026",
  uploader: "Simpan Studio",
  totalCount: 4,
  availableCount: 3,
  entries: [
    {
      id: "vid-1",
      title: "Bagian 1 — Pengenalan Tauri v2",
      url: "https://www.youtube.com/watch?v=vid1",
      uploader: "Simpan Studio",
      durationSeconds: 325,
      thumbnailUrl: null,
      index: 1,
      isAvailable: true,
    },
    {
      id: "vid-2",
      title: "[Private video]",
      url: "https://www.youtube.com/watch?v=vid2",
      uploader: null,
      durationSeconds: null,
      thumbnailUrl: null,
      index: 2,
      isAvailable: false,
    },
    {
      id: "vid-3",
      title: "Bagian 3 — Antrean Tokio Semaphore",
      url: "https://www.youtube.com/watch?v=vid3",
      uploader: "Simpan Studio",
      durationSeconds: 612,
      thumbnailUrl: null,
      index: 3,
      isAvailable: true,
    },
    {
      id: "vid-4",
      title: "Bagian 4 — Integrasi Audio FFmpeg",
      url: "https://www.youtube.com/watch?v=vid4",
      uploader: "Simpan Studio",
      durationSeconds: 480,
      thumbnailUrl: null,
      index: 4,
      isAvailable: true,
    },
  ],
};

const SAMPLE_IG_MEDIA: MediaInfo = {
  id: "Cx9AbC12345",
  url: "https://www.instagram.com/p/Cx9AbC12345/",
  platform: "instagram",
  kind: "carousel",
  title: "Jelajah Kopi Nusantara (3 Klip)",
  uploader: "@kopinusantara",
  durationSeconds: 45,
  thumbnailUrl: null,
  formats: [],
  subtitles: [],
};

const SAMPLE_CAROUSEL_ITEMS: CarouselMediaItem[] = [
  {
    index: 1,
    id: "clip-1",
    title: "Klip 1 — Seduh V60 Pagi",
    url: "https://www.instagram.com/p/Cx9AbC12345/",
    kind: "video",
    durationSeconds: 18,
    thumbnailUrl: null,
    resolution: "1080p",
    extension: "mp4",
  },
  {
    index: 2,
    id: "clip-2",
    title: "Klip 2 — Roasting Biji Gayo",
    url: "https://www.instagram.com/p/Cx9AbC12345/",
    kind: "video",
    durationSeconds: 22,
    thumbnailUrl: null,
    resolution: "1080p",
    extension: "mp4",
  },
  {
    index: 3,
    id: "clip-3",
    title: "Klip 3 — Latte Art Slow Motion",
    url: "https://www.instagram.com/p/Cx9AbC12345/",
    kind: "video",
    durationSeconds: 15,
    thumbnailUrl: null,
    resolution: "720p",
    extension: "mp4",
  },
];

describe("PlaylistPicker", () => {
  it("memilih seluruh item tersedia secara default, menonaktifkan video privat/terhapus, dan mendukung pencarian + Pilih Semua / Batal Pilih", async () => {
    const user = userEvent.setup();
    const onSubmitSelection = vi.fn();

    render(
      <PlaylistPicker
        playlist={SAMPLE_PLAYLIST}
        onSubmitSelection={onSubmitSelection}
      />,
    );

    expect(
      screen.getByText("Seri Tutorial Rust & Tauri v2"),
    ).toBeInTheDocument();
    expect(screen.getByText("3 video tersedia")).toBeInTheDocument();
    expect(screen.getByText("1 privat / terhapus")).toBeInTheDocument();

    // Video privat nonaktif dan tidak terpilih
    const unavailableCheckbox = screen.getByRole("checkbox", {
      name: /video #2 tidak tersedia/i,
    });
    expect(unavailableCheckbox).toBeDisabled();
    expect(unavailableCheckbox).not.toBeChecked();

    // Awalnya seluruh 3 video tersedia dipilih
    const submitBtn = screen.getByRole("button", {
      name: /unduh 3 video terpilih/i,
    });
    expect(submitBtn).toBeEnabled();

    // Batal Pilih -> jumlah menjadi 0 dan tombol submit nonaktif
    await user.click(screen.getByRole("button", { name: "Batal Pilih" }));
    expect(
      screen.getByRole("button", { name: /unduh 0 video terpilih/i }),
    ).toBeDisabled();

    // Cari kata kunci "FFmpeg" -> hanya menampilkan Bagian 4
    const searchInput = screen.getByRole("searchbox", {
      name: /cari judul video dalam playlist/i,
    });
    await user.type(searchInput, "FFmpeg");
    expect(
      screen.getByText("Bagian 4 — Integrasi Audio FFmpeg"),
    ).toBeInTheDocument();
    expect(
      screen.queryByText("Bagian 1 — Pengenalan Tauri v2"),
    ).not.toBeInTheDocument();

    // Pilih Hasil (1) -> memilih item hasil pencarian saja
    await user.click(screen.getByRole("button", { name: /pilih hasil \(1\)/i }));
    expect(
      screen.getByRole("button", { name: /unduh 1 video terpilih/i }),
    ).toBeEnabled();

    // Bersihkan pencarian lalu klik Pilih Semua -> 3 video tersedia terpilih, video privat tetap tidak terpilih
    await user.click(
      screen.getByRole("button", { name: /bersihkan pencarian playlist/i }),
    );
    await user.click(screen.getByRole("button", { name: "Pilih Semua" }));
    expect(unavailableCheckbox).not.toBeChecked();
    expect(
      screen.getByRole("button", { name: /unduh 3 video terpilih/i }),
    ).toBeEnabled();

    // Ganti preset ke Audio MP3 lalu submit
    const presetGroup = screen.getByRole("radiogroup", {
      name: /pilih preset kualitas untuk video playlist terpilih/i,
    });
    await user.click(
      within(presetGroup).getByRole("radio", { name: "Audio MP3" }),
    );

    await user.click(
      screen.getByRole("button", { name: /unduh 3 video terpilih/i }),
    );

    expect(onSubmitSelection).toHaveBeenCalledTimes(1);
    expect(onSubmitSelection).toHaveBeenCalledWith({
      playlistTitle: "Seri Tutorial Rust & Tauri v2",
      entries: SAMPLE_PLAYLIST.entries.filter((entry) => entry.isAvailable),
      mode: "audio",
      preset: { type: "audio_mp3" },
      presetLabel: "Audio MP3",
      extension: "mp3",
    });
  });

  it("menampilkan pesan kosong saat kata kunci tidak cocok dan dapat direset ke semua video", async () => {
    const user = userEvent.setup();
    render(
      <PlaylistPicker
        playlist={SAMPLE_PLAYLIST}
        onSubmitSelection={vi.fn()}
      />,
    );

    const searchInput = screen.getByRole("searchbox", {
      name: /cari judul video dalam playlist/i,
    });
    await user.type(searchInput, "kata-tidak-ada");

    expect(
      screen.getByText(/tidak ada video yang cocok dengan kata kunci/i),
    ).toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: /tampilkan semua video/i }),
    );
    expect(searchInput).toHaveValue("");
    expect(
      screen.getByText("Bagian 1 — Pengenalan Tauri v2"),
    ).toBeInTheDocument();
  });
});

describe("MultiMediaPicker", () => {
  it("mengirimkan playlistItemsSpec terurut untuk item Instagram Carousel yang dipilih beserta presetnya", async () => {
    const user = userEvent.setup();
    const onSubmitSelection = vi.fn();

    render(
      <MultiMediaPicker
        media={SAMPLE_IG_MEDIA}
        items={SAMPLE_CAROUSEL_ITEMS}
        onSubmitSelection={onSubmitSelection}
      />,
    );

    expect(screen.getByText("Carousel • 3 Klip")).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /unduh 3 item terpilih/i }),
    ).toBeEnabled();

    // Hapus centang item #2 agar tersisa item #1 dan #3
    const item2Checkbox = screen.getByRole("checkbox", {
      name: /pilih item #2: klip 2/i,
    });
    await user.click(item2Checkbox);
    expect(item2Checkbox).not.toBeChecked();

    // Pilih preset 1080p lalu kirim
    const presetGroup = screen.getByRole("radiogroup", {
      name: /pilih preset kualitas untuk item multi-media terpilih/i,
    });
    await user.click(within(presetGroup).getByRole("radio", { name: "1080p" }));

    const submitBtn = screen.getByRole("button", {
      name: /unduh 2 item terpilih/i,
    });
    await user.click(submitBtn);

    expect(onSubmitSelection).toHaveBeenCalledTimes(1);
    expect(onSubmitSelection).toHaveBeenCalledWith({
      media: SAMPLE_IG_MEDIA,
      items: [SAMPLE_CAROUSEL_ITEMS[0], SAMPLE_CAROUSEL_ITEMS[2]],
      playlistItemsSpec: "1,3",
      mode: "video",
      preset: { type: "p1080" },
      presetLabel: "1080p",
      extension: "mp4",
    });
  });

  it("menampilkan label Multi-Media Threads dan menonaktifkan tombol unduh saat Batal Pilih diklik", async () => {
    const user = userEvent.setup();
    const threadsMedia: MediaInfo = {
      ...SAMPLE_IG_MEDIA,
      id: "CuX_uyAB012",
      url: "https://www.threads.com/@simpan/post/CuX_uyAB012",
      platform: "threads",
      title: "Utas Multi-Media Publik",
    };

    render(
      <MultiMediaPicker
        media={threadsMedia}
        items={SAMPLE_CAROUSEL_ITEMS.slice(0, 2)}
        isSimulatedPreview
        onSubmitSelection={vi.fn()}
      />,
    );

    expect(
      screen.getByText("Multi-Media Threads • 2 Klip"),
    ).toBeInTheDocument();
    expect(screen.getByText("Preview Browser")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Batal Pilih" }));
    expect(
      screen.getByRole("button", { name: /unduh 0 item terpilih/i }),
    ).toBeDisabled();

    await user.click(screen.getByRole("button", { name: "Pilih Semua" }));
    expect(
      screen.getByRole("button", { name: /unduh 2 item terpilih/i }),
    ).toBeEnabled();
  });
});
