import { getNativeWindowTheme, subscribeNativeThemeChanged } from "./tauri";

export type SystemTheme = "light" | "dark";

export function detectSystemTheme(): SystemTheme {
  if (typeof window !== "undefined" && typeof window.matchMedia === "function") {
    return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
  }
  return "light";
}

export function applySystemTheme(theme: SystemTheme): void {
  if (typeof document !== "undefined") {
    document.documentElement.setAttribute("data-theme", theme);
  }
}

export function subscribeSystemTheme(onChange: (theme: SystemTheme) => void): () => void {
  let active = true;
  const emit = (theme: SystemTheme) => {
    if (!active) return;
    applySystemTheme(theme);
    onChange(theme);
  };

  // Immediate synchronous detection from CSS media query
  emit(detectSystemTheme());

  let mql: MediaQueryList | null = null;
  let mqlHandler: ((e: MediaQueryListEvent) => void) | null = null;

  if (typeof window !== "undefined" && typeof window.matchMedia === "function") {
    mql = window.matchMedia("(prefers-color-scheme: dark)");
    mqlHandler = (e: MediaQueryListEvent) => {
      emit(e.matches ? "dark" : "light");
    };
    if (typeof mql.addEventListener === "function") {
      mql.addEventListener("change", mqlHandler);
    } else if (typeof mql.addListener === "function") {
      mql.addListener(mqlHandler);
    }
  }

  // Also synchronize with Tauri native OS window theme (Windows / macOS)
  let unlistenNative: (() => void) | undefined;
  void getNativeWindowTheme().then((nativeTheme) => {
    if (nativeTheme) {
      emit(nativeTheme);
    }
  });
  void subscribeNativeThemeChanged((nativeTheme) => {
    emit(nativeTheme);
  }).then((fn) => {
    if (!active) {
      fn();
    } else {
      unlistenNative = fn;
    }
  });

  return () => {
    active = false;
    if (mql && mqlHandler) {
      if (typeof mql.removeEventListener === "function") {
        mql.removeEventListener("change", mqlHandler);
      } else if (typeof mql.removeListener === "function") {
        mql.removeListener(mqlHandler);
      }
    }
    if (unlistenNative) {
      unlistenNative();
    }
  };
}

export function subscribeSystemAccessibilityPrefs(): () => void {
  if (
    typeof window === "undefined" ||
    typeof document === "undefined" ||
    typeof window.matchMedia !== "function"
  ) {
    return () => {};
  }

  const root = document.documentElement;
  const motionMql = window.matchMedia("(prefers-reduced-motion: reduce)");
  const transparencyMql = window.matchMedia("(prefers-reduced-transparency: reduce)");

  const sync = () => {
    root.setAttribute("data-reduced-motion", String(motionMql.matches));
    root.setAttribute("data-reduced-transparency", String(transparencyMql.matches));
  };

  sync();

  const attach = (mql: MediaQueryList) => {
    if (typeof mql.addEventListener === "function") {
      mql.addEventListener("change", sync);
    } else if (typeof mql.addListener === "function") {
      mql.addListener(sync);
    }
  };
  const detach = (mql: MediaQueryList) => {
    if (typeof mql.removeEventListener === "function") {
      mql.removeEventListener("change", sync);
    } else if (typeof mql.removeListener === "function") {
      mql.removeListener(sync);
    }
  };

  attach(motionMql);
  attach(transparencyMql);

  return () => {
    detach(motionMql);
    detach(transparencyMql);
  };
}

export function formatInsightCycleLabel(days?: number): string {
  const safeDays = Number.isFinite(days) && (days as number) >= 1 ? Math.round(days as number) : 7;
  if (safeDays === 1) return "每天";
  if (safeDays === 7) return "每周（每 7 天）";
  if (safeDays === 14) return "每两周（每 14 天）";
  if (safeDays === 30) return "每月（每 30 天）";
  return `每 ${safeDays} 天`;
}
