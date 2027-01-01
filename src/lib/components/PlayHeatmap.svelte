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
  <aside class="heatmap-side">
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

    <div class="heatmap-legend" aria-hidden="true">
      <span>{t("少")}</span>
      <i class="legend level-0"></i>
      <i class="legend level-1"></i>
      <i class="legend level-2"></i>
      <i class="legend level-3"></i>
      <i class="legend level-4"></i>
      <span>{t("多")}</span>
    </div>
  </aside>

  <div class="heatmap-board">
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
  </div>
</div>

<style>
  .heatmap {
    display: grid;
    grid-template-columns: minmax(200px, 250px) minmax(0, 1fr);
    align-items: start;
    gap: 22px;
    width: 100%;
  }

  .heatmap-side {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }

  .heatmap-title {
    min-width: 0;
  }

  .heatmap-title .section-title {
    justify-content: flex-start;
    margin-bottom: 2px;
  }

  .heatmap-sub {
    margin: 0;
    color: var(--muted-2);
    font-size: 11px;
    line-height: 1.6;
  }

  .heatmap-nav {
    display: inline-flex;
    align-self: flex-start;
    align-items: center;
    gap: 8px;
  }

  .heatmap-nav strong {
    min-width: 92px;
    color: var(--text);
    font-size: 12px;
    font-weight: 620;
    text-align: center;
  }

  .heatmap-arrow {
    width: 26px;
    min-height: 26px;
    padding: 0;
    font-size: 15px;
    line-height: 1;
  }

  .heatmap-metrics {
    display: grid;
    gap: 6px;
  }

  .heatmap-metric {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 7px 10px;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface-soft);
  }

  .heatmap-metric span {
    color: var(--muted-2);
    font-size: 10.5px;
    white-space: nowrap;
  }

  .heatmap-metric strong {
    color: var(--text);
    font-size: 12.5px;
    font-weight: 650;
    white-space: nowrap;
  }

  .heatmap-board {
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-width: 0;
    container-type: inline-size;
  }

  .heatmap-weekdays,
  .heatmap-grid {
    display: grid;
    grid-template-columns: repeat(7, minmax(0, 1fr));
    gap: 6px;
  }

  .heatmap-weekdays {
    margin-bottom: -1px;
  }

  .heatmap-weekdays span {
    color: var(--muted-2);
    font-size: clamp(10px, 1.6cqi, 12px);
    text-align: center;
  }

  .heat-cell {
    display: flex;
    align-items: flex-start;
    justify-content: flex-end;
    aspect-ratio: 1 / 0.62;
    min-height: 28px;
    padding: clamp(3px, 0.8cqi, 7px);
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface-soft);
    color: var(--muted-2);
    font-size: clamp(9px, 1.8cqi, 13px);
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
    justify-content: flex-start;
    gap: 5px;
    color: var(--muted-2);
    font-size: 10px;
  }

  .legend {
    display: inline-block;
    width: 9px;
    height: 9px;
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
    .heatmap {
      grid-template-columns: minmax(0, 1fr);
      gap: 14px;
    }

    .heat-cell {
      padding: 3px 4px;
      font-size: 9.5px;
    }
  }
</style>
