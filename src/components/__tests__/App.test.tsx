import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import App from "../../App";

describe("Simpan minimalist single-window UI", () => {
  it("renders the top toolbar, empty state, and bottom Save to bar", () => {
    render(<App />);

    expect(
      screen.getByPlaceholderText("Paste a video link here"),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Download" }),
    ).toBeInTheDocument();
    expect(screen.getByText("No downloads yet")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Paste a video link above and press Download to choose the quality.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByText("Save to")).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Open download folder" }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Change download folder" }),
    ).toBeInTheDocument();
  });

  it("shows an inline error tip when submitting an unsupported URL", async () => {
    const user = userEvent.setup();
    render(<App />);

    const input = screen.getByPlaceholderText("Paste a video link here");
    await user.type(input, "https://example.com/not-a-supported-site");
    await user.click(screen.getByRole("button", { name: "Download" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(/example\.com/i);
  });

  it("opens the quality modal on a valid URL and adds a download card when chosen", async () => {
    const user = userEvent.setup();
    render(<App />);

    const input = screen.getByPlaceholderText("Paste a video link here");
    await user.type(input, "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
    await user.click(screen.getByRole("button", { name: "Download" }));

    expect(
      await screen.findByRole("dialog", { name: "Download options" }),
    ).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "Videos" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "Audio" })).toBeInTheDocument();

    // Switch to Audio tab and pick first Download action
    await user.click(screen.getByRole("tab", { name: "Audio" }));
    const modalDownloadBtns = screen.getAllByRole("button", {
      name: "Download",
    });
    // Button 0 is the top toolbar Download button; buttons 1+ are inside the modal
    await user.click(modalDownloadBtns[1]);

    await waitFor(() => {
      expect(
        screen.queryByRole("dialog", { name: "Download options" }),
      ).not.toBeInTheDocument();
    });
    expect(screen.queryByText("No downloads yet")).not.toBeInTheDocument();
  });

  it("opens History popover, Settings modal, Batch modal, and Platforms modal from toolbar icons", async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.click(screen.getByRole("button", { name: "History" }));
    expect(
      screen.getByRole("dialog", { name: "Download history" }),
    ).toBeInTheDocument();
    await user.keyboard("{Escape}");

    await user.click(screen.getByRole("button", { name: "Settings" }));
    expect(
      screen.getByRole("dialog", { name: "Settings" }),
    ).toBeInTheDocument();
    await user.keyboard("{Escape}");

    await user.click(screen.getByRole("button", { name: "Batch download" }));
    expect(
      screen.getByRole("dialog", { name: "Batch download" }),
    ).toBeInTheDocument();
    await user.keyboard("{Escape}");

    await user.click(
      screen.getByRole("button", { name: "Supported platforms" }),
    );
    expect(
      screen.getByRole("dialog", { name: "Supported platforms" }),
    ).toBeInTheDocument();
  });
});
