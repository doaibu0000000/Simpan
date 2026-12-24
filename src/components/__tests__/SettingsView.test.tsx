import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { APP_DIAGNOSTIC_VERSION } from "../../lib/diagnostics";
import { ToastProvider } from "../ToastProvider";
import { SettingsView } from "../views/SettingsView";

describe("SettingsView", () => {
  beforeEach(() => {
    window.localStorage.clear();
  });

  it("memvalidasi template nama file, batas kecepatan, dan URL proxy secara ketat sebelum mengizinkan simpan", async () => {
    const user = userEvent.setup();
    render(
      <ToastProvider>
        <SettingsView activeTheme="dark" />
      </ToastProvider>,
    );

    const saveBtn = await screen.findByRole("button", {
      name: /simpan pengaturan/i,
    });
    expect(saveBtn).toBeDisabled();

    // 1. Template nama file berbahaya (path traversal) -> tampilkan error & tombol simpan tetap nonaktif
    const templateInput = screen.getByRole("textbox", {
      name: /template nama file/i,
    });
    await user.clear(templateInput);
    await user.type(templateInput, "../evil.%(ext)s");
    expect(templateInput).toHaveAttribute("aria-invalid", "true");
    expect(screen.getByText(/path traversal/i)).toBeInTheDocument();
    expect(saveBtn).toBeDisabled();

    // Kembalikan via chip preset valid
    await user.click(screen.getByRole("button", { name: "Kreator - Judul" }));
    expect(templateInput).toHaveAttribute("aria-invalid", "false");
    expect(saveBtn).toBeEnabled();

    // 2. Rate limit tidak valid (0M) -> nonaktifkan simpan
    const rateInput = screen.getByRole("textbox", {
      name: /batas kecepatan unduhan/i,
    });
    await user.type(rateInput, "0M");
    expect(rateInput).toHaveAttribute("aria-invalid", "true");
    expect(saveBtn).toBeDisabled();

    // Pilih chip cepat 2M -> valid kembali
    await user.click(screen.getByRole("button", { name: "2M" }));
    expect(rateInput).toHaveAttribute("aria-invalid", "false");
    expect(saveBtn).toBeEnabled();

    // 3. Skema proxy ilegal (ftp://) -> nonaktifkan simpan
    const proxyInput = screen.getByRole("textbox", {
      name: /url proxy opsional/i,
    });
    await user.type(proxyInput, "ftp://127.0.0.1:21");
    expect(proxyInput).toHaveAttribute("aria-invalid", "true");
    expect(saveBtn).toBeDisabled();

    // Perbaiki ke proxy SOCKS5 valid
    await user.clear(proxyInput);
    await user.type(proxyInput, "socks5://127.0.0.1:1080");
    expect(proxyInput).toHaveAttribute("aria-invalid", "false");
    expect(saveBtn).toBeEnabled();
  });

  it("menyimpan perubahan preferensi, memanggil onSettingsChanged, dan mendukung Reset ke Default 2 langkah", async () => {
    const user = userEvent.setup();
    const onSettingsChanged = vi.fn();
    const onApplyThemePreference = vi.fn();

    render(
      <ToastProvider>
        <SettingsView
          activeTheme="dark"
          onSettingsChanged={onSettingsChanged}
          onApplyThemePreference={onApplyThemePreference}
        />
      </ToastProvider>,
    );

    const saveBtn = await screen.findByRole("button", {
      name: /simpan pengaturan/i,
    });

    // Ubah preset ke 1080p Full HD, aktifkan clipboard watcher, dan pilih tema Terang
    await user.click(screen.getByRole("radio", { name: /1080p full hd/i }));
    await user.click(
      screen.getByRole("switch", {
        name: /aktifkan detektor tautan clipboard/i,
      }),
    );
    await user.click(screen.getByRole("radio", { name: /terang/i }));
    expect(onApplyThemePreference).toHaveBeenCalledWith("light");

    expect(screen.getByText("Perubahan belum disimpan")).toBeInTheDocument();
    expect(saveBtn).toBeEnabled();

    await user.click(saveBtn);
    await waitFor(() => {
      expect(saveBtn).toBeDisabled();
    });

    expect(onSettingsChanged).toHaveBeenLastCalledWith(
      expect.objectContaining({
        defaultQualityPreset: { type: "p1080" },
        clipboardWatcherEnabled: true,
        theme: "light",
      }),
    );

    // Konfirmasi 2 langkah Reset ke Default
    await user.click(
      screen.getByRole("button", { name: /reset ke default/i }),
    );
    expect(
      screen.getByText(/kembalikan semua pengaturan ke nilai bawaan\?/i),
    ).toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: /ya, reset default/i }),
    );
    expect(onSettingsChanged).toHaveBeenLastCalledWith(
      expect.objectContaining({
        defaultQualityPreset: { type: "best" },
        clipboardWatcherEnabled: false,
        theme: null,
      }),
    );
  });

  it("tombol Batalkan mengembalikan draft dan tema ke konfigurasi tersimpan sebelumnya", async () => {
    const user = userEvent.setup();
    const onApplyThemePreference = vi.fn();

    render(
      <ToastProvider>
        <SettingsView
          activeTheme="dark"
          onApplyThemePreference={onApplyThemePreference}
        />
      </ToastProvider>,
    );

    const saveBtn = await screen.findByRole("button", {
      name: /simpan pengaturan/i,
    });
    const rateInput = screen.getByRole("textbox", {
      name: /batas kecepatan unduhan/i,
    });

    await user.click(screen.getByRole("button", { name: "5M" }));
    await user.click(screen.getByRole("radio", { name: /terang/i }));
    expect(rateInput).toHaveValue("5M");
    expect(saveBtn).toBeEnabled();

    const discardBtn = screen.getByRole("button", { name: /^batalkan$/i });
    await user.click(discardBtn);

    expect(rateInput).toHaveValue("");
    expect(saveBtn).toBeDisabled();
    expect(onApplyThemePreference).toHaveBeenLastCalledWith(null);
  });

  it("tombol Salin Info Diagnostik menyalin laporan Markdown aman ke clipboard dan menampilkan toast konfirmasi", async () => {
    const user = userEvent.setup();
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText },
    });

    render(
      <ToastProvider>
        <SettingsView activeTheme="dark" />
      </ToastProvider>,
    );

    const copyDiagBtn = await screen.findByRole("button", {
      name: /salin info diagnostik/i,
    });
    await user.click(copyDiagBtn);

    await waitFor(() => {
      expect(writeText).toHaveBeenCalledTimes(1);
    });

    const copiedReport = writeText.mock.calls[0]?.[0] as string;
    expect(copiedReport).toContain(
      `### Diagnostik Simpan v${APP_DIAGNOSTIC_VERSION}`,
    );
    expect(copiedReport).toContain("Preview Browser (Vite)");
    expect(copiedReport).toContain("Langsung (tanpa proxy)");
    expect(screen.getByText("Info Diagnostik Disalin")).toBeInTheDocument();
  });
});
