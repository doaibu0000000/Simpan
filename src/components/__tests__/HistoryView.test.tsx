import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { ToastProvider } from "../ToastProvider";
import { HistoryView } from "../views/HistoryView";

function renderHistoryView(props?: {
  onRedownloadUrl?: (url: string, title?: string) => void;
  onNavigateToDownload?: () => void;
}) {
  const onRedownloadUrl = props?.onRedownloadUrl ?? vi.fn();
  const onNavigateToDownload = props?.onNavigateToDownload ?? vi.fn();

  render(
    <ToastProvider>
      <HistoryView
        onRedownloadUrl={onRedownloadUrl}
        onNavigateToDownload={onNavigateToDownload}
      />
    </ToastProvider>,
  );

  return { onRedownloadUrl, onNavigateToDownload };
}

describe("HistoryView", () => {
  it("menampilkan 7 contoh riwayat lintas platform dan mendukung filter chip platform serta pencarian teks", async () => {
    const user = userEvent.setup();
    renderHistoryView();

    // 7 contoh riwayat awal (1 per platform)
    expect(screen.getByText("7 tersimpan")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Membangun Aplikasi Desktop Modern dengan Tauri v2 & Rust",
      ),
    ).toBeInTheDocument();

    // Klik chip filter YouTube -> hanya menampilkan entri YouTube
    const youtubeChip = screen.getByRole("button", { name: /youtube/i });
    await user.click(youtubeChip);
    expect(youtubeChip).toHaveAttribute("aria-pressed", "true");
    expect(
      screen.getByText(
        "Membangun Aplikasi Desktop Modern dengan Tauri v2 & Rust",
      ),
    ).toBeInTheDocument();
    expect(
      screen.queryByText(
        "Tips Cepat Editing Audio FFmpeg untuk Konten Vertikal",
      ),
    ).not.toBeInTheDocument();

    // Reset filter kembali ke Semua lalu cari berdasarkan kata kunci
    await user.click(screen.getByRole("button", { name: /reset filter/i }));
    const searchInput = screen.getByRole("searchbox", {
      name: /cari riwayat unduhan/i,
    });
    await user.type(searchInput, "FFmpeg");

    await waitFor(() => {
      expect(
        screen.queryByText(
          "Membangun Aplikasi Desktop Modern dengan Tauri v2 & Rust",
        ),
      ).not.toBeInTheDocument();
    });
    expect(
      screen.getByText("Tips Cepat Editing Audio FFmpeg untuk Konten Vertikal"),
    ).toBeInTheDocument();
  });

  it("memicu onRedownloadUrl saat tombol Unduh Ulang diklik dan mendukung hapus satuan + bersihkan semua 2 langkah", async () => {
    const user = userEvent.setup();
    const onRedownloadUrl = vi.fn();
    renderHistoryView({ onRedownloadUrl });

    // Klik Unduh Ulang pada entri pertama (YouTube)
    const redownloadButtons = screen.getAllByRole("button", {
      name: /unduh ulang/i,
    });
    await user.click(redownloadButtons[0]);
    expect(onRedownloadUrl).toHaveBeenCalledWith(
      "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
      "Membangun Aplikasi Desktop Modern dengan Tauri v2 & Rust",
    );

    // Hapus satu entri (YouTube) -> tersisa 6
    await user.click(
      screen.getByRole("button", {
        name: /hapus riwayat membangun aplikasi desktop modern/i,
      }),
    );
    expect(screen.getByText("6 tersimpan")).toBeInTheDocument();

    // Bersihkan semua memakai konfirmasi 2 langkah
    await user.click(
      screen.getByRole("button", { name: /bersihkan semua riwayat/i }),
    );
    expect(
      screen.getByText(/hapus seluruh 6 catatan riwayat lokal\?/i),
    ).toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: /ya, bersihkan semua/i }),
    );
    expect(screen.getByText("Belum ada riwayat unduhan")).toBeInTheDocument();

    // Muat ulang contoh pratinjau memulihkan 7 entri
    await user.click(
      screen.getByRole("button", { name: /muat ulang contoh preview/i }),
    );
    expect(screen.getByText("7 tersimpan")).toBeInTheDocument();
  });
});
