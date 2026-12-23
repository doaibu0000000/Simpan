import { useEffect, useRef } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";
import {
  isTauriRuntime,
  listenDownloadProgress,
  listenDownloadStatus,
} from "../lib/tauri";
import type { DownloadProgress, DownloadStatusEvent } from "../types";

export interface UseDownloadEventsOptions {
  onProgress?: (progress: DownloadProgress) => void;
  onStatus?: (event: DownloadStatusEvent) => void;
  enabled?: boolean;
}

/**
 * Hook React untuk mendengarkan event `download://progress` dan `download://status`
 * dari Tauri Emitter dengan pembersihan otomatis aman saat unmount.
 */
export function useDownloadEvents({
  onProgress,
  onStatus,
  enabled = true,
}: UseDownloadEventsOptions) {
  const onProgressRef = useRef(onProgress);
  const onStatusRef = useRef(onStatus);

  useEffect(() => {
    onProgressRef.current = onProgress;
  }, [onProgress]);

  useEffect(() => {
    onStatusRef.current = onStatus;
  }, [onStatus]);

  useEffect(() => {
    if (!enabled || !isTauriRuntime()) {
      return;
    }

    let disposed = false;
    const unlisteners: UnlistenFn[] = [];

    async function subscribe() {
      try {
        const unlistenProgress = await listenDownloadProgress((payload) => {
          onProgressRef.current?.(payload);
        });
        if (disposed) {
          unlistenProgress();
          return;
        }
        unlisteners.push(unlistenProgress);

        const unlistenStatus = await listenDownloadStatus((payload) => {
          onStatusRef.current?.(payload);
        });
        if (disposed) {
          unlistenStatus();
          return;
        }
        unlisteners.push(unlistenStatus);
      } catch {
        // Abaikan jika runtime event tidak tersedia (mis. saat shutdown window).
      }
    }

    void subscribe();

    return () => {
      disposed = true;
      for (const unlisten of unlisteners) {
        unlisten();
      }
    };
  }, [enabled]);
}
