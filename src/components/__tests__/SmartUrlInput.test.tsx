import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { SmartUrlInput } from "../SmartUrlInput";

describe("SmartUrlInput", () => {
  it("menampilkan badge YouTube, chip Playlist, URL ternormalisasi, dan memicu onInspectMedia", async () => {
    const user = userEvent.setup();
    const onInspectMedia = vi.fn();
    const onDetectedPlatformChange = vi.fn();

    render(
      <SmartUrlInput
        onInspectMedia={onInspectMedia}
        onDetectedPlatformChange={onDetectedPlatformChange}
      />,
    );

    const input = screen.getByLabelText("Tautan video atau audio publik");
    const submitBtn = screen.getByRole("button", { name: /periksa media/i });
    expect(submitBtn).toBeDisabled();

    await user.type(
      input,
      "https://youtu.be/dQw4w9WgXcQ?list=PLSimpan2026&si=tracking",
    );

    await waitFor(() => {
      expect(screen.getByText("YouTube")).toBeInTheDocument();
    });

    expect(screen.getByText("Tautan Valid")).toBeInTheDocument();
    expect(screen.getByText("Playlist")).toBeInTheDocument();
    expect(screen.getByText("Short Link")).toBeInTheDocument();
    expect(
      screen.getByText(
        "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PLSimpan2026",
      ),
    ).toBeInTheDocument();
    expect(submitBtn).toBeEnabled();
    expect(onDetectedPlatformChange).toHaveBeenCalledWith("youtube");

    await user.click(submitBtn);
    expect(onInspectMedia).toHaveBeenCalledTimes(1);
    expect(onInspectMedia).toHaveBeenCalledWith(
      expect.objectContaining({
        platform: "youtube",
        normalizedUrl:
          "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PLSimpan2026",
        hasPlaylist: true,
        isShortLink: true,
      }),
    );
  });

  it("menampilkan badge Instagram & chip Carousel lalu mereset state saat klik Bersihkan", async () => {
    const user = userEvent.setup();
    const onDetectedPlatformChange = vi.fn();

    render(
      <SmartUrlInput onDetectedPlatformChange={onDetectedPlatformChange} />,
    );

    const input = screen.getByLabelText("Tautan video atau audio publik");
    await user.type(input, "https://www.instagram.com/p/Cx9AbC12345/?igsh=demo");

    await waitFor(() => {
      expect(screen.getByText("Instagram")).toBeInTheDocument();
    });
    expect(screen.getByText("Carousel")).toBeInTheDocument();

    const clearBtn = screen.getByRole("button", { name: /bersihkan tautan/i });
    await user.click(clearBtn);

    expect(input).toHaveValue("");
    expect(screen.queryByText("Instagram")).not.toBeInTheDocument();
    expect(onDetectedPlatformChange).toHaveBeenLastCalledWith(null);
  });

  it("menampilkan pesan error ramah untuk domain tidak didukung dan menonaktifkan tombol Periksa Media", async () => {
    const user = userEvent.setup();
    render(<SmartUrlInput />);

    const input = screen.getByLabelText("Tautan video atau audio publik");
    await user.type(input, "https://example.org/video/999");

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(/example\.org/i);
    expect(input).toHaveAttribute("aria-invalid", "true");
    expect(
      screen.getByRole("button", { name: /periksa media/i }),
    ).toBeDisabled();
  });

  it("meneruskan tempelan multi-baris ke onMultiLinePaste untuk mode Batch", () => {
    const onMultiLinePaste = vi.fn();
    render(<SmartUrlInput onMultiLinePaste={onMultiLinePaste} />);

    const input = screen.getByLabelText("Tautan video atau audio publik");
    const multiText =
      "https://youtu.be/dQw4w9WgXcQ\nhttps://vm.tiktok.com/ZM6abc123";

    fireEvent.paste(input, {
      clipboardData: {
        getData: () => multiText,
      },
    });

    expect(onMultiLinePaste).toHaveBeenCalledWith(multiText);
  });
});
