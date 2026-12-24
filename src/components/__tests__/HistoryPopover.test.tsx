import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { buildInitialPreviewHistory } from "../../lib/previewFixtures";
import { HistoryPopover } from "../HistoryPopover";

describe("HistoryPopover", () => {
  it("shows empty copy when history is empty", () => {
    render(
      <HistoryPopover
        open={true}
        entries={[]}
        onClose={vi.fn()}
        onSelectUrl={vi.fn()}
        onRevealEntry={vi.fn()}
        onDeleteEntry={vi.fn()}
        onClearAll={vi.fn()}
      />,
    );

    expect(screen.getByText("History is empty")).toBeInTheDocument();
  });

  it("filters entries and triggers onSelectUrl when an item is clicked", async () => {
    const user = userEvent.setup();
    const entries = buildInitialPreviewHistory();
    const onSelectUrl = vi.fn();
    const onClose = vi.fn();

    render(
      <HistoryPopover
        open={true}
        entries={entries}
        onClose={onClose}
        onSelectUrl={onSelectUrl}
        onRevealEntry={vi.fn()}
        onDeleteEntry={vi.fn()}
        onClearAll={vi.fn()}
      />,
    );

    await user.type(
      screen.getByPlaceholderText("Search links or titles..."),
      "Tauri",
    );
    await user.click(
      screen.getByText(
        "Membangun Aplikasi Desktop Modern dengan Tauri v2 & Rust",
      ),
    );

    expect(onSelectUrl).toHaveBeenCalledWith(
      "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
    );
    expect(onClose).toHaveBeenCalled();
  });
});
