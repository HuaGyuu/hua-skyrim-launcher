import { i18n, intlLocale } from "./i18n.svelte";

let cachedLocale = "";
let dateTimeFormatter: Intl.DateTimeFormat | null = null;
let shortDateFormatter: Intl.DateTimeFormat | null = null;

function formatters() {
  const locale = intlLocale();
  if (locale !== cachedLocale || !dateTimeFormatter || !shortDateFormatter) {
    cachedLocale = locale;
    dateTimeFormatter = new Intl.DateTimeFormat(locale, {
      year: "numeric",
      month: "2-digit",
      day: "2-digit",
      hour: "2-digit",
      minute: "2-digit"
    });
    shortDateFormatter = new Intl.DateTimeFormat(locale, { month: "short", day: "numeric" });
  }
  return { dateTime: dateTimeFormatter, shortDate: shortDateFormatter };
}

function isZh(): boolean {
  return i18n.locale === "zh";
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  const index = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1);
  const value = bytes / 1024 ** index;
  return `${value >= 10 || index === 0 ? value.toFixed(0) : value.toFixed(1)} ${units[index]}`;
}

export function formatDateTime(ms: number | null | undefined): string {
  if (!ms) return isZh() ? "尚未" : "Not yet";
  return formatters().dateTime.format(new Date(ms));
}

export function relativeTime(ms: number | null | undefined): string {
  if (!ms) return isZh() ? "还没玩过" : "Never played";
  const diff = Date.now() - ms;
  if (diff < 60_000) return isZh() ? "刚刚" : "Just now";
  if (diff < 3_600_000) {
    const minutes = Math.floor(diff / 60_000);
    return isZh() ? `${minutes} 分钟前` : `${minutes} min ago`;
  }
  if (diff < 86_400_000) {
    const hours = Math.floor(diff / 3_600_000);
    return isZh() ? `${hours} 小时前` : `${hours} hr ago`;
  }
  if (diff < 172_800_000) return isZh() ? "昨天" : "Yesterday";
  if (diff < 7 * 86_400_000) {
    const days = Math.floor(diff / 86_400_000);
    return isZh() ? `${days} 天前` : `${days} days ago`;
  }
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

function plural(count: number, one: string, many: string): string {
  return `${count} ${count === 1 ? one : many}`;
}

export function formatDuration(ms: number): string {
  const zh = isZh();
  if (!Number.isFinite(ms) || ms <= 0) return zh ? "0 分钟" : "0 minutes";
  if (ms < 60_000) return zh ? "不到 1 分钟" : "Less than a minute";
  const totalMinutes = Math.floor(ms / 60_000);
  if (totalMinutes < 60) return zh ? `${totalMinutes} 分钟` : plural(totalMinutes, "minute", "minutes");
  const totalHours = Math.floor(totalMinutes / 60);
  if (totalHours < 24) {
    const minutes = totalMinutes % 60;
    if (zh) return minutes > 0 ? `${totalHours} 小时 ${minutes} 分钟` : `${totalHours} 小时`;
    const hours = plural(totalHours, "hour", "hours");
    return minutes > 0 ? `${hours} ${plural(minutes, "minute", "minutes")}` : hours;
  }
  const days = Math.floor(totalHours / 24);
  const hours = totalHours % 24;
  if (zh) return hours > 0 ? `${days} 天 ${hours} 小时` : `${days} 天`;
  const dayText = plural(days, "day", "days");
  return hours > 0 ? `${dayText} ${plural(hours, "hour", "hours")}` : dayText;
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
