import { describe, expect, it, vi, beforeEach } from "vitest";

const mockGetNativeTheme = vi.fn();
const mockSubscribeNative = vi.fn();

vi.mock("../lib/tauri", () => ({
  getNativeWindowTheme: () => mockGetNativeTheme(),
  subscribeNativeThemeChanged: (cb: (t: "light" | "dark") => void) => mockSubscribeNative(cb),
}));

import {
  detectSystemTheme,
  formatInsightCycleLabel,
  subscribeSystemTheme,
} from "../lib/systemTheme";

describe("systemTheme", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    document.documentElement.removeAttribute("data-theme");
    mockGetNativeTheme.mockResolvedValue(null);
    mockSubscribeNative.mockResolvedValue(() => {});
  });

  it("detects system dark/light preference and reacts to matchMedia changes", () => {
    let matchesDark = true;
    const listeners: Array<(e: MediaQueryListEvent) => void> = [];

    const matchMediaMock = vi.fn().mockImplementation((query: string) => ({
      matches: query === "(prefers-color-scheme: dark)" ? matchesDark : false,
      media: query,
      addEventListener: (_: string, fn: (e: MediaQueryListEvent) => void) => {
        listeners.push(fn);
      },
      removeEventListener: vi.fn(),
    }));
    vi.stubGlobal("matchMedia", matchMediaMock);

    expect(detectSystemTheme()).toBe("dark");

    const seen: string[] = [];
    const unsub = subscribeSystemTheme((t) => seen.push(t));
    expect(document.documentElement.getAttribute("data-theme")).toBe("dark");
    expect(seen).toEqual(["dark"]);

    // Simulate OS switching to light mode
    matchesDark = false;
    listeners.forEach((fn) => fn({ matches: false } as MediaQueryListEvent));
    expect(document.documentElement.getAttribute("data-theme")).toBe("light");
    expect(seen).toEqual(["dark", "light"]);

    unsub();
    vi.unstubAllGlobals();
  });

  it("applies native Tauri window theme changes when running in desktop shell", async () => {
    const nativeHandlers: Array<(t: "light" | "dark") => void> = [];
    mockGetNativeTheme.mockResolvedValue("dark");
    mockSubscribeNative.mockImplementation(async (cb: (t: "light" | "dark") => void) => {
      nativeHandlers.push(cb);
      return () => {};
    });

    vi.stubGlobal(
      "matchMedia",
      vi.fn().mockReturnValue({
        matches: false,
        media: "",
        addEventListener: vi.fn(),
        removeEventListener: vi.fn(),
      })
    );

    const seen: string[] = [];
    const unsub = subscribeSystemTheme((t) => seen.push(t));

    // Wait for async native theme resolution
    await vi.waitFor(() => {
      expect(document.documentElement.getAttribute("data-theme")).toBe("dark");
    });

    nativeHandlers.forEach((fn) => fn("light"));
    expect(document.documentElement.getAttribute("data-theme")).toBe("light");
    expect(seen).toContain("dark");
    expect(seen[seen.length - 1]).toBe("light");

    unsub();
    vi.unstubAllGlobals();
  });

  it("formats insight cycle labels cleanly", () => {
    expect(formatInsightCycleLabel(1)).toBe("每天");
    expect(formatInsightCycleLabel(3)).toBe("每 3 天");
    expect(formatInsightCycleLabel(7)).toBe("每周（每 7 天）");
    expect(formatInsightCycleLabel(14)).toBe("每两周（每 14 天）");
    expect(formatInsightCycleLabel(30)).toBe("每月（每 30 天）");
  });
});
