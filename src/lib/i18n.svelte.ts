import { invoke } from "@tauri-apps/api/core";

export type Locale = "zh" | "en";

const STORAGE_KEY = "hua-skyrim-launcher.locale";

function detectLocale(): Locale {
  if (typeof localStorage !== "undefined") {
    try {
      const saved = localStorage.getItem(STORAGE_KEY);
      if (saved === "zh" || saved === "en") return saved;
    } catch {
      // 本地存储不可用时退回浏览器语言。
    }
  }
  if (typeof navigator !== "undefined" && navigator.language) {
    return navigator.language.toLowerCase().startsWith("zh") ? "zh" : "en";
  }
  return "zh";
}

class I18nStore {
  locale = $state<Locale>(detectLocale());
}

export const i18n = new I18nStore();

/** 返回当前语言对应的文案；在模板与 $derived 中调用会随语言切换更新。 */
export function t(zh: string, en: string): string {
  return i18n.locale === "zh" ? zh : en;
}

export function intlLocale(): string {
  return i18n.locale === "zh" ? "zh-CN" : "en-US";
}

export function applyDocumentLang(): void {
  if (typeof document === "undefined") return;
  document.documentElement.lang = i18n.locale === "zh" ? "zh-CN" : "en";
}

/** 切换界面语言：更新界面、持久化，并同步给后端（失败时抛出，由调用方提示）。 */
export async function setLocale(locale: Locale): Promise<void> {
  i18n.locale = locale;
  try {
    localStorage.setItem(STORAGE_KEY, locale);
  } catch {
    // 存储不可用时界面语言仍然生效。
  }
  applyDocumentLang();
  await invoke("set_language", { language: locale });
}

/** 启动时把当前语言同步给后端，保证后端返回的报错也是同一语言。 */
export async function syncLocaleToBackend(): Promise<void> {
  applyDocumentLang();
  await invoke("set_language", { language: i18n.locale });
}

const ACCENT_LABELS: Record<string, [string, string]> = {
  gold: ["琥珀", "Amber"],
  frost: ["霜蓝", "Frost"],
  ember: ["余烬", "Ember"],
  moss: ["苔绿", "Moss"],
  violet: ["暮紫", "Violet"],
  rose: ["蔷薇", "Rose"]
};

export function accentLabel(id: string): string {
  const entry = ACCENT_LABELS[id];
  return entry ? t(entry[0], entry[1]) : id;
}
