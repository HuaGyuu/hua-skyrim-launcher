export type ThemeMode = "light" | "dark";
export type ThemeAccent = "blue" | "teal" | "violet" | "gold" | "rose";

export const THEME_MODES: { id: ThemeMode; label: string; hint: string }[] = [
  { id: "light", label: "晴空", hint: "白色主调，清爽明亮" },
  { id: "dark", label: "夜幕", hint: "深色主调，适合夜间" }
];

export const THEME_ACCENTS: { id: ThemeAccent; label: string; color: string }[] = [
  { id: "blue", label: "天际蓝", color: "#2f7ff0" },
  { id: "teal", label: "极光青", color: "#159a9c" },
  { id: "violet", label: "暮色紫", color: "#7c63d8" },
  { id: "gold", label: "龙裔金", color: "#c58b2e" },
  { id: "rose", label: "雪蔷薇", color: "#d85f82" }
];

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
