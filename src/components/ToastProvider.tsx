import {
  type FocusEvent,
  type KeyboardEvent,
  type ReactNode,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import {
  ToastContext,
  type ToastContextValue,
  type ToastInput,
  type ToastItem,
  type ToastTone,
} from "../hooks/useToast";
import {
  AlertTriangleIcon,
  CheckCircleIcon,
  CloseIcon,
  InfoCircleIcon,
} from "./Icons";

export interface ToastProviderProps {
  children: ReactNode;
  /** Batas maksimum toast yang tampil bersamaan di layar (default 4). */
  maxToasts?: number;
}

const DEFAULT_MAX_TOASTS = 4;

function defaultDurationForTone(tone: ToastTone): number {
  switch (tone) {
    case "error":
      return 6500;
    case "success":
      return 5200;
    case "warning":
      return 4500;
    case "info":
      return 4000;
  }
}

function ToastToneIcon({ tone }: { tone: ToastTone }) {
  switch (tone) {
    case "success":
      return <CheckCircleIcon className="toast-icon" />;
    case "error":
    case "warning":
      return <AlertTriangleIcon className="toast-icon" />;
    case "info":
      return <InfoCircleIcon className="toast-icon" />;
  }
}

interface ToastCardProps {
  toast: ToastItem;
  onDismiss: (id: string) => void;
}

function ToastCard({ toast, onDismiss }: ToastCardProps) {
  const [isPaused, setIsPaused] = useState(false);
  const [busyActionIdx, setBusyActionIdx] = useState<number | null>(null);

  const remainingRef = useRef<number>(toast.durationMs);
  const startedAtRef = useRef<number>(Date.now());
  const timerRef = useRef<number | null>(null);

  useEffect(() => {
    remainingRef.current = toast.durationMs;
  }, [toast.durationMs, toast.createdAt]);

  useEffect(() => {
    if (toast.durationMs <= 0 || isPaused) {
      return;
    }

    startedAtRef.current = Date.now();
    const waitMs = Math.max(250, remainingRef.current);
    const id = window.setTimeout(() => {
      onDismiss(toast.id);
    }, waitMs);
    timerRef.current = id;

    return () => {
      if (timerRef.current != null) {
        window.clearTimeout(timerRef.current);
        timerRef.current = null;
      }
      const elapsed = Date.now() - startedAtRef.current;
      remainingRef.current = Math.max(400, remainingRef.current - elapsed);
    };
  }, [toast.id, toast.durationMs, toast.createdAt, isPaused, onDismiss]);

  function handleBlur(event: FocusEvent<HTMLDivElement>) {
    if (!event.currentTarget.contains(event.relatedTarget as Node | null)) {
      setIsPaused(false);
    }
  }

  function handleKeyDown(event: KeyboardEvent<HTMLDivElement>) {
    if (event.key === "Escape") {
      event.stopPropagation();
      onDismiss(toast.id);
    }
  }

  async function handleActionClick(
    index: number,
    callback: () => void | Promise<void>,
  ) {
    setBusyActionIdx(index);
    try {
      await callback();
    } catch {
      // Penanganan error spesifik dilakukan oleh pemanggil aksi.
    } finally {
      setBusyActionIdx(null);
    }
  }

  const isAssertive = toast.tone === "error";
  const role =
    toast.tone === "error" || toast.tone === "warning" ? "alert" : "status";

  return (
    <div
      className={`toast-card is-${toast.tone}`}
      role={role}
      aria-live={isAssertive ? "assertive" : "polite"}
      aria-atomic="true"
      onMouseEnter={() => setIsPaused(true)}
      onMouseLeave={() => setIsPaused(false)}
      onFocus={() => setIsPaused(true)}
      onBlur={handleBlur}
      onKeyDown={handleKeyDown}
    >
      <div className="toast-icon-wrap" aria-hidden="true">
        <ToastToneIcon tone={toast.tone} />
      </div>

      <div className="toast-body">
        <div className="toast-title-row">
          <strong className="toast-title">{toast.title}</strong>
        </div>

        {toast.message ? <p className="toast-message">{toast.message}</p> : null}

        {toast.actions && toast.actions.length > 0 ? (
          <div className="toast-actions">
            {toast.actions.map((action, index) => (
              <button
                key={`${action.label}-${index}`}
                type="button"
                className="toast-action-btn"
                disabled={busyActionIdx !== null}
                onClick={() => void handleActionClick(index, action.onClick)}
              >
                {action.label}
              </button>
            ))}
          </div>
        ) : null}
      </div>

      <button
        type="button"
        className="icon-btn toast-close-btn"
        onClick={() => onDismiss(toast.id)}
        aria-label={`Tutup notifikasi: ${toast.title}`}
        title="Tutup"
      >
        <CloseIcon className="btn-icon-sm" />
      </button>
    </div>
  );
}

export function ToastProvider({
  children,
  maxToasts = DEFAULT_MAX_TOASTS,
}: ToastProviderProps) {
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const seqRef = useRef(0);
  const dedupeIdMapRef = useRef<Map<string, string>>(new Map());

  const dismissToast = useCallback((id: string) => {
    for (const [key, mappedId] of dedupeIdMapRef.current.entries()) {
      if (mappedId === id) {
        dedupeIdMapRef.current.delete(key);
      }
    }
    setToasts((prev) => prev.filter((item) => item.id !== id));
  }, []);

  const clearToasts = useCallback(() => {
    dedupeIdMapRef.current.clear();
    setToasts([]);
  }, []);

  const pushToast = useCallback(
    (input: ToastInput): string => {
      const durationMs =
        input.durationMs !== undefined
          ? Math.max(0, input.durationMs)
          : defaultDurationForTone(input.tone);
      const createdAt = Date.now();
      const existingMappedId = input.dedupeKey
        ? dedupeIdMapRef.current.get(input.dedupeKey)
        : undefined;
      const resolvedId =
        existingMappedId ?? `toast-${createdAt}-${++seqRef.current}`;

      if (input.dedupeKey) {
        dedupeIdMapRef.current.set(input.dedupeKey, resolvedId);
      }

      setToasts((prev) => {
        const existingIndex = input.dedupeKey
          ? prev.findIndex((item) => item.dedupeKey === input.dedupeKey)
          : -1;

        const nextItem: ToastItem = {
          ...input,
          id: resolvedId,
          durationMs,
          createdAt,
        };

        const withoutDup =
          existingIndex !== -1
            ? prev.filter((_, idx) => idx !== existingIndex)
            : prev;

        const nextList = [...withoutDup, nextItem];
        if (nextList.length > maxToasts) {
          const evicted = nextList.slice(0, nextList.length - maxToasts);
          for (const item of evicted) {
            if (item.dedupeKey) {
              dedupeIdMapRef.current.delete(item.dedupeKey);
            }
          }
          return nextList.slice(nextList.length - maxToasts);
        }
        return nextList;
      });

      return resolvedId;
    },
    [maxToasts],
  );

  const contextValue = useMemo<ToastContextValue>(
    () => ({
      toasts,
      pushToast,
      dismissToast,
      clearToasts,
    }),
    [toasts, pushToast, dismissToast, clearToasts],
  );

  return (
    <ToastContext.Provider value={contextValue}>
      {children}

      {toasts.length > 0 ? (
        <section
          className="toast-viewport"
          aria-label="Notifikasi aplikasi"
        >
          {toasts.map((toast) => (
            <ToastCard
              key={toast.id}
              toast={toast}
              onDismiss={dismissToast}
            />
          ))}
        </section>
      ) : null}
    </ToastContext.Provider>
  );
}
