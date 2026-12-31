import { intlLocale, t } from "./i18n.svelte";
import type { SaveGameDate } from "./types";

let cachedLocale = "";
let dateTimeFormatter: Intl.DateTimeFormat | null = null;
let shortDateFormatter: Intl.DateTimeFormat | null = null;
let relativeFormatter: Intl.RelativeTimeFormat | null = null;

function formatters() {
  const locale = intlLocale();
  if (locale !== cachedLocale || !dateTimeFormatter || !shortDateFormatter || !relativeFormatter) {
    cachedLocale = locale;
    dateTimeFormatter = new Intl.DateTimeFormat(locale, {
      year: "numeric",
      month: "2-digit",
      day: "2-digit",
      hour: "2-digit",
      minute: "2-digit"
    });
    shortDateFormatter = new Intl.DateTimeFormat(locale, { month: "short", day: "numeric" });
    relativeFormatter = new Intl.RelativeTimeFormat(locale, { numeric: "auto" });
  }
  return {
    dateTime: dateTimeFormatter,
    shortDate: shortDateFormatter,
    relative: relativeFormatter
  };
}

const unitFormatters = new Map<string, Intl.NumberFormat>();

function unitNumber(value: number, unit: "minute" | "hour" | "day"): string {
  const locale = intlLocale();
  const key = `${locale}:${unit}`;
  let formatter = unitFormatters.get(key);
  if (!formatter) {
    formatter = new Intl.NumberFormat(locale, {
      style: "unit",
      unit,
      unitDisplay: "long"
    });
    unitFormatters.set(key, formatter);
  }
  return formatter.format(value);
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  const index = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1);
  const value = bytes / 1024 ** index;
  return `${value >= 10 || index === 0 ? value.toFixed(0) : value.toFixed(1)} ${units[index]}`;
}

export function formatDateTime(ms: number | null | undefined): string {
  if (!ms) return t("尚未");
  return formatters().dateTime.format(new Date(ms));
}

const SKYRIM_MONTHS = [
  "晨星月",
  "日晓月",
  "初种月",
  "雨手月",
  "次种月",
  "年中月",
  "日高月",
  "末种月",
  "炉火月",
  "霜落月",
  "日暮月",
  "夜星月"
];

export function formatGameDate(value: SaveGameDate | null | undefined): string {
  if (!value) return "—";
  const monthKey = SKYRIM_MONTHS[value.month];
  if (!monthKey) return "—";
  return t("4E {0}年 {1} {2}日", [
    value.year,
    t(monthKey),
    value.day
  ]);
}

export function formatGameTime(value: SaveGameDate | null | undefined): string {
  if (!value) return "—";
  const total = ((Math.floor(value.minuteOfDay) % 1440) + 1440) % 1440;
  const hours = String(Math.floor(total / 60)).padStart(2, "0");
  const minutes = String(total % 60).padStart(2, "0");
  return `${hours}:${minutes}`;
}

export function relativeTime(ms: number | null | undefined): string {
  if (!ms) return t("还没玩过");
  const diff = Date.now() - ms;
  const relative = formatters().relative;
  if (diff < 60_000) return relative.format(0, "second");
  if (diff < 3_600_000) return relative.format(-Math.floor(diff / 60_000), "minute");
  if (diff < 86_400_000) return relative.format(-Math.floor(diff / 3_600_000), "hour");
  if (diff < 7 * 86_400_000) return relative.format(-Math.floor(diff / 86_400_000), "day");
  return formatters().shortDate.format(new Date(ms));
}

export function fileName(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

export function middleEllipsis(text: string, max = 42): string {
  if (text.length <= max) return text;
  const edge = Math.floor((max - 1) / 2);
  return `${text.slice(0, edge)}…${text.slice(text.length - edge)}`;
}

export function pluralCount(count: number, unit: string): string {
  return `${count} ${unit}`;
}

export function formatDuration(ms: number): string {
  if (!Number.isFinite(ms) || ms <= 0) return unitNumber(0, "minute");
  if (ms < 60_000) return t("不到 1 分钟");
  const totalMinutes = Math.floor(ms / 60_000);
  if (totalMinutes < 60) return unitNumber(totalMinutes, "minute");
  const totalHours = Math.floor(totalMinutes / 60);
  if (totalHours < 24) {
    const minutes = totalMinutes % 60;
    const hours = unitNumber(totalHours, "hour");
    return minutes > 0 ? `${hours} ${unitNumber(minutes, "minute")}` : hours;
  }
  const days = Math.floor(totalHours / 24);
  const hours = totalHours % 24;
  const dayText = unitNumber(days, "day");
  return hours > 0 ? `${dayText} ${unitNumber(hours, "hour")}` : dayText;
}

export function formatDurationShort(ms: number): string {
  const safe = Number.isFinite(ms) && ms > 0 ? ms : 0;
  const totalSeconds = Math.floor(safe / 1000);
  const hours = Math.floor(totalSeconds / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  const seconds = totalSeconds % 60;
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${pad(hours)}:${pad(minutes)}:${pad(seconds)}`;
}

function dateFromKey(key: string): Date | null {
  const parts = key.split("-").map(Number);
  if (parts.length !== 3 || parts.some((value) => !Number.isFinite(value))) return null;
  return new Date(parts[0], parts[1] - 1, parts[2]);
}

export function formatDateKeyLong(key: string): string {
  const date = dateFromKey(key);
  if (!date) return key;
  return new Intl.DateTimeFormat(intlLocale(), {
    year: "numeric",
    month: "long",
    day: "numeric"
  }).format(date);
}

export function formatDateKeyShort(key: string): string {
  const date = dateFromKey(key);
  if (!date) return key;
  return new Intl.DateTimeFormat(intlLocale(), { month: "numeric", day: "numeric" }).format(date);
}

export function formatWeekday(key: string): string {
  const date = dateFromKey(key);
  if (!date) return "";
  return new Intl.DateTimeFormat(intlLocale(), { weekday: "short" }).format(date);
}

export function formatClockTime(ms: number): string {
  return new Intl.DateTimeFormat(intlLocale(), {
    hour: "2-digit",
    minute: "2-digit"
  }).format(new Date(ms));
}
