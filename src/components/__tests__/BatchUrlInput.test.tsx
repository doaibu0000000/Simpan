import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import type { Platform } from "../../types";
import {
  BatchUrlInput,
  type BatchEnqueueSubmission,
} from "../BatchUrlInput";

function ControlledBatchUrlInput({
  initialValue = "",
  onSubmitBatch = vi.fn(),
  onDetectedPlatformsChange = vi.fn(),
  isDesktopRuntime = true,
}: {
  initialValue?: string;
  onSubmitBatch?: (submission: BatchEnqueueSubmission) => void;
  onDetectedPlatformsChange?: (platforms: Platform[]) => void;
  isDesktopRuntime?: boolean;
}) {
  const [value, setValue] = useState(initialValue);
  return (
    <BatchUrlInput
      value={value}
      onChange={setValue}
      onSubmitBatch={onSubmitBatch}
      onDetectedPlatformsChange={onDetectedPlatformsChange}
      isDesktopRuntime={isDesktopRuntime}
    />
  );
}

describe("BatchUrlInput", () => {
  it("mem-parsing daftar multi-baris lintas platform dengan komentar #, duplikat, dan URL tidak valid lalu mengirim submission preset terpilih", async () => {
    const user = userEvent.setup();
    const onSubmitBatch = vi.fn();
    const onDetectedPlatformsChange = vi.fn();

    const batchText = [
      "# Daftar unduhan publik",
      "https://youtu.be/dQw4w9WgXcQ",
      "https://www.youtube.com/watch?v=dQw4w9WgXcQ&si=tracking123",
      "https://www.tiktok.com/@kreator/video/7345678901234567890",
      "https://example.com/bukan-platform-didukung",
    ].join("\n");

    render(
      <ControlledBatchUrlInput
        initialValue={batchText}
        onSubmitBatch={onSubmitBatch}
        onDetectedPlatformsChange={onDetectedPlatformsChange}
      />,
    );

    // Tunggu debounce 220ms selesai mem-parsing
    expect(await screen.findByText("2 Siap Diantrekan")).toBeInTheDocument();
    expect(screen.getByText("1 Duplikat dilewati")).toBeInTheDocument();
    expect(screen.getByText("1 Tidak valid")).toBeInTheDocument();
    expect(screen.getByText("YouTube (1)")).toBeInTheDocument();
    expect(screen.getByText("TikTok (1)")).toBeInTheDocument();

    // Detail baris yang tidak valid ditampilkan
    const alertBox = screen.getByRole("alert");
    expect(within(alertBox).getByText("Baris #5")).toBeInTheDocument();
    expect(
      within(alertBox).getByText("https://example.com/bukan-platform-didukung"),
    ).toBeInTheDocument();

    expect(onDetectedPlatformsChange).toHaveBeenCalledWith(
      expect.arrayContaining(["youtube", "tiktok"]),
    );

    // Pilih preset Audio MP3
    const presetGroup = screen.getByRole("group", {
      name: /preset kualitas batch/i,
    });
    const audioMp3Btn = within(presetGroup).getByRole("button", {
      name: "Audio MP3",
    });
    await user.click(audioMp3Btn);
    expect(audioMp3Btn).toHaveAttribute("aria-pressed", "true");

    // Submit batch
    const submitBtn = screen.getByRole("button", {
      name: /masukkan 2 tautan ke antrean/i,
    });
    expect(submitBtn).toBeEnabled();
    await user.click(submitBtn);

    expect(onSubmitBatch).toHaveBeenCalledTimes(1);
    const submission = onSubmitBatch.mock.calls[0]?.[0] as BatchEnqueueSubmission;
    expect(submission.validItems).toHaveLength(2);
    expect(submission.invalidItems).toHaveLength(1);
    expect(submission.duplicateCount).toBe(1);
    expect(submission.preset).toEqual({ type: "audio_mp3" });
    expect(submission.presetLabel).toBe("Audio MP3");
    expect(submission.extension).toBe("mp3");
    expect(submission.mode).toBe("audio");
  });

  it("mendukung tombol Bersihkan untuk mereset input, laporan, dan menonaktifkan tombol submit", async () => {
    const user = userEvent.setup();
    const onDetectedPlatformsChange = vi.fn();

    render(
      <ControlledBatchUrlInput
        initialValue="https://www.instagram.com/reel/Cx9AbC12345/"
        onDetectedPlatformsChange={onDetectedPlatformsChange}
        isDesktopRuntime={false}
      />,
    );

    expect(await screen.findByText("1 Siap Diantrekan")).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /simulasikan 1 unduhan/i }),
    ).toBeEnabled();

    await user.click(screen.getByRole("button", { name: /bersihkan/i }));

    const textarea = screen.getByRole("textbox", {
      name: /daftar tautan video publik per baris/i,
    });
    expect(textarea).toHaveValue("");
    expect(screen.queryByText("1 Siap Diantrekan")).not.toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /masukkan ke antrean/i }),
    ).toBeDisabled();
    expect(onDetectedPlatformsChange).toHaveBeenLastCalledWith([]);
  });

  it("menampilkan tombol submit nonaktif bila seluruh baris tidak valid dan mendukung tempel dari clipboard", async () => {
    const user = userEvent.setup();
    const readText = vi
      .fn()
      .mockResolvedValue("https://x.com/rustlang/status/1890123456789012345");
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { readText },
    });

    render(<ControlledBatchUrlInput initialValue="https://not-supported.invalid/video" />);

    expect(await screen.findByText("0 Siap Diantrekan")).toBeInTheDocument();
    expect(screen.getByText("1 Tidak valid")).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /masukkan ke antrean/i }),
    ).toBeDisabled();

    // Tambah Tempel tautan X yang valid dari clipboard
    await user.click(screen.getByRole("button", { name: /tambah tempel/i }));
    await waitFor(() => {
      expect(readText).toHaveBeenCalledTimes(1);
    });

    expect(await screen.findByText("1 Siap Diantrekan")).toBeInTheDocument();
    expect(screen.getByText("X (Twitter) (1)")).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /masukkan 1 tautan ke antrean/i }),
    ).toBeEnabled();
  });
});
