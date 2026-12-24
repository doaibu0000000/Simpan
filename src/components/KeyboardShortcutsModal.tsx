import { useEffect, useMemo, useRef } from "react";
import { getPrimaryModifierLabel } from "../hooks";
import { CloseIcon, KeyboardIcon } from "./Icons";

interface ShortcutItem {
  id: string;
  description: string;
  combos: readonly (readonly string[])[];
}

interface ShortcutGroup {
  id: string;
  title: string;
  items: readonly ShortcutItem[];
}

const FOCUSABLE_SELECTOR = [
  "a[href]",
  "button:not([disabled])",
  "input:not([disabled])",
  "select:not([disabled])",
  "textarea:not([disabled])",
  '[tabindex]:not([tabindex="-1"])',
].join(", ");

export interface KeyboardShortcutsModalProps {
  open: boolean;
  onClose: () => void;
}

export function KeyboardShortcutsModal({
  open,
  onClose,
}: KeyboardShortcutsModalProps) {
  const dialogRef = useRef<HTMLDivElement>(null);
  const closeButtonRef = useRef<HTMLButtonElement>(null);
  const modKey = useMemo(() => getPrimaryModifierLabel(), []);

  const groups = useMemo<readonly ShortcutGroup[]>(
    () => [
      {
        id: "navigation",
        title: "Navigasi Tab",
        items: [
          {
            id: "tab-download",
            description: "Buka tab Download",
            combos: [[modKey, "1"]],
          },
          {
            id: "tab-queue",
            description: "Buka tab Antrean",
            combos: [[modKey, "2"]],
          },
          {
            id: "tab-history",
            description: "Buka tab Riwayat",
            combos: [[modKey, "3"]],
          },
          {
            id: "tab-settings",
            description: "Buka tab Pengaturan",
            combos: [[modKey, "4"]],
          },
        ],
      },
      {
        id: "actions",
        title: "Aksi Cepat Unduhan & Pencarian",
        items: [
          {
            id: "global-paste",
            description:
              "Pindah ke Download, fokus kolom URL, dan tempel tautan tunggal atau daftar batch (saat di luar input)",
            combos: [[modKey, "V"]],
          },
          {
            id: "inspect-enter",
            description:
              "Periksa metadata, format kualitas, subtitle, atau playlist saat fokus di kolom URL",
            combos: [["Enter"]],
          },
          {
            id: "focus-input",
            description:
              "Fokus cepat ke kolom URL (tab Download) atau kolom pencarian (tab Riwayat)",
            combos: [[modKey, "K"], ["/"]],
          },
          {
            id: "save-settings",
            description:
              "Simpan perubahan konfigurasi lokal saat berada di tab Pengaturan",
            combos: [[modKey, "S"]],
          },
        ],
      },
      {
        id: "accessibility",
        title: "Bantuan & Aksesibilitas",
        items: [
          {
            id: "toggle-shortcuts",
            description: "Buka atau tutup daftar pintasan keyboard ini",
            combos: [[modKey, "/"], ["?"]],
          },
          {
            id: "escape-action",
            description:
              "Tutup modal aktif, bersihkan kolom input/pencarian, atau abaikan banner saran clipboard",
            combos: [["Esc"]],
          },
          {
            id: "tab-navigation",
            description:
              "Berpindah antar elemen interaktif dan membuka tautan Lewati ke konten utama",
            combos: [["Tab"], ["Shift", "Tab"]],
          },
        ],
      },
    ],
    [modKey],
  );

  useEffect(() => {
    if (!open) return;

    const previouslyFocused =
      document.activeElement instanceof HTMLElement
        ? document.activeElement
        : null;
    const previousOverflow = document.body.style.overflow;
    document.body.style.overflow = "hidden";

    const focusTimer = window.setTimeout(() => {
      closeButtonRef.current?.focus();
    }, 0);

    function handleKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
        return;
      }

      if (
        ((event.ctrlKey || event.metaKey) && !event.altKey && event.key === "/") ||
        (!event.ctrlKey && !event.metaKey && !event.altKey && event.key === "?")
      ) {
        event.preventDefault();
        onClose();
        return;
      }

      if (event.key === "Tab" && dialogRef.current) {
        const focusables = Array.from(
          dialogRef.current.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR),
        ).filter((el) => el.offsetParent !== null);

        if (focusables.length === 0) return;

        const first = focusables[0];
        const last = focusables[focusables.length - 1];
        const active = document.activeElement;

        if (event.shiftKey) {
          if (active === first || !dialogRef.current.contains(active)) {
            event.preventDefault();
            last.focus();
          }
        } else if (active === last) {
          event.preventDefault();
          first.focus();
        }
      }
    }

    window.addEventListener("keydown", handleKeyDown);

    return () => {
      window.clearTimeout(focusTimer);
      window.removeEventListener("keydown", handleKeyDown);
      document.body.style.overflow = previousOverflow;
      previouslyFocused?.focus();
    };
  }, [open, onClose]);

  if (!open) return null;

  return (
    <div
      className="modal-backdrop"
      role="presentation"
      onClick={(event) => {
        if (event.target === event.currentTarget) {
          onClose();
        }
      }}
    >
      <div
        ref={dialogRef}
        className="modal-dialog shortcuts-modal-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby="shortcuts-modal-title"
        aria-describedby="shortcuts-modal-desc"
      >
        <div className="modal-header">
          <div className="modal-title-group">
            <span className="modal-icon-badge" aria-hidden="true">
              <KeyboardIcon className="modal-icon" />
            </span>
            <div>
              <h2 id="shortcuts-modal-title" className="modal-title">
                Pintasan Keyboard &amp; Aksesibilitas
              </h2>
              <p id="shortcuts-modal-desc" className="muted">
                Navigasi seluruh tab dan alur unduhan Simpan lebih cepat tanpa
                harus melepas keyboard.
              </p>
            </div>
          </div>

          <button
            ref={closeButtonRef}
            type="button"
            className="icon-btn"
            onClick={onClose}
            aria-label="Tutup modal pintasan keyboard"
          >
            <CloseIcon className="btn-icon" />
          </button>
        </div>

        <div className="modal-body shortcuts-modal-body">
          <div className="shortcuts-group-list">
            {groups.map((group) => (
              <section
                key={group.id}
                className="shortcuts-group"
                aria-label={group.title}
              >
                <h3 className="shortcuts-group-title">{group.title}</h3>
                <ul className="shortcuts-list">
                  {group.items.map((item) => (
                    <li key={item.id} className="shortcuts-row">
                      <span className="shortcuts-desc">{item.description}</span>
                      <span className="shortcuts-combos">
                        {item.combos.map((combo, comboIdx) => (
                          <span
                            key={`${item.id}-${comboIdx}`}
                            className="shortcuts-combo-group"
                          >
                            {comboIdx > 0 ? (
                              <span className="shortcuts-or">atau</span>
                            ) : null}
                            <span className="shortcuts-keys">
                              {combo.map((keyLabel, keyIdx) => (
                                <span
                                  key={`${item.id}-${comboIdx}-${keyIdx}`}
                                  className="shortcuts-key-part"
                                >
                                  {keyIdx > 0 ? (
                                    <span className="shortcuts-plus">+</span>
                                  ) : null}
                                  <kbd className="shortcuts-kbd">{keyLabel}</kbd>
                                </span>
                              ))}
                            </span>
                          </span>
                        ))}
                      </span>
                    </li>
                  ))}
                </ul>
              </section>
            ))}
          </div>
        </div>

        <div className="modal-footer platform-matrix-footer">
          <p className="modal-tip">
            Pintasan global otomatis dijeda saat Anda mengetik di kolom input
            atau saat dialog terbuka.
          </p>
          <button type="button" className="primary-btn" onClick={onClose}>
            Tutup
          </button>
        </div>
      </div>
    </div>
  );
}
