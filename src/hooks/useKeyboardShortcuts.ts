import { useEffect } from "react";
import type { AppTabId } from "../components/navigation";

const TAB_SHORTCUT_ORDER: readonly AppTabId[] = [
  "download",
  "queue",
  "history",
  "settings",
];

/**
 * Mendeteksi apakah aplikasi sedang berjalan pada perangkat Apple (macOS/iOS)
 * agar label tombol pintasan menampilkan `⌘` alih-alih `Ctrl`.
 */
export function isApplePlatform(): boolean {
  if (typeof navigator === "undefined") {
    return false;
  }
  const platform =
    (navigator as Navigator & { userAgentData?: { platform?: string } })
      .userAgentData?.platform ??
    navigator.platform ??
    navigator.userAgent ??
    "";
  return /mac|iphone|ipad|ipod/i.test(platform);
}

/**
 * Mengembalikan label tombol modifier utama sesuai sistem operasi (`⌘` atau `Ctrl`).
 */
export function getPrimaryModifierLabel(): "⌘" | "Ctrl" {
  return isApplePlatform() ? "⌘" : "Ctrl";
}

/**
 * Memeriksa apakah target event sedang berada pada elemen input/editor teks
 * sehingga pintasan global tidak boleh membajak pengetikan pengguna.
 */
export function isEditableEventTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) {
    return false;
  }

  const tagName = target.tagName;
  if (
    tagName === "INPUT" ||
    tagName === "TEXTAREA" ||
    tagName === "SELECT"
  ) {
    return true;
  }

  if (target.isContentEditable) {
    return true;
  }

  return Boolean(target.closest('[contenteditable="true"], [contenteditable=""]'));
}

function hasBlockingModalDialog(): boolean {
  if (typeof document === "undefined") {
    return false;
  }
  return Boolean(document.querySelector('[role="dialog"][aria-modal="true"]'));
}

export interface UseKeyboardShortcutsOptions {
  /** Nonaktifkan pintasan global saat modal atau dialog sedang terbuka. */
  isModalOpen?: boolean;
  /** Pindah tab melalui `Ctrl/Cmd + 1..4`. */
  onSelectTab: (tab: AppTabId) => void;
  /** Aksi tempel global `Ctrl/Cmd + V` di luar kolom teks. */
  onGlobalPaste: () => void;
  /** Fokus cepat ke kolom URL (Download) atau kolom pencarian (Riwayat) via `Ctrl/Cmd + K` atau `/`. */
  onFocusPrimaryInput: () => void;
  /** Buka/tutup modal ringkasan pintasan keyboard via `Ctrl/Cmd + /` atau `?`. */
  onToggleShortcutsModal: () => void;
  /** Callback opsional saat `Escape` ditekan tanpa modal terbuka. */
  onEscape?: () => void;
}

/**
 * Hook pintasan keyboard global Simpan dengan penjagaan keamanan ketat:
 * - Tidak pernah membajak pengetikan saat fokus di `<input>`, `<textarea>`, `<select>`,
 *   `contentEditable`, atau selama komposisi IME.
 * - Otomatis menjeda pintasan global saat modal (`aria-modal="true"`) sedang aktif
 *   kecuali penanganan `Escape` yang diserahkan ke modal terkait.
 */
export function useKeyboardShortcuts({
  isModalOpen = false,
  onSelectTab,
  onGlobalPaste,
  onFocusPrimaryInput,
  onToggleShortcutsModal,
  onEscape,
}: UseKeyboardShortcutsOptions): void {
  useEffect(() => {
    function handleKeyDown(event: KeyboardEvent) {
      if (event.isComposing || event.defaultPrevented) {
        return;
      }

      const modalActive = isModalOpen || hasBlockingModalDialog();
      if (modalActive) {
        // Biarkan modal aktif menangani `Escape` dan focus trap `Tab` sendiri.
        return;
      }

      const isEditable = isEditableEventTarget(event.target);

      if (event.key === "Escape") {
        if (!isEditable && onEscape) {
          onEscape();
        }
        return;
      }

      // Jangan membajak pengetikan saat pengguna sedang berada di elemen input/editor.
      if (isEditable) {
        return;
      }

      const primaryMod = event.ctrlKey || event.metaKey;
      const lowerKey = event.key.toLowerCase();

      // Ctrl/Cmd + 1..4 -> Pindah cepat ke tab Download, Antrean, Riwayat, Pengaturan
      if (primaryMod && !event.altKey && !event.shiftKey) {
        if (
          event.key === "1" ||
          event.key === "2" ||
          event.key === "3" ||
          event.key === "4"
        ) {
          const tabIndex = Number(event.key) - 1;
          const targetTab = TAB_SHORTCUT_ORDER[tabIndex];
          if (targetTab) {
            event.preventDefault();
            onSelectTab(targetTab);
          }
          return;
        }

        // Ctrl/Cmd + V di luar kolom teks -> Pindah ke Download, fokus input & tempel clipboard
        if (lowerKey === "v") {
          event.preventDefault();
          onGlobalPaste();
          return;
        }

        // Ctrl/Cmd + K -> Fokus cepat kolom URL atau pencarian Riwayat
        if (lowerKey === "k") {
          event.preventDefault();
          onFocusPrimaryInput();
          return;
        }

        // Ctrl/Cmd + / -> Buka/tutup modal pintasan keyboard
        if (event.key === "/") {
          event.preventDefault();
          onToggleShortcutsModal();
          return;
        }
      }

      // Pintasan tanpa modifier di luar kolom input
      if (!primaryMod && !event.altKey) {
        // `/` -> Fokus cepat kolom URL (Download) atau pencarian (Riwayat)
        if (event.key === "/" && !event.shiftKey) {
          event.preventDefault();
          onFocusPrimaryInput();
          return;
        }

        // `?` -> Buka/tutup modal ringkasan pintasan keyboard
        if (event.key === "?") {
          event.preventDefault();
          onToggleShortcutsModal();
        }
      }
    }

    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [
    isModalOpen,
    onEscape,
    onFocusPrimaryInput,
    onGlobalPaste,
    onSelectTab,
    onToggleShortcutsModal,
  ]);
}
