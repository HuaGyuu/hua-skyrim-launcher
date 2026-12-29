<script lang="ts">
  import type { DailyPoint } from "../playStats";
  import { formatDateKeyLong, formatDuration, formatWeekday } from "../format";
  import { t } from "../i18n.svelte";

  type Props = { points: DailyPoint[]; limit?: number };
  let { points, limit = 60 }: Props = $props();

  const allRows = $derived(
    points
      .filter((point) => point.durationMs > 0)
      .sort((a, b) => (a.date < b.date ? 1 : a.date > b.date ? -1 : 0))
  );
  const rows = $derived(allRows.slice(0, limit));
  const hidden = $derived(Math.max(0, allRows.length - rows.length));
  const maxMs = $derived(Math.max(1, ...rows.map((row) => row.durationMs)));
</script>

<div class="daily-table">
  <div class="daily-head">
    <span>{t("日期")}</span>
    <span>{t("星期")}</span>
    <span>{t("游玩时长")}</span>
    <span>{t("场次")}</span>
  </div>
  {#if rows.length === 0}
    <div class="daily-empty">{t("这段时间还没有游玩记录")}</div>
  {:else}
    <div class="daily-rows">
      {#each rows as row (row.date)}
        <div class="daily-row">
          <span class="daily-date">{formatDateKeyLong(row.date)}</span>
          <span class="daily-weekday">{formatWeekday(row.date)}</span>
          <span class="daily-duration">
            <span class="daily-bar" aria-hidden="true">
              <span class="daily-bar-fill" style={`width: ${Math.max(3, (row.durationMs / maxMs) * 100)}%;`}></span>
            </span>
            <strong>{formatDuration(row.durationMs)}</strong>
          </span>
          <span class="daily-sessions">{t("{0} 次", [row.sessionCount])}</span>
        </div>
      {/each}
    </div>
    {#if hidden > 0}
      <p class="daily-more">{t("仅显示最近 {0} 天，完整记录请缩小时间范围。", [rows.length])}</p>
    {/if}
  {/if}
</div>

<style>
  .daily-table {
    margin-top: 12px;
  }

  .daily-head,
  .daily-row {
    display: grid;
    grid-template-columns: minmax(150px, 1.4fr) 70px minmax(200px, 2fr) 80px;
    align-items: center;
    gap: 12px;
  }

  .daily-head {
    padding: 0 12px 7px;
    color: var(--muted-2);
    font-size: 10.5px;
    letter-spacing: 0.04em;
  }

  .daily-rows {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .daily-row {
    padding: 8px 12px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface-soft);
    font-size: 12px;
  }

  .daily-date {
    color: var(--text);
    font-weight: 580;
  }

  .daily-weekday {
    color: var(--muted);
  }

  .daily-duration {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .daily-duration strong {
    flex: 0 0 auto;
    min-width: 104px;
    color: var(--text);
    font-weight: 620;
  }

  .daily-bar {
    flex: 1 1 auto;
    height: 4px;
    max-width: 220px;
    overflow: hidden;
    border-radius: 99px;
    background: rgba(var(--accent-rgb), 0.14);
  }

  .daily-bar-fill {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: linear-gradient(90deg, #ff5c5c, #ff9f43, #ffd93d, #34d399, #38bdf8, #818cf8, #e879f9);
  }

  .daily-sessions {
    color: var(--muted);
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .daily-empty {
    padding: 16px 12px;
    color: var(--muted);
    font-size: 12px;
  }

  .daily-more {
    margin-top: 8px;
    color: var(--muted-2);
    font-size: 11px;
  }

  @media (max-width: 720px) {
    .daily-head {
      display: none;
    }

    .daily-row {
      grid-template-columns: minmax(0, 1fr) auto;
    }

    .daily-weekday,
    .daily-sessions {
      display: none;
    }
  }
</style>
