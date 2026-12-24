import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import {
  isEditableEventTarget,
  useKeyboardShortcuts,
  type UseKeyboardShortcutsOptions,
} from "../useKeyboardShortcuts";

function ShortcutHarness(
  props: UseKeyboardShortcutsOptions & { renderBlockingDialog?: boolean },
) {
  useKeyboardShortcuts({
    isModalOpen: props.isModalOpen,
    onSelectTab: props.onSelectTab,
    onGlobalPaste: props.onGlobalPaste,
    onFocusPrimaryInput: props.onFocusPrimaryInput,
    onToggleShortcutsModal: props.onToggleShortcutsModal,
    onEscape: props.onEscape,
  });

  return (
    <div>
      <button type="button">Aksi Biasa</button>
      <input aria-label="Kolom Teks" />
      <textarea aria-label="Area Teks" />
      <div
        data-testid="editable-div"
        contentEditable
        suppressContentEditableWarning
      >
        Edit
      </div>
      {props.renderBlockingDialog ? (
        <div role="dialog" aria-modal="true">
          Modal Aktif
        </div>
      ) : null}
    </div>
  );
}

describe("useKeyboardShortcuts", () => {
  it("memicu pindah tab Ctrl+1..4, fokus input Ctrl+K & /, bantuan Ctrl+/ & ?, paste global Ctrl+V, dan Escape", () => {
    const onSelectTab = vi.fn();
    const onGlobalPaste = vi.fn();
    const onFocusPrimaryInput = vi.fn();
    const onToggleShortcutsModal = vi.fn();
    const onEscape = vi.fn();

    render(
      <ShortcutHarness
        onSelectTab={onSelectTab}
        onGlobalPaste={onGlobalPaste}
        onFocusPrimaryInput={onFocusPrimaryInput}
        onToggleShortcutsModal={onToggleShortcutsModal}
        onEscape={onEscape}
      />,
    );

    fireEvent.keyDown(window, { key: "1", ctrlKey: true });
    fireEvent.keyDown(window, { key: "2", ctrlKey: true });
    fireEvent.keyDown(window, { key: "3", metaKey: true });
    fireEvent.keyDown(window, { key: "4", ctrlKey: true });

    expect(onSelectTab.mock.calls).toEqual([
      ["download"],
      ["queue"],
      ["history"],
      ["settings"],
    ]);

    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    fireEvent.keyDown(window, { key: "/" });
    expect(onFocusPrimaryInput).toHaveBeenCalledTimes(2);

    fireEvent.keyDown(window, { key: "/", ctrlKey: true });
    fireEvent.keyDown(window, { key: "?" });
    expect(onToggleShortcutsModal).toHaveBeenCalledTimes(2);

    fireEvent.keyDown(window, { key: "v", ctrlKey: true });
    expect(onGlobalPaste).toHaveBeenCalledTimes(1);

    fireEvent.keyDown(window, { key: "Escape" });
    expect(onEscape).toHaveBeenCalledTimes(1);
  });

  it("tidak membajak pengetikan ketika fokus berada pada input, textarea, atau elemen contentEditable", () => {
    const onSelectTab = vi.fn();
    const onGlobalPaste = vi.fn();
    const onFocusPrimaryInput = vi.fn();
    const onToggleShortcutsModal = vi.fn();
    const onEscape = vi.fn();

    render(
      <ShortcutHarness
        onSelectTab={onSelectTab}
        onGlobalPaste={onGlobalPaste}
        onFocusPrimaryInput={onFocusPrimaryInput}
        onToggleShortcutsModal={onToggleShortcutsModal}
        onEscape={onEscape}
      />,
    );

    const input = screen.getByLabelText("Kolom Teks");
    const textarea = screen.getByLabelText("Area Teks");
    const editableDiv = screen.getByTestId("editable-div");

    expect(isEditableEventTarget(input)).toBe(true);
    expect(isEditableEventTarget(textarea)).toBe(true);
    expect(isEditableEventTarget(editableDiv)).toBe(true);
    expect(
      isEditableEventTarget(screen.getByRole("button", { name: "Aksi Biasa" })),
    ).toBe(false);

    // Trigger semua pintasan saat target adalah <input>
    fireEvent.keyDown(input, { key: "1", ctrlKey: true });
    fireEvent.keyDown(input, { key: "k", ctrlKey: true });
    fireEvent.keyDown(input, { key: "v", ctrlKey: true });
    fireEvent.keyDown(input, { key: "/" });
    fireEvent.keyDown(input, { key: "?" });
    fireEvent.keyDown(input, { key: "Escape" });

    // Trigger pintasan saat target adalah <textarea>
    fireEvent.keyDown(textarea, { key: "2", ctrlKey: true });
    fireEvent.keyDown(textarea, { key: "?" });
    fireEvent.keyDown(textarea, { key: "/" });

    // Trigger pintasan saat target adalah contentEditable
    fireEvent.keyDown(editableDiv, { key: "3", ctrlKey: true });
    fireEvent.keyDown(editableDiv, { key: "?" });

    expect(onSelectTab).not.toHaveBeenCalled();
    expect(onGlobalPaste).not.toHaveBeenCalled();
    expect(onFocusPrimaryInput).not.toHaveBeenCalled();
    expect(onToggleShortcutsModal).not.toHaveBeenCalled();
    expect(onEscape).not.toHaveBeenCalled();
  });

  it("menonaktifkan seluruh pintasan global saat isModalOpen=true atau dialog aria-modal aktif di DOM", () => {
    const onSelectTab = vi.fn();
    const onGlobalPaste = vi.fn();
    const onFocusPrimaryInput = vi.fn();
    const onToggleShortcutsModal = vi.fn();
    const onEscape = vi.fn();

    const { rerender } = render(
      <ShortcutHarness
        isModalOpen
        onSelectTab={onSelectTab}
        onGlobalPaste={onGlobalPaste}
        onFocusPrimaryInput={onFocusPrimaryInput}
        onToggleShortcutsModal={onToggleShortcutsModal}
        onEscape={onEscape}
      />,
    );

    fireEvent.keyDown(window, { key: "1", ctrlKey: true });
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    fireEvent.keyDown(window, { key: "?" });
    fireEvent.keyDown(window, { key: "Escape" });

    // Juga cek deteksi otomatis DOM [role="dialog"][aria-modal="true"] walau isModalOpen=false
    rerender(
      <ShortcutHarness
        isModalOpen={false}
        renderBlockingDialog
        onSelectTab={onSelectTab}
        onGlobalPaste={onGlobalPaste}
        onFocusPrimaryInput={onFocusPrimaryInput}
        onToggleShortcutsModal={onToggleShortcutsModal}
        onEscape={onEscape}
      />,
    );

    fireEvent.keyDown(window, { key: "2", ctrlKey: true });
    fireEvent.keyDown(window, { key: "/" });
    fireEvent.keyDown(window, { key: "Escape" });

    expect(onSelectTab).not.toHaveBeenCalled();
    expect(onGlobalPaste).not.toHaveBeenCalled();
    expect(onFocusPrimaryInput).not.toHaveBeenCalled();
    expect(onToggleShortcutsModal).not.toHaveBeenCalled();
    expect(onEscape).not.toHaveBeenCalled();
  });
});
