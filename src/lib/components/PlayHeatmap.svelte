<script lang="ts">
  import type { PlayDayStat } from "../types";
  import { t } from "../i18n.svelte";
  import { formatDuration } from "../format";

  type Props = { days: PlayDayStat[] };
  let { days }: Props = $props();

  type HeatCell = {
    date: string;
    day: number;
    durationMs: number;
    sessionCount: number;
    level: number;
  };

  function localDateKey(date: Date): string {
    const year = date.getFullYear();
    const month = String(date.getMonth() + 1).padStart(2, "0");
    const day = String(date.getDate()).padStart(2, "0");
    return `${year}-${month}-${day}`;
  }

  const todayKey = localDateKey(new Date());
  const todayMonth = todayKey.slice(0, 7);

  const byDate = $derived(new Map(days.map((day) => [day.date, day])));
  const latestDataMonth = $derived(
    days.reduce((max, day) => (day.date > max ? day.date : max), "").slice(0, 7)
  );
  const maxMonth = $derived(todayMonth > latestDataMonth ? todayMonth : latestDataMonth);
  let month = $state("");
  let initialized = false;

  $effect(() => {
    const latest = latestDataMonth;
    if (initialized) return;
    initialized = true;
    month = latest || todayMonth;
  });

  const weekdays = ["一", "二", "三", "四", "五", "六", "日"];

  function shiftMonth(key: string, delta: number): string {
    const [year, monthNumber] = key.split("-").map(Number);
    const date = new Date(year, monthNumber - 1 + delta, 1);
    return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, "0")}`;
  }

  function monthLabel(key: string): string {
    const [year, monthNumber] = key.split("-").map(Number);
    return t("{0} 年 {1} 月", [year, monthNumber]);
  }

  const cells = $derived.by(() => {
    const [year, monthNumber] = month.split("-").map(Number);
    const first = new Date(year, monthNumber - 1, 1);
    const daysInMonth = new Date(year, monthNumber, 0).getDate();
    const lead = (first.getDay() + 6) % 7;
    const monthCells: HeatCell[] = [];
    let maxDuration = 0;
    for (let day = 1; day <= daysInMonth; day += 1) {
      const date = `${year}-${String(monthNumber).padStart(2, "0")}-${String(day).padStart(2, "0")}`;
      const stat = byDate.get(date);
      const durationMs = stat?.durationMs ?? 0;
      maxDuration = Math.max(maxDuration, durationMs);
      monthCells.push({ date, day, durationMs, sessionCount: stat?.sessionCount ?? 0, level: 0 });
    }
    for (const cell of monthCells) {
      if (cell.durationMs <= 0) {
        cell.level = 0;
      } else if (cell.durationMs >= maxDuration * 0.85) {
        cell.level = 4;
      } else if (cell.durationMs >= maxDuration * 0.6) {
        cell.level = 3;
      } else if (cell.durationMs >= maxDuration * 0.35) {
        cell.level = 2;
      } else {
        cell.level = 1;
      }
    }
    const result: Array<HeatCell | null> = [];
    for (let index = 0; index < lead; index += 1) result.push(null);
    result.push(...monthCells);
    return result;
  });

  const monthDays = $derived(cells.filter((cell): cell is HeatCell => cell !== null));
  const monthTotal = $derived(monthDays.reduce((sum, cell) => sum + cell.durationMs, 0));
  const monthActiveDays = $derived(monthDays.filter((cell) => cell.durationMs > 0).length);
  const monthSessions = $derived(monthDays.reduce((sum, cell) => sum + cell.sessionCount, 0));

  function cellTitle(cell: HeatCell): string {
    if (cell.durationMs <= 0) return t("{0}：没有游玩记录", [cell.date]);
    return t("{0}：{1} · {2} 次会话", [cell.date, formatDuration(cell.durationMs), cell.sessionCount]);
  }
</script>

<div class="heatmap">
  <div class="heatmap-head">
    <div class="heatmap-title">
      <div class="section-title">
        <h3>{t("月热力图")}</h3>
        <span class="tag">{monthActiveDays > 0 ? t("本月游玩 {0} 天", [monthActiveDays]) : t("本月暂无记录")}</span>
      </div>
      <p class="heatmap-sub">{t("颜色越深代表当天玩得越久；悬停格子查看当天详情。")}</p>
    </div>
    <div class="heatmap-nav" role="group" aria-label={t("切换月份")}>
      <button
        type="button"
        class="btn btn-sm heatmap-arrow"
        onclick={() => (month = shiftMonth(month, -1))}
        aria-label={t("上个月")}
        title={t("上个月")}
      >‹</button>
      <strong>{monthLabel(month)}</strong>
      <button
        type="button"
        class="btn btn-sm heatmap-arrow"
        onclick={() => (month = shiftMonth(month, 1))}
        disabled={month >= maxMonth}
        aria-label={t("下个月")}
        title={t("下个月")}
      >›</button>
    </div>
  </div>

  <div class="heatmap-metrics">
    <div class="heatmap-metric">
      <span>{t("本月总时长")}</span>
      <strong>{formatDuration(monthTotal)}</strong>
    </div>
    <div class="heatmap-metric">
      <span>{t("有游玩记录")}</span>
      <strong>{t("{0} 天", [monthActiveDays])}</strong>
    </div>
    <div class="heatmap-metric">
      <span>{t("会话次数")}</span>
      <strong>{t("{0} 次", [monthSessions])}</strong>
    </div>
  </div>

  <div class="heatmap-weekdays" aria-hidden="true">
    {#each weekdays as weekday (weekday)}
      <span>{t(weekday)}</span>
    {/each}
  </div>
  <div class="heatmap-grid" role="list" aria-label={t("{0} 的每日游玩热力图", [monthLabel(month)])}>
    {#each cells as cell, index (cell?.date ?? `blank-${index}`)}
      {#if cell}
        <div
          class={`heat-cell level-${cell.level}${cell.date === todayKey ? " today" : ""}`}
          role="listitem"
          title={cellTitle(cell)}
          aria-label={cellTitle(cell)}
        >
          <span>{cell.day}</span>
        </div>
      {:else}
        <div class="heat-cell blank" aria-hidden="true"></div>
      {/if}
    {/each}
  </div>

  <div class="heatmap-legend" aria-hidden="true">
    <span>{t("少")}</span>
    <i class="legend level-0"></i>
    <i class="legend level-1"></i>
    <i class="legend level-2"></i>
    <i class="legend level-3"></i>
    <i class="legend level-4"></i>
    <span>{t("多")}</span>
  </div>
</div>

<style>
  .heatmap {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .heatmap-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
  }

  .heatmap-title {
    min-width: 0;
  }

  .heatmap-title .section-title {
    justify-content: flex-start;
    margin-bottom: 4px;
  }

  .heatmap-sub {
    margin: 0;
    color: var(--muted-2);
    font-size: 11px;
  }

  .heatmap-nav {
    display: inline-flex;
    flex: 0 0 auto;
    align-items: center;
    gap: 8px;
  }

  .heatmap-nav strong {
    min-width: 104px;
    color: var(--text);
    font-size: 12.5px;
    font-weight: 620;
    text-align: center;
  }

  .heatmap-arrow {
    width: 30px;
    min-height: 30px;
    padding: 0;
    font-size: 17px;
    line-height: 1;
  }

  .heatmap-metrics {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .heatmap-metric {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 110px;
    padding: 8px 11px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface-soft);
  }

  .heatmap-metric span {
    color: var(--muted-2);
    font-size: 10.5px;
  }

  .heatmap-metric strong {
    color: var(--text);
    font-size: 13px;
    font-weight: 650;
  }

  .heatmap-weekdays,
  .heatmap-grid {
    display: grid;
    grid-template-columns: repeat(7, minmax(0, 1fr));
    gap: 5px;
  }

  .heatmap-weekdays {
    margin-bottom: -4px;
  }

  .heatmap-weekdays span {
    color: var(--muted-2);
    font-size: 10.5px;
    text-align: center;
  }

  .heat-cell {
    display: flex;
    align-items: flex-start;
    justify-content: flex-end;
    aspect-ratio: 1 / 0.8;
    min-height: 34px;
    padding: 4px 6px;
    border: 1px solid var(--border);
    border-radius: 9px;
    background: var(--surface-soft);
    color: var(--muted-2);
    font-size: 10.5px;
    font-variant-numeric: tabular-nums;
    transition:
      transform 0.15s var(--ease-out),
      border-color 0.15s ease;
  }

  .heat-cell.blank {
    border-color: transparent;
    background: transparent;
  }

  .heat-cell:not(.blank):hover {
    transform: translateY(-1px);
    border-color: rgba(var(--accent-rgb), 0.55);
  }

  .heat-cell.level-1 {
    border-color: rgba(var(--accent-rgb), 0.24);
    background: rgba(var(--accent-rgb), 0.16);
    color: var(--text);
  }

  .heat-cell.level-2 {
    border-color: rgba(var(--accent-rgb), 0.38);
    background: rgba(var(--accent-rgb), 0.32);
    color: var(--text);
  }

  .heat-cell.level-3 {
    border-color: rgba(var(--accent-rgb), 0.56);
    background: rgba(var(--accent-rgb), 0.52);
    color: var(--text);
  }

  .heat-cell.level-4 {
    border-color: rgba(var(--accent-rgb), 0.82);
    background: rgba(var(--accent-rgb), 0.78);
    color: var(--on-accent);
    font-weight: 650;
  }

  .heat-cell.today {
    box-shadow: 0 0 0 1.5px var(--accent);
  }

  .heatmap-legend {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 5px;
    color: var(--muted-2);
    font-size: 10px;
  }

  .legend {
    display: inline-block;
    width: 11px;
    height: 11px;
    border: 1px solid var(--border);
    border-radius: 3px;
    background: var(--surface-soft);
  }

  .legend.level-1 {
    background: rgba(var(--accent-rgb), 0.16);
    border-color: rgba(var(--accent-rgb), 0.24);
  }

  .legend.level-2 {
    background: rgba(var(--accent-rgb), 0.32);
    border-color: rgba(var(--accent-rgb), 0.38);
  }

  .legend.level-3 {
    background: rgba(var(--accent-rgb), 0.52);
    border-color: rgba(var(--accent-rgb), 0.56);
  }

  .legend.level-4 {
    background: rgba(var(--accent-rgb), 0.78);
    border-color: rgba(var(--accent-rgb), 0.82);
  }

  @media (max-width: 760px) {
    .heatmap-head {
      flex-direction: column;
      gap: 8px;
    }

    .heat-cell {
      padding: 3px 4px;
      font-size: 9.5px;
    }
  }
</style>
