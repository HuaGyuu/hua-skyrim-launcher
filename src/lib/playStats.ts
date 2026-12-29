import type { PlayDayStat } from "./types";

export type DailyPoint = {
  date: string;
  durationMs: number;
  sessionCount: number;
};

/** Local calendar date key (`YYYY-MM-DD`) of a Date. */
export function localDateKey(date: Date): string {
  const year = date.getFullYear();
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

function dateFromKey(key: string): Date {
  const [year, month, day] = key.split("-").map(Number);
  return new Date(year, month - 1, day);
}

/** Moves a `YYYY-MM-DD` key by a number of calendar days. */
export function shiftDateKey(key: string, days: number): string {
  const date = dateFromKey(key);
  date.setDate(date.getDate() + days);
  return localDateKey(date);
}

/**
 * Builds a continuous daily series ending today (or the latest recorded day).
 * `rangeDays = 0` means "all time": from the first recorded day.
 */
export function buildDailySeries(
  days: PlayDayStat[],
  rangeDays: number,
  today = localDateKey(new Date())
): DailyPoint[] {
  if (days.length === 0) return [];
  const byDate = new Map(days.map((day) => [day.date, day]));
  const latest = days.reduce((max, day) => (day.date > max ? day.date : max), days[0].date);
  const end = latest > today ? latest : today;
  const earliest = days.reduce((min, day) => (day.date < min ? day.date : min), days[0].date);
  const start = rangeDays > 0 ? shiftDateKey(today, -(rangeDays - 1)) : earliest;
  const points: DailyPoint[] = [];
  let cursor = start;
  while (cursor <= end && points.length < 5000) {
    const day = byDate.get(cursor);
    points.push({
      date: cursor,
      durationMs: day?.durationMs ?? 0,
      sessionCount: day?.sessionCount ?? 0
    });
    cursor = shiftDateKey(cursor, 1);
  }
  return points;
}

export function sumDuration(points: DailyPoint[]): number {
  return points.reduce((sum, point) => sum + point.durationMs, 0);
}

export function activeDayCount(points: DailyPoint[]): number {
  return points.filter((point) => point.durationMs > 0).length;
}
