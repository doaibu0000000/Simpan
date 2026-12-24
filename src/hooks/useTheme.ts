import { useCallback, useEffect, useRef, useState } from "react";

export type ThemeMode = "dark" | "light";

export const THEME_STORAGE_KEY = "simpan-theme-alurstudio";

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
 * Defaults to AlurStudio's eye-friendly dark charcoal & cyan palette unless
 * the user explicitly selects light mode.
 */
export function detectPreferredTheme(): ThemeMode {
  return "dark";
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
