import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { ClipboardSuggestion } from "../../hooks";
import { ClipboardSuggestionBanner } from "../ClipboardSuggestionBanner";
import { ClipboardWatcherToggle } from "../ClipboardWatcherToggle";
import { KeyboardShortcutsModal } from "../KeyboardShortcutsModal";

const SAMPLE_SUGGESTION: ClipboardSuggestion = {
  rawText: "https://vt.tiktok.com/ZSN123456/",
  parsed: {
    platform: "tiktok",
    originalUrl: "https://vt.tiktok.com/ZSN123456/",
    normalizedUrl: "https://vt.tiktok.com/ZSN123456",
    contentId: "ZSN123456",
    kindHint: "video",
    isShortLink: true,
    hasPlaylist: false,
    playlistId: null,
  },
  detectedAtEpochMs: 1_700_000_000_000,
};

describe("ClipboardWatcherToggle & ClipboardSuggestionBanner", () => {
  it("menampilkan status Mati, Aktif, dan Izin Ditolak dengan atribut aria-pressed yang benar", async () => {
    const user = userEvent.setup();
    const onToggle = vi.fn();

    const { rerender } = render(
      <ClipboardWatcherToggle
        enabled={false}
        permissionState="idle"
        onToggle={onToggle}
      />,
    );

    const btn = screen.getByRole("button", {
      name: /detektor tautan clipboard: mati/i,
    });
    expect(btn).toHaveAttribute("aria-pressed", "false");
    await user.click(btn);
    expect(onToggle).toHaveBeenCalledTimes(1);

    rerender(
      <ClipboardWatcherToggle
        enabled={true}
        permissionState="granted"
        onToggle={onToggle}
      />,
    );
    expect(
      screen.getByRole("button", { name: /detektor tautan clipboard: aktif/i }),
    ).toHaveAttribute("aria-pressed", "true");

    rerender(
      <ClipboardWatcherToggle
        enabled={true}
        permissionState="denied"
        onToggle={onToggle}
      />,
    );
    expect(
      screen.getByRole("button", {
        name: /detektor tautan clipboard: izin ditolak/i,
      }),
    ).toHaveAttribute("aria-pressed", "true");
  });

  it("menampilkan banner saran clipboard, menangani Isi ke Download, Esc dismiss, dan status izin ditolak", async () => {
    const user = userEvent.setup();
    const onUseSuggestion = vi.fn();
    const onDismissSuggestion = vi.fn();
    const onRetryPermission = vi.fn();
    const onDismissPermissionNotice = vi.fn();
    const onDisableWatcher = vi.fn();

    const { rerender } = render(
      <ClipboardSuggestionBanner
        enabled={true}
        suggestion={SAMPLE_SUGGESTION}
        permissionState="granted"
        onUseSuggestion={onUseSuggestion}
        onDismissSuggestion={onDismissSuggestion}
        onRetryPermission={onRetryPermission}
        onDismissPermissionNotice={onDismissPermissionNotice}
        onDisableWatcher={onDisableWatcher}
      />,
    );

    expect(screen.getByText("TikTok")).toBeInTheDocument();
    expect(screen.getByText("Short Link")).toBeInTheDocument();
    expect(
      screen.getByText("https://vt.tiktok.com/ZSN123456"),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /isi ke download/i }));
    expect(onUseSuggestion).toHaveBeenCalledTimes(1);

    const region = screen.getByRole("region", {
      name: /tautan publik terdeteksi di clipboard/i,
    });
    fireEvent.keyDown(region, { key: "Escape" });
    expect(onDismissSuggestion).toHaveBeenCalledTimes(1);

    // Peringatan izin ditolak saat tidak ada saran aktif
    rerender(
      <ClipboardSuggestionBanner
        enabled={true}
        suggestion={null}
        permissionState="denied"
        onUseSuggestion={onUseSuggestion}
        onDismissSuggestion={onDismissSuggestion}
        onRetryPermission={onRetryPermission}
        onDismissPermissionNotice={onDismissPermissionNotice}
        onDisableWatcher={onDisableWatcher}
      />,
    );
    expect(
      screen.getByText(/izin baca clipboard belum diberikan/i),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /coba lagi/i }));
    expect(onRetryPermission).toHaveBeenCalledTimes(1);
    await user.click(
      screen.getByRole("button", { name: /matikan detektor/i }),
    );
    expect(onDisableWatcher).toHaveBeenCalledTimes(1);
  });

  it("tidak merender apa pun saat enabled=false dan menangani status unsupported dengan Escape dismiss", async () => {
    const user = userEvent.setup();
    const onDismissPermissionNotice = vi.fn();
    const noop = vi.fn();

    const { container, rerender } = render(
      <ClipboardSuggestionBanner
        enabled={false}
        suggestion={SAMPLE_SUGGESTION}
        permissionState="granted"
        onUseSuggestion={noop}
        onDismissSuggestion={noop}
        onRetryPermission={noop}
        onDismissPermissionNotice={onDismissPermissionNotice}
        onDisableWatcher={noop}
      />,
    );

    expect(container.firstChild).toBeNull();

    rerender(
      <ClipboardSuggestionBanner
        enabled={true}
        suggestion={null}
        permissionState="unsupported"
        onUseSuggestion={noop}
        onDismissSuggestion={noop}
        onRetryPermission={noop}
        onDismissPermissionNotice={onDismissPermissionNotice}
        onDisableWatcher={noop}
      />,
    );

    expect(
      screen.getByText(/pembacaan clipboard otomatis tidak tersedia/i),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: /coba lagi/i }),
    ).not.toBeInTheDocument();

    const notice = screen.getByRole("status", {
      name: /status izin clipboard/i,
    });
    fireEvent.keyDown(notice, { key: "Escape" });
    expect(onDismissPermissionNotice).toHaveBeenCalledTimes(1);

    await user.click(
      screen.getByRole("button", { name: /tutup peringatan izin clipboard/i }),
    );
    expect(onDismissPermissionNotice).toHaveBeenCalledTimes(2);
  });
});

describe("KeyboardShortcutsModal", () => {
  it("menampilkan daftar pintasan saat terbuka dan menutup dengan tombol Escape maupun ?", () => {
    const onClose = vi.fn();
    render(<KeyboardShortcutsModal open={true} onClose={onClose} />);

    expect(
      screen.getByRole("dialog", { name: /pintasan keyboard & aksesibilitas/i }),
    ).toBeInTheDocument();
    expect(screen.getByText("Buka tab Download")).toBeInTheDocument();
    expect(screen.getByText("Buka tab Pengaturan")).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(1);

    fireEvent.keyDown(window, { key: "?" });
    expect(onClose).toHaveBeenCalledTimes(2);
  });
});
