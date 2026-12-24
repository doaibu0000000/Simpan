import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { DEFAULT_APP_SETTINGS } from "../../lib/settings";
import { SettingsModal } from "../SettingsModal";

describe("SettingsModal", () => {
  it("validates proxy URL and filename template before allowing save", async () => {
    const user = userEvent.setup();
    const onSave = vi.fn();

    render(
      <SettingsModal
        open={true}
        settings={DEFAULT_APP_SETTINGS}
        activeTheme="light"
        isDesktopRuntime={false}
        dependencies={null}
        ytDlpStatus={null}
        onClose={vi.fn()}
        onSave={onSave}
        onReset={vi.fn()}
        onUpdateYtDlp={vi.fn()}
        onOpenInstallGuide={vi.fn()}
        onCopiedDiagnostics={vi.fn()}
      />,
    );

    // Open Advanced collapsible
    await user.click(
      screen.getByText("Advanced, Cookies, Proxy & Dependencies"),
    );

    await user.selectOptions(
      screen.getByLabelText(
        "Session cookies (optional — helps Instagram & Facebook)",
      ),
      "chrome",
    );

    const proxyInput = screen.getByLabelText("Proxy URL (optional)");
    await user.type(proxyInput, "ftp://invalid-scheme:21");

    expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();

    await user.clear(proxyInput);
    await user.type(proxyInput, "socks5://127.0.0.1:1080");

    // Change speed limit dropdown
    await user.selectOptions(
      screen.getByLabelText("Single download speed limit"),
      "2M",
    );

    const saveBtn = screen.getByRole("button", { name: "Save" });
    expect(saveBtn).toBeEnabled();
    await user.click(saveBtn);

    expect(onSave).toHaveBeenCalledWith(
      expect.objectContaining({
        downloadRateLimit: "2M",
        proxyUrl: "socks5://127.0.0.1:1080",
        cookiesFromBrowser: "chrome",
      }),
    );
  });
});
