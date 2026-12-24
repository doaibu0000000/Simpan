import { createContext, useContext } from "react";

export type ToastTone = "success" | "error" | "warning" | "info";

export interface ToastAction {
  label: string;
  onClick: () => void | Promise<void>;
}

export interface ToastInput {
  tone: ToastTone;
  title: string;
  message?: string;
  /** Kunci deduplikasi opsional agar event yang sama tidak memunculkan toast ganda. */
  dedupeKey?: string;
  /** Durasi auto-dismiss dalam milidetik (0 = tidak otomatis hilang). */
  durationMs?: number;
  /** Tombol aksi opsional (mis. "Buka File" / "Lihat Folder"). */
  actions?: ToastAction[];
}

export interface ToastItem extends ToastInput {
  id: string;
  durationMs: number;
  createdAt: number;
}

export interface ToastContextValue {
  toasts: readonly ToastItem[];
  pushToast: (input: ToastInput) => string;
  dismissToast: (id: string) => void;
  clearToasts: () => void;
}

export const ToastContext = createContext<ToastContextValue | null>(null);

/**
 * Mengakses API notifikasi toast global (`pushToast`, `dismissToast`, `clearToasts`).
 * Harus dipanggil di dalam `<ToastProvider>`.
 */
export function useToast(): ToastContextValue {
  const ctx = useContext(ToastContext);
  if (!ctx) {
    throw new Error("useToast() harus digunakan di dalam <ToastProvider>.");
  }
  return ctx;
}
