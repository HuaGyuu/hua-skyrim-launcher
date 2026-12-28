import { t } from "./i18n.svelte";

export type ThemeMode = "light" | "dark";
export type ThemeAccent = "blue" | "teal" | "violet" | "gold" | "rose";

export const THEME_MODES: { id: ThemeMode }[] = [{ id: "light" }, { id: "dark" }];

export const THEME_ACCENTS: { id: ThemeAccent; color: string }[] = [
  { id: "blue", color: "#2f7ff0" },
  { id: "teal", color: "#159a9c" },
  { id: "violet", color: "#7c63d8" },
  { id: "gold", color: "#c58b2e" },
  { id: "rose", color: "#d85f82" }
];

export function themeModeLabel(id: string): string {
  return id === "light" ? t("晴空", "Clear Sky") : t("夜幕", "Nightfall");
}

export function themeModeHint(id: string): string {
  return id === "light"
    ? t("白色主调，清爽明亮", "Bright and clean on a white base")
    : t("深色主调，适合夜间", "Dark base that is easy on the eyes at night");
}

export function themeAccentLabel(id: string): string {
  switch (id) {
    case "blue":
      return t("天际蓝", "Sky Blue");
    case "teal":
      return t("极光青", "Aurora Teal");
    case "violet":
      return t("暮色紫", "Dusk Violet");
    case "gold":
      return t("龙裔金", "Dragonborn Gold");
    case "rose":
      return t("雪蔷薇", "Snow Rose");
    default:
      return id;
  }
}

const STORAGE_KEY = "hua-skyrim-launcher.theme";

class ThemeStore {
  mode = $state<ThemeMode>("light");
  accent = $state<ThemeAccent>("blue");

  constructor() {
    if (typeof localStorage !== "undefined") {
      try {
        const raw = localStorage.getItem(STORAGE_KEY);
        if (raw) {
          const parsed = JSON.parse(raw) as { mode?: ThemeMode; accent?: ThemeAccent };
          if (parsed.mode === "light" || parsed.mode === "dark") this.mode = parsed.mode;
          if (THEME_ACCENTS.some((item) => item.id === parsed.accent)) {
            this.accent = parsed.accent as ThemeAccent;
          }
        }
      } catch {
        // Ignore malformed local preferences.
      }
    }
  }

  setMode(mode: ThemeMode) {
    this.mode = mode;
    this.persist();
  }

  setAccent(accent: ThemeAccent) {
    this.accent = accent;
    this.persist();
  }

  private persist() {
    if (typeof localStorage === "undefined") return;
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify({ mode: this.mode, accent: this.accent }));
    } catch {
      // Storage may be unavailable in private contexts.
    }
  }
}

export const theme = new ThemeStore();
