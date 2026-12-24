import { useCallback, useEffect, useRef, useState } from "react";

export type ThemeMode = "dark" | "light";

export const THEME_STORAGE_KEY = "simpan-theme";

function isValidThemeMode(value: string | null): value is ThemeMode {
  return value === "dark" || value === "light";
}

/**
 * Membaca preferensi tema yang tersimpan di `localStorage` secara aman.
 */
export function readStoredTheme(): ThemeMode | null {
  if (typeof window === "undefined") {
    return null;
  }

  try {
    const raw = window.localStorage.getItem(THEME_STORAGE_KEY);
    return isValidThemeMode(raw) ? raw : null;
  } catch {
    return null;
  }
}

/**
 * Mendeteksi preferensi tema sistem melalui `prefers-color-scheme` dengan fallback `dark`.
 */
export function detectPreferredTheme(): ThemeMode {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
    return "dark";
  }

  try {
    return window.matchMedia("(prefers-color-scheme: light)").matches
      ? "light"
      : "dark";
  } catch {
    return "dark";
  }
}

/**
 * Menentukan tema awal: prioritas `localStorage`, lalu preferensi sistem, lalu default `dark`.
 */
export function resolveInitialTheme(): ThemeMode {
  return readStoredTheme() ?? detectPreferredTheme();
}

/**
 * Menerapkan atribut `data-theme` dan `color-scheme` ke elemen root dokumen.
 */
export function applyThemeToDocument(theme: ThemeMode): void {
  if (typeof document === "undefined") {
    return;
  }

  document.documentElement.dataset.theme = theme;
  document.documentElement.style.colorScheme = theme;
}

/**
 * Hook pengelolaan tema terang/gelap dengan persistensi `localStorage`
 * serta dukungan mode otomatis mengikuti sistem (`null`).
 */
export function useTheme() {
  const [theme, setThemeState] = useState<ThemeMode>(() => resolveInitialTheme());
  const followsSystemRef = useRef<boolean>(readStoredTheme() === null);

  useEffect(() => {
    applyThemeToDocument(theme);

    try {
      if (followsSystemRef.current) {
        window.localStorage.removeItem(THEME_STORAGE_KEY);
      } else {
        window.localStorage.setItem(THEME_STORAGE_KEY, theme);
      }
    } catch {
      // Abaikan jika penyimpanan lokal dibatasi oleh lingkungan runtime.
    }
  }, [theme]);

  useEffect(() => {
    function handleStorage(event: StorageEvent) {
      if (event.key !== THEME_STORAGE_KEY) return;
      if (isValidThemeMode(event.newValue)) {
        followsSystemRef.current = false;
        setThemeState(event.newValue);
      } else if (event.newValue === null) {
        followsSystemRef.current = true;
        setThemeState(detectPreferredTheme());
      }
    }

    window.addEventListener("storage", handleStorage);
    return () => window.removeEventListener("storage", handleStorage);
  }, []);

  useEffect(() => {
    if (
      typeof window === "undefined" ||
      typeof window.matchMedia !== "function"
    ) {
      return;
    }

    const mediaQuery = window.matchMedia("(prefers-color-scheme: light)");
    const handleSystemChange = (event: MediaQueryListEvent) => {
      if (followsSystemRef.current) {
        setThemeState(event.matches ? "light" : "dark");
      }
    };

    mediaQuery.addEventListener?.("change", handleSystemChange);
    return () => {
      mediaQuery.removeEventListener?.("change", handleSystemChange);
    };
  }, []);

  const setTheme = useCallback((nextTheme: ThemeMode) => {
    followsSystemRef.current = false;
    setThemeState(nextTheme);
  }, []);

  const applyThemePreference = useCallback((pref: ThemeMode | null) => {
    if (pref === null) {
      followsSystemRef.current = true;
      try {
        window.localStorage.removeItem(THEME_STORAGE_KEY);
      } catch {
        // Abaikan bila storage terbatas.
      }
      setThemeState(detectPreferredTheme());
      return;
    }

    followsSystemRef.current = false;
    setThemeState(pref);
  }, []);

  const toggleTheme = useCallback(() => {
    followsSystemRef.current = false;
    setThemeState((current) => (current === "dark" ? "light" : "dark"));
  }, []);

  return {
    theme,
    isDark: theme === "dark",
    isLight: theme === "light",
    setTheme,
    applyThemePreference,
    toggleTheme,
  };
}
