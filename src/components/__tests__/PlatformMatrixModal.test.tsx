import { fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { PLATFORM_LIST } from "../../types";
import { PlatformMatrixModal } from "../PlatformMatrixModal";
import { ToastProvider } from "../ToastProvider";

function renderModal(props: {
  open: boolean;
  onClose?: () => void;
  onTryExampleUrl?: (url: string) => void;
}) {
  const onClose = props.onClose ?? vi.fn();
  return {
    onClose,
    ...render(
      <ToastProvider>
        <PlatformMatrixModal
          open={props.open}
          onClose={onClose}
          onTryExampleUrl={props.onTryExampleUrl}
        />
      </ToastProvider>,
    ),
  };
}

describe("PlatformMatrixModal", () => {
  it("tidak merender dialog saat open=false", () => {
    renderModal({ open: false });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("menampilkan matriks 7 platform publik, tips penggunaan, dan catatan kebijakan non-DRM", () => {
    renderModal({ open: true });

    const dialog = screen.getByRole("dialog", {
      name: /matriks 7 platform & panduan penggunaan/i,
    });
    expect(dialog).toHaveAttribute("aria-modal", "true");

    // Kebijakan konten publik / non-DRM
    expect(
      screen.getByText(/khusus konten publik & non-drm/i),
    ).toBeInTheDocument();
    expect(screen.getByText(/pembobolan drm\/enkripsi/i)).toBeInTheDocument();
    expect(screen.getByText(/bypass captcha\/anti-bot/i)).toBeInTheDocument();

    // Seluruh 7 platform publik tampil
    expect(screen.getByText("7 / 7 Platform")).toBeInTheDocument();
    expect(within(dialog).getAllByRole("article")).toHaveLength(
      PLATFORM_LIST.length,
    );
    for (const platform of PLATFORM_LIST) {
      expect(
        within(dialog).getByRole("button", { name: platform.name }),
      ).toBeInTheDocument();
    }

    // Tips penggunaan cepat
    expect(screen.getByText("Tips Penggunaan Cepat")).toBeInTheDocument();
    expect(
      screen.getByText("Tautan Tunggal vs Batch Multi-URL"),
    ).toBeInTheDocument();
  });

  it("menyaring tampilan kartu berdasarkan chip filter platform dan dapat direset ke Semua (7)", async () => {
    const user = userEvent.setup();
    renderModal({ open: true });

    const filterGroup = screen.getByRole("group", { name: /filter platform/i });
    const youtubeChip = within(filterGroup).getByRole("button", {
      name: "YouTube",
    });
    const allChip = within(filterGroup).getByRole("button", {
      name: "Semua (7)",
    });

    await user.click(youtubeChip);
    expect(youtubeChip).toHaveAttribute("aria-pressed", "true");
    expect(allChip).toHaveAttribute("aria-pressed", "false");
    expect(screen.getByText("1 / 7 Platform")).toBeInTheDocument();
    expect(screen.getAllByRole("article")).toHaveLength(1);
    expect(
      screen.getByText("https://www.youtube.com/playlist?list=PLSimpanDemo2026"),
    ).toBeInTheDocument();
    expect(
      screen.queryByText("https://vm.tiktok.com/ZM6abc123"),
    ).not.toBeInTheDocument();

    // Pilih Threads -> hanya kartu Threads
    await user.click(
      within(filterGroup).getByRole("button", { name: "Threads" }),
    );
    expect(screen.getByText("1 / 7 Platform")).toBeInTheDocument();
    expect(
      screen.getByText("https://www.threads.com/@simpan/post/CuX_uyAB012"),
    ).toBeInTheDocument();

    // Kembali ke Semua (7)
    await user.click(allChip);
    expect(allChip).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByText("7 / 7 Platform")).toBeInTheDocument();
    expect(screen.getAllByRole("article")).toHaveLength(7);
  });

  it("memicu onTryExampleUrl saat tombol Coba diklik dan mendukung penutupan via Escape serta tombol Mengerti", async () => {
    const user = userEvent.setup();
    const onClose = vi.fn();
    const onTryExampleUrl = vi.fn();

    renderModal({ open: true, onClose, onTryExampleUrl });

    const tryYoutubePlaylistBtn = screen.getByRole("button", {
      name: /coba contoh url youtube \(playlist\) di input download/i,
    });
    await user.click(tryYoutubePlaylistBtn);
    expect(onTryExampleUrl).toHaveBeenCalledWith(
      "https://www.youtube.com/playlist?list=PLSimpanDemo2026",
    );

    // Tutup via Escape
    fireEvent.keyDown(window, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(1);

    // Tutup via tombol Mengerti
    await user.click(screen.getByRole("button", { name: "Mengerti" }));
    expect(onClose).toHaveBeenCalledTimes(2);
  });

  it("mendukung klik backdrop untuk menutup modal dan tombol Salin contoh URL dengan feedback Tersalin", async () => {
    const user = userEvent.setup();
    const onClose = vi.fn();
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText },
    });

    const { container } = renderModal({ open: true, onClose });

    const copyBtn = screen.getByRole("button", {
      name: /salin contoh url youtube \(playlist\)/i,
    });
    await user.click(copyBtn);
    expect(writeText).toHaveBeenCalledWith(
      "https://www.youtube.com/playlist?list=PLSimpanDemo2026",
    );
    expect(screen.getByText("Tersalin")).toBeInTheDocument();

    // Klik tepat pada backdrop -> memicu onClose
    const backdrop = container.querySelector(".modal-backdrop");
    expect(backdrop).not.toBeNull();
    if (backdrop) {
      fireEvent.click(backdrop);
    }
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});
