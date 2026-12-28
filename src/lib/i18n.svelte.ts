import { invoke } from "@tauri-apps/api/core";
import languages from "../../locales/languages.json";

export type Locale = string;

export type LocaleInfo = {
  code: string;
  label: string;
  intl: string;
};

export const LOCALES: LocaleInfo[] = languages as LocaleInfo[];

const STORAGE_KEY = "hua-skyrim-launcher.locale";

/**
 * Every JSON file under locales/<code>/ is merged into that language's message
 * pack. Adding a language only requires a new locales/<code>/ directory plus a
 * row in locales/languages.json (or `pnpm i18n:add <code> <label> <intl>`).
 */
const localeModules = import.meta.glob<Record<string, string>>("../../locales/*/*.json", {
  eager: true,
  import: "default"
});

const packs: Record<string, Record<string, string>> = {};
for (const [path, messages] of Object.entries(localeModules)) {
  const match = path.replaceAll("\\", "/").match(/locales\/([^/]+)\/[^/]+\.json$/);
  if (!match) continue;
  const code = match[1];
  packs[code] = { ...(packs[code] ?? {}), ...messages };
}

function hasLocale(code: string): boolean {
  return LOCALES.some((item) => item.code === code);
}

function detectLocale(): Locale {
  if (typeof localStorage !== "undefined") {
    try {
      const saved = localStorage.getItem(STORAGE_KEY);
      if (saved && hasLocale(saved)) return saved;
    } catch {
      // 本地存储不可用时退回浏览器语言。
    }
  }
  const browser = typeof navigator !== "undefined" ? (navigator.language || "").toLowerCase() : "";
  const base = browser.split("-")[0];
  if (base && hasLocale(base)) return base;
  return LOCALES[0]?.code ?? "zh";
}

class I18nStore {
  locale = $state<Locale>(detectLocale());
}

export const i18n = new I18nStore();

function interpolate(text: string, params?: (string | number)[]): string {
  if (!params || params.length === 0) return text;
  return text.replace(/\{(\d+)\}/g, (match, index) => {
    const value = params[Number(index)];
    return value === undefined ? match : String(value);
  });
}

/**
 * Returns a translated message. The Chinese source text is the stable key; the
 * active language pack maps it to the translated text. Missing entries fall
 * back to the Chinese key, so adding a locale can be done incrementally.
 *
 * New code should use `t("中文 {0}", [value])`. The two-argument form is kept
 * as a migration fallback for strings that have not been keyed yet.
 */
export function t(key: string, params?: string | (string | number)[]): string {
  if (typeof params === "string") {
    if (i18n.locale === "zh") return key;
    if (i18n.locale === "en") return params;
    return packs[i18n.locale]?.[key] ?? params;
  }
  const text = packs[i18n.locale]?.[key] ?? key;
  return interpolate(text, params);
}

export function intlLocale(): string {
  return LOCALES.find((item) => item.code === i18n.locale)?.intl ?? i18n.locale;
}

export function applyDocumentLang(): void {
  if (typeof document === "undefined") return;
  document.documentElement.lang = intlLocale();
}

/** 切换界面语言：更新界面、持久化，并同步给后端。失败时抛出，由调用方提示。 */
export async function setLocale(locale: Locale): Promise<void> {
  if (!hasLocale(locale)) throw new Error(`Unsupported locale: ${locale}`);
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

const ACCENT_LABELS: Record<string, string> = {
  gold: "琥珀",
  frost: "霜蓝",
  ember: "余烬",
  moss: "苔绿",
  violet: "暮紫",
  rose: "蔷薇"
};

export function accentLabel(id: string): string {
  const key = ACCENT_LABELS[id];
  return key ? t(key) : id;
}
