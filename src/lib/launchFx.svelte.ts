import { ACCENTS } from "./types";
import { theme } from "./theme.svelte";

export type LaunchFxStyle = "none" | "dark" | "light" | "system";
export type LaunchFxPhase = "launching" | "success" | "leaving";

export const LAUNCH_FX_STYLES: { id: LaunchFxStyle; label: string }[] = [
  { id: "none", label: "无动画" },
  { id: "dark", label: "暗色" },
  { id: "light", label: "亮色" },
  { id: "system", label: "跟随系统" }
];

export type LaunchFxTarget = {
  name: string;
  accent?: string;
  color?: string;
};

const STORAGE_KEY = "hua-skyrim-launcher.launch-fx";

// Keep the curtain readable even when the backend answers instantly, then
// leave a short beat on the success state before revealing the running page.
const MIN_VISIBLE_MS = 950;
const SUCCESS_HOLD_MS = 480;
const LEAVE_MS = 380;
const FAIL_HOLD_MS = 220;
const FAIL_LEAVE_MS = 300;

function accentColor(accent: string | undefined): string {
  return ACCENTS.find((item) => item.id === accent)?.color ?? "#7fd7f0";
}

function hexToRgb(hex: string): string {
  const normalized = hex.trim().replace(/^#/, "");
  const value =
    normalized.length === 3
      ? normalized
          .split("")
          .map((part) => part + part)
          .join("")
      : normalized;
  const parsed = Number.parseInt(value, 16);
  if (!Number.isFinite(parsed)) return "127, 215, 240";
  return `${(parsed >> 16) & 255}, ${(parsed >> 8) & 255}, ${parsed & 255}`;
}

class LaunchFxStore {
  style = $state<LaunchFxStyle>("system");
  active = $state(false);
  phase = $state<LaunchFxPhase>("launching");
  name = $state("");
  color = $state("#7fd7f0");
  rgb = $state("127, 215, 240");
  previewing = $state(false);
  failed = $state(false);
  runId = $state(0);
  startedAt = 0;
  private timers: ReturnType<typeof setTimeout>[] = [];

  /** Dark or light curtain for the current style, following the app theme when needed. */
  get resolved(): "dark" | "light" {
    if (this.style === "dark") return "dark";
    if (this.style === "light") return "light";
    return theme.mode;
  }

  constructor() {
    if (typeof localStorage === "undefined") return;
    try {
      const saved = localStorage.getItem(STORAGE_KEY);
      if (saved === "none" || saved === "dark" || saved === "light" || saved === "system") {
        this.style = saved;
      } else if (saved === "night") {
        this.style = "dark";
      } else if (saved === "theme") {
        this.style = "system";
      }
    } catch {
      // Local storage may be unavailable; fall back to the default style.
    }
  }

  setStyle(style: LaunchFxStyle) {
    this.style = style;
    if (typeof localStorage === "undefined") return;
    try {
      localStorage.setItem(STORAGE_KEY, style);
    } catch {
      // Ignore storage failures; the choice still applies for this session.
    }
  }

  private clearTimers() {
    for (const timer of this.timers) clearTimeout(timer);
    this.timers = [];
  }

  private schedule(action: () => void, delay: number) {
    const timer = setTimeout(() => {
      this.timers = this.timers.filter((item) => item !== timer);
      action();
    }, delay);
    this.timers.push(timer);
  }

  private prepare(target: LaunchFxTarget, previewing: boolean) {
    this.clearTimers();
    const color = target.color ?? accentColor(target.accent);
    this.name = target.name;
    this.color = color;
    this.rgb = hexToRgb(color);
    this.phase = "launching";
    this.failed = false;
    this.previewing = previewing;
    this.startedAt = Date.now();
    this.runId += 1;
    this.active = true;
  }

  /** Starts the launch curtain while the backend is preparing the game. */
  begin(target: LaunchFxTarget) {
    if (this.style === "none") return;
    this.prepare(target, false);
  }

  /** The game was launched: flash, hold briefly, then dissolve the curtain. */
  succeed() {
    if (!this.active || this.previewing) return;
    this.phase = "success";
    const wait = Math.max(0, MIN_VISIBLE_MS - (Date.now() - this.startedAt));
    this.schedule(() => {
      this.phase = "leaving";
      this.schedule(() => {
        this.active = false;
      }, LEAVE_MS);
    }, wait + SUCCESS_HOLD_MS);
  }

  /** Launch failed: collapse quickly so the error dialog takes over. */
  fail() {
    if (!this.active || this.previewing) return;
    this.failed = true;
    this.schedule(() => {
      this.phase = "leaving";
      this.schedule(() => {
        this.active = false;
      }, FAIL_LEAVE_MS);
    }, FAIL_HOLD_MS);
  }

  /** Plays the full animation from the settings page without launching. */
  preview(target: LaunchFxTarget) {
    if (this.style === "none") return;
    this.prepare(target, true);
    this.schedule(() => {
      this.phase = "success";
      this.schedule(() => {
        this.phase = "leaving";
        this.schedule(() => {
          this.active = false;
          this.previewing = false;
        }, LEAVE_MS);
      }, SUCCESS_HOLD_MS);
    }, MIN_VISIBLE_MS);
  }

  cancel() {
    this.clearTimers();
    this.active = false;
    this.previewing = false;
  }
}

export const launchFx = new LaunchFxStore();
