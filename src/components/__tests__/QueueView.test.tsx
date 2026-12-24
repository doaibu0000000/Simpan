import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { ToastProvider } from "../ToastProvider";
import { QueueView } from "../views/QueueView";

function renderQueueView(onNavigateToDownload?: () => void) {
  return render(
    <ToastProvider>
      <QueueView onNavigateToDownload={onNavigateToDownload} />
    </ToastProvider>,
  );
}

describe("QueueView", () => {
  it("menampilkan contoh Preview Browser dan menyaring daftar berdasarkan 5 tab status", async () => {
    const user = userEvent.setup();
    renderQueueView();

    expect(screen.getByText("Ringkasan Antrean")).toBeInTheDocument();
    expect(screen.getAllByText("Preview Browser").length).toBeGreaterThan(0);

    const tablist = screen.getByRole("tablist", {
      name: /filter status tugas antrean/i,
    });
    const allTab = within(tablist).getByRole("tab", { name: /^semua/i });
    const activeTab = within(tablist).getByRole("tab", { name: /^aktif/i });
    const queuedTab = within(tablist).getByRole("tab", { name: /^menunggu/i });
    const completedTab = within(tablist).getByRole("tab", {
      name: /^selesai/i,
    });
    const failedTab = within(tablist).getByRole("tab", {
      name: /gagal \/ dibatalkan/i,
    });

    expect(allTab).toHaveAttribute("aria-selected", "true");
    expect(allTab).toHaveTextContent("5");
    expect(activeTab).toHaveTextContent("2");
    expect(queuedTab).toHaveTextContent("1");
    expect(completedTab).toHaveTextContent("1");
    expect(failedTab).toHaveTextContent("1");

    // Filter Aktif -> hanya downloading & muxing (2 kartu)
    await user.click(activeTab);
    expect(activeTab).toHaveAttribute("aria-selected", "true");
    expect(
      screen.getByText("Dokumenter Alam Indonesia 1080p (Preview Interaktif)"),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Sound Akustik Publik TikTok (Ekstraksi MP3)"),
    ).toBeInTheDocument();
    expect(
      screen.queryByText("Highlight Rilis Rust & Tauri v2 (Publik)"),
    ).not.toBeInTheDocument();

    // Filter Menunggu -> hanya queued (1 kartu)
    await user.click(queuedTab);
    expect(
      screen.getByText("Reel Kuliner Nusantara — Menunggu Slot Antrean"),
    ).toBeInTheDocument();
    expect(
      screen.queryByText("Dokumenter Alam Indonesia 1080p (Preview Interaktif)"),
    ).not.toBeInTheDocument();

    // Filter Selesai -> hanya completed (1 kartu)
    await user.click(completedTab);
    expect(
      screen.getByText("Highlight Rilis Rust & Tauri v2 (Publik)"),
    ).toBeInTheDocument();

    // Filter Gagal / Dibatalkan -> hanya failed (1 kartu)
    await user.click(failedTab);
    expect(
      screen.getByText("Klip Publik Threads — Koneksi Terputus Sementara"),
    ).toBeInTheDocument();

    // Kembali ke Semua -> seluruh 5 kartu tampil lagi
    await user.click(allTab);
    expect(screen.getAllByRole("article")).toHaveLength(5);
  });

  it("mengatur batas paralelisme 1–6 lewat klik dan navigasi keyboard panah", async () => {
    const user = userEvent.setup();
    renderQueueView();

    const radioGroup = screen.getByRole("radiogroup", {
      name: /pilih jumlah unduhan paralel maksimum/i,
    });
    const radios = within(radioGroup).getAllByRole("radio");
    expect(radios).toHaveLength(6);

    // Nilai awal default adalah 2 bersamaan
    const radio2 = within(radioGroup).getByRole("radio", { name: "2" });
    const radio4 = within(radioGroup).getByRole("radio", { name: "4" });
    const radio5 = within(radioGroup).getByRole("radio", { name: "5" });
    const radio6 = within(radioGroup).getByRole("radio", { name: "6" });
    const radio1 = within(radioGroup).getByRole("radio", { name: "1" });

    expect(radio2).toHaveAttribute("aria-checked", "true");
    expect(screen.getByText("2 bersamaan")).toBeInTheDocument();

    // Klik opsi 4
    await user.click(radio4);
    expect(radio4).toHaveAttribute("aria-checked", "true");
    expect(radio2).toHaveAttribute("aria-checked", "false");
    expect(screen.getByText("4 bersamaan")).toBeInTheDocument();

    // Panah Kanan -> 5, End -> 6, Home -> 1
    radio4.focus();
    await user.keyboard("{ArrowRight}");
    expect(radio5).toHaveAttribute("aria-checked", "true");
    expect(screen.getByText("5 bersamaan")).toBeInTheDocument();

    await user.keyboard("{End}");
    expect(radio6).toHaveAttribute("aria-checked", "true");
    expect(screen.getByText("6 bersamaan")).toBeInTheDocument();

    await user.keyboard("{Home}");
    expect(radio1).toHaveAttribute("aria-checked", "true");
    expect(screen.getByText("1 bersamaan")).toBeInTheDocument();
  });

  it("mendukung aksi Batalkan, Coba Lagi, dan Bersihkan Selesai secara deterministik", async () => {
    const user = userEvent.setup();
    renderQueueView();

    const tablist = screen.getByRole("tablist", {
      name: /filter status tugas antrean/i,
    });
    const queuedTab = within(tablist).getByRole("tab", { name: /^menunggu/i });
    const failedTab = within(tablist).getByRole("tab", {
      name: /gagal \/ dibatalkan/i,
    });
    const clearBtn = screen.getByRole("button", {
      name: /bersihkan selesai \(2\)/i,
    });
    expect(clearBtn).toBeEnabled();

    // 1. Batalkan tugas yang sedang menunggu -> berpindah ke Dibatalkan
    const cancelQueuedBtn = screen.getByRole("button", {
      name: /batalkan unduhan reel kuliner nusantara/i,
    });
    await user.click(cancelQueuedBtn);

    expect(queuedTab).toHaveTextContent("0");
    expect(failedTab).toHaveTextContent("2");
    expect(
      screen.getByRole("button", { name: /bersihkan selesai \(3\)/i }),
    ).toBeEnabled();

    // 2. Coba Lagi tugas yang gagal -> kembali dijadwalkan (keluar dari Gagal / Dibatalkan)
    const retryFailedBtn = screen.getByRole("button", {
      name: /coba lagi unduhan klip publik threads/i,
    });
    await user.click(retryFailedBtn);

    expect(failedTab).toHaveTextContent("1");
    expect(
      screen.getByRole("button", { name: /bersihkan selesai \(2\)/i }),
    ).toBeEnabled();

    // 3. Bersihkan Selesai -> menghapus tugas completed & cancelled (2 item) dan menonaktifkan tombol
    await user.click(
      screen.getByRole("button", { name: /bersihkan selesai \(2\)/i }),
    );

    const queueList = screen.getByRole("region", {
      name: /daftar tugas antrean/i,
    });
    expect(
      within(queueList).queryByText("Highlight Rilis Rust & Tauri v2 (Publik)"),
    ).not.toBeInTheDocument();
    expect(
      within(queueList).queryByText(
        "Reel Kuliner Nusantara — Menunggu Slot Antrean",
      ),
    ).not.toBeInTheDocument();
    expect(within(queueList).getAllByRole("article")).toHaveLength(3);
    expect(
      screen.getByRole("button", { name: /bersihkan selesai \(0\)/i }),
    ).toBeDisabled();
  });

  it("menampilkan empty state dan memanggil onNavigateToDownload saat seluruh tugas dibersihkan", async () => {
    const user = userEvent.setup();
    const onNavigateToDownload = vi.fn();
    renderQueueView(onNavigateToDownload);

    // Batalkan semua tugas aktif/menunggu lalu bersihkan seluruh tugas selesai
    await user.click(
      screen.getByRole("button", {
        name: /batalkan unduhan dokumenter alam indonesia/i,
      }),
    );
    await user.click(
      screen.getByRole("button", {
        name: /batalkan unduhan sound akustik publik tiktok/i,
      }),
    );
    await user.click(
      screen.getByRole("button", {
        name: /batalkan unduhan reel kuliner nusantara/i,
      }),
    );

    await user.click(
      screen.getByRole("button", { name: /bersihkan selesai \(5\)/i }),
    );

    expect(screen.getByText("Belum ada tugas di antrean")).toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: /mulai unduhan baru/i }),
    );
    expect(onNavigateToDownload).toHaveBeenCalledTimes(1);
  });
});
