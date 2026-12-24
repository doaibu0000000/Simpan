import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import {
  ActiveDownloadCard,
  type ActiveDownloadItem,
} from "../ActiveDownloadCard";

const BASE_ITEM: ActiveDownloadItem = {
  taskId: "task-1",
  title: "Dokumenter Alam Nusantara 1080p",
  platform: "youtube",
  presetLabel: "1080p Full HD",
  extension: "mp4",
  outputDir: "/home/user/Downloads/Simpan",
  outputPath: null,
  status: "downloading",
  progress: {
    taskId: "task-1",
    percent: 62.5,
    downloadedBytes: 15 * 1024 * 1024,
    totalBytes: 24 * 1024 * 1024,
    speedBytesPerSec: 2.5 * 1024 * 1024,
    etaSeconds: 4,
  },
  postprocessor: null,
  errorMessage: null,
};

describe("ActiveDownloadCard", () => {
  it("merender status downloading lengkap dengan progressbar, persentase, kecepatan, ukuran, ETA, dan tombol Batalkan", async () => {
    const user = userEvent.setup();
    const onCancel = vi.fn();

    render(<ActiveDownloadCard item={BASE_ITEM} onCancel={onCancel} />);

    expect(screen.getByText("YouTube")).toBeInTheDocument();
    expect(screen.getByText("1080p Full HD • MP4")).toBeInTheDocument();
    expect(screen.getByText("Mengunduh")).toBeInTheDocument();
    expect(screen.getByText("62,5%")).toBeInTheDocument();
    expect(screen.getByText("2,5 MB/s")).toBeInTheDocument();
    expect(screen.getByText("15,0 MB / 24,0 MB")).toBeInTheDocument();
    expect(screen.getByText("00:04")).toBeInTheDocument();

    const progressbar = screen.getByRole("progressbar", {
      name: /progres unduhan dokumenter alam nusantara 1080p/i,
    });
    expect(progressbar).toHaveAttribute("aria-valuenow", "63");

    const cancelBtn = screen.getByRole("button", {
      name: /batalkan unduhan dokumenter alam nusantara 1080p/i,
    });
    await user.click(cancelBtn);
    expect(onCancel).toHaveBeenCalledWith("task-1");
  });

  it("merender status muxing dengan nama postprocessor FFmpeg serta status queued dengan tombol Batalkan", async () => {
    const user = userEvent.setup();
    const onCancel = vi.fn();

    const { rerender } = render(
      <ActiveDownloadCard
        item={{
          ...BASE_ITEM,
          taskId: "task-mux",
          platform: "tiktok",
          presetLabel: "Audio MP3",
          extension: "mp3",
          status: "muxing",
          postprocessor: "ExtractAudio",
          progress: {
            taskId: "task-mux",
            percent: 100,
            downloadedBytes: 3_600_000,
            totalBytes: 3_600_000,
            speedBytesPerSec: null,
            etaSeconds: 0,
          },
        }}
        onCancel={onCancel}
      />,
    );

    expect(screen.getByText("Muxing FFmpeg")).toBeInTheDocument();
    expect(screen.getByText("FFmpeg (ExtractAudio)")).toBeInTheDocument();
    expect(screen.getByText("Hampir selesai")).toBeInTheDocument();

    rerender(
      <ActiveDownloadCard
        item={{
          ...BASE_ITEM,
          taskId: "task-queued",
          status: "queued",
          progress: null,
        }}
        onCancel={onCancel}
      />,
    );

    expect(screen.getByRole("status")).toHaveTextContent("Menunggu");
    expect(screen.getByText("Menyiapkan proses yt-dlp...")).toBeInTheDocument();
    expect(screen.getByText("Antre")).toBeInTheDocument();

    await user.click(
      screen.getByRole("button", {
        name: /batalkan unduhan dokumenter alam nusantara 1080p/i,
      }),
    );
    expect(onCancel).toHaveBeenCalledWith("task-queued");
  });

  it("merender status completed dengan path file hasil, tombol Buka File, Tampilkan di Folder, dan Hapus", async () => {
    const user = userEvent.setup();
    const onOpenFile = vi.fn();
    const onRevealInFolder = vi.fn();
    const onDismiss = vi.fn();

    const completedItem: ActiveDownloadItem = {
      ...BASE_ITEM,
      taskId: "task-done",
      status: "completed",
      outputPath: "/home/user/Downloads/Simpan/Dokumenter.mp4",
      progress: {
        taskId: "task-done",
        percent: 100,
        downloadedBytes: 24_000_000,
        totalBytes: 24_000_000,
        speedBytesPerSec: null,
        etaSeconds: 0,
      },
    };

    render(
      <ActiveDownloadCard
        item={completedItem}
        onOpenFile={onOpenFile}
        onRevealInFolder={onRevealInFolder}
        onDismiss={onDismiss}
      />,
    );

    expect(screen.getByText("File hasil:")).toBeInTheDocument();
    expect(
      screen.getByText("/home/user/Downloads/Simpan/Dokumenter.mp4"),
    ).toBeInTheDocument();
    expect(screen.getByText("100%")).toBeInTheDocument();

    await user.click(
      screen.getByRole("button", {
        name: /buka file hasil dokumenter alam nusantara 1080p/i,
      }),
    );
    expect(onOpenFile).toHaveBeenCalledWith(completedItem);

    await user.click(
      screen.getByRole("button", {
        name: /tampilkan dokumenter alam nusantara 1080p di folder/i,
      }),
    );
    expect(onRevealInFolder).toHaveBeenCalledWith(completedItem);

    await user.click(
      screen.getByRole("button", {
        name: /hapus kartu unduhan dokumenter alam nusantara 1080p/i,
      }),
    );
    expect(onDismiss).toHaveBeenCalledWith("task-done");
  });

  it("merender status failed lengkap dengan pesan error alert dan tombol Coba Lagi", async () => {
    const user = userEvent.setup();
    const onRetry = vi.fn();

    render(
      <ActiveDownloadCard
        item={{
          ...BASE_ITEM,
          taskId: "task-fail",
          status: "failed",
          errorMessage: "Koneksi terputus saat mengunduh fragmen video publik.",
        }}
        onRetry={onRetry}
      />,
    );

    expect(screen.getByText("Gagal")).toBeInTheDocument();
    const alert = screen.getByRole("alert");
    expect(alert).toHaveTextContent(
      "Koneksi terputus saat mengunduh fragmen video publik.",
    );

    await user.click(
      screen.getByRole("button", {
        name: /coba lagi unduhan dokumenter alam nusantara 1080p/i,
      }),
    );
    expect(onRetry).toHaveBeenCalledWith("task-fail");
  });

  it("merender status cancelled dengan tombol Coba Lagi & Hapus, serta menonaktifkan aksi saat isActionPending=true", async () => {
    const user = userEvent.setup();
    const onRetry = vi.fn();
    const onDismiss = vi.fn();

    const cancelledItem: ActiveDownloadItem = {
      ...BASE_ITEM,
      taskId: "task-cancel",
      status: "cancelled",
      errorMessage: null,
      progress: {
        taskId: "task-cancel",
        percent: 40,
        downloadedBytes: 9_600_000,
        totalBytes: 24_000_000,
        speedBytesPerSec: null,
        etaSeconds: null,
      },
    };

    const { rerender } = render(
      <ActiveDownloadCard
        item={cancelledItem}
        onRetry={onRetry}
        onDismiss={onDismiss}
      />,
    );

    expect(screen.getByText("Dibatalkan")).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", {
        name: /coba lagi unduhan dokumenter alam nusantara 1080p/i,
      }),
    );
    expect(onRetry).toHaveBeenCalledWith("task-cancel");

    await user.click(
      screen.getByRole("button", {
        name: /hapus kartu unduhan dokumenter alam nusantara 1080p/i,
      }),
    );
    expect(onDismiss).toHaveBeenCalledWith("task-cancel");

    // Saat isActionPending=true tombol aksi terminal harus nonaktif
    rerender(
      <ActiveDownloadCard
        item={cancelledItem}
        isActionPending={true}
        onRetry={onRetry}
        onDismiss={onDismiss}
      />,
    );
    expect(
      screen.getByRole("button", {
        name: /coba lagi unduhan dokumenter alam nusantara 1080p/i,
      }),
    ).toBeDisabled();
    expect(
      screen.getByRole("button", {
        name: /hapus kartu unduhan dokumenter alam nusantara 1080p/i,
      }),
    ).toBeDisabled();
  });
});
