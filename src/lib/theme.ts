export type AccentId = "rose" | "violet" | "sky" | "emerald" | "amber";

export interface AccentPreset {
  id: AccentId;
  hex: string;
  hoverHex: string;
  rgb: string;
}

export const ACCENT_PRESETS: AccentPreset[] = [
  { id: "rose", hex: "#f43f5e", hoverHex: "#fb7185", rgb: "244, 63, 94" },
  { id: "violet", hex: "#8b5cf6", hoverHex: "#a78bfa", rgb: "139, 92, 246" },
  { id: "sky", hex: "#0ea5e9", hoverHex: "#38bdf8", rgb: "14, 165, 233" },
  { id: "emerald", hex: "#10b981", hoverHex: "#34d399", rgb: "16, 185, 129" },
  { id: "amber", hex: "#f59e0b", hoverHex: "#fbbf24", rgb: "245, 158, 11" },
];

const ACCENT_KEY = "hikari.accent";
const SIDEBAR_KEY = "hikari.sidebarCollapsed";

export function getStoredAccent(): AccentId {
  try {
    const raw = localStorage.getItem(ACCENT_KEY);
    if (ACCENT_PRESETS.some((p) => p.id === raw)) {
      return raw as AccentId;
    }
  } catch {
    // localStorage unavailable
  }
  return "rose";
}

export function applyAccentPreset(id: string, persist = true): AccentId {
  const preset = ACCENT_PRESETS.find((p) => p.id === id) ?? ACCENT_PRESETS[0];
  if (typeof document !== "undefined") {
    const root = document.documentElement.style;
    root.setProperty("--accent", preset.hex);
    root.setProperty("--accent-hover", preset.hoverHex);
    root.setProperty("--accent-rgb", preset.rgb);
  }
  if (persist) {
    try {
      localStorage.setItem(ACCENT_KEY, preset.id);
    } catch {
      // ignore storage errors
    }
  }
  return preset.id;
}

export function getSidebarCollapsed(): boolean {
  try {
    return localStorage.getItem(SIDEBAR_KEY) === "1";
  } catch {
    return false;
  }
}

export function setSidebarCollapsed(collapsed: boolean): void {
  try {
    localStorage.setItem(SIDEBAR_KEY, collapsed ? "1" : "0");
  } catch {
    // ignore storage errors
  }
}
