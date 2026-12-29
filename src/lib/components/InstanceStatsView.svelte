<script lang="ts">
  import type { InstanceSummary, PlayStats } from "../types";
  import type { DailyPoint } from "../playStats";
  import { activeDayCount, buildDailySeries, localDateKey, sumDuration } from "../playStats";
  import {
    formatClockTime,
    formatDateKeyLong,
    formatDateTime,
    formatDuration,
    relativeTime
  } from "../format";
  import { t } from "../i18n.svelte";
  import Icon from "./Icon.svelte";
  import PlayTimeChart from "./PlayTimeChart.svelte";
  import DailyPlayTable from "./DailyPlayTable.svelte";

  type Props = {
    instance: InstanceSummary;
    stats: PlayStats | null;
    loading: boolean;
    error: string;
    onBack: () => void;
    onOpenInstance: (id: string) => void;
  };
  let { instance, stats, loading, error, onBack, onOpenInstance }: Props = $props();

  let range = $state(7);

  const detail = $derived(stats?.instances.find((item) => item.instanceId === instance.id) ?? null);
  const sessions = $derived(detail?.sessions ?? []);
  const activeDaysTotal = $derived(detail?.days.length ?? 0);
  const totalMs = $derived(detail?.totalMs ?? instance.playTimeMs ?? 0);
  const longestSession = $derived(
    sessions.reduce((max, session) => Math.max(max, session.durationMs), 0)
  );
  const averagePerDay = $derived(activeDaysTotal > 0 ? totalMs / activeDaysTotal : 0);
  const recentSessions = $derived(
    [...sessions].sort((a, b) => b.startedAt - a.startedAt).slice(0, 30)
  );

  const points = $derived(detail ? buildDailySeries(detail.days, range) : []);
  const rangeTotal = $derived(sumDuration(points));
  const rangeActiveDays = $derived(activeDayCount(points));
  const bestDay = $derived(
    points.reduce<DailyPoint | null>(
      (best, point) => (best === null || point.durationMs > best.durationMs ? point : best),
      null
    )
  );
</script>

<div class="page instance-stats-page">
  <div class="page-head instance-head">
    <div class="instance-head-main">
      <button type="button" class="back-link" onclick={onBack}>
        <Icon name="back" size={15} />{t("返回游玩统计")}
      </button>
      <div class="eyebrow">PLAY TIME · INSTANCE</div>
      <h1 class="page-title">{t("{0} 的游玩统计", [instance.name])}</h1>
      <p class="page-subtitle">
        {t("该实例的每日游玩时长与历史会话。上次游玩：{0}。", [relativeTime(instance.lastPlayedAt)])}
      </p>
    </div>
    <button type="button" class="btn instance-open" onclick={() => onOpenInstance(instance.id)}>
      {t("打开实例")}<Icon name="chevronRight" size={15} />
    </button>
  </div>

  <section class="panel panel-pad instance-hero">
    <div class="hero-main">
      <span class="hero-label">{t("总游玩时长")}</span>
      <div class="hero-value">{formatDuration(totalMs)}</div>
      <p class="hero-sub">
        {instance.lastPlayedAt
          ? t("上次游玩 {0}", [formatDateTime(instance.lastPlayedAt)])
          : t("还没有游玩记录")}
      </p>
    </div>
    <div class="instance-metrics">
      <div class="instance-metric">
        <span>{t("游玩天数")}</span>
        <strong>{t("{0} 天", [activeDaysTotal])}</strong>
      </div>
      <div class="instance-metric">
        <span>{t("最长单次")}</span>
        <strong>{formatDuration(longestSession)}</strong>
      </div>
      <div class="instance-metric">
        <span>{t("平均每天")}</span>
        <strong>{formatDuration(Math.round(averagePerDay))}</strong>
      </div>
      <div class="instance-metric">
        <span>{t("游玩次数")}</span>
        <strong>{t("{0} 次", [sessions.length])}</strong>
      </div>
    </div>
  </section>

  {#if error}
    <section class="panel panel-pad"><div class="stats-error">{error}</div></section>
  {:else if !detail}
    <section class="panel panel-pad">
      <div class="stats-loading">{loading ? t("正在读取游玩统计…") : t("暂时没有这个实例的游玩统计")}</div>
    </section>
  {:else}
    <section class="panel panel-pad trend-panel">
      <div class="section-title trend-title">
        <div class="trend-heading">
          <h3>{t("每日游玩时长")}</h3>
          <span class="trend-hint">{t("按本地日期汇总；一次跨天的会话计入开始当天。")}</span>
        </div>
        <div class="range-tabs" role="group" aria-label={t("时间范围")}>
          <button class={range === 7 ? "active" : ""} type="button" onclick={() => (range = 7)}>{t("近 7 天")}</button>
          <button class={range === 30 ? "active" : ""} type="button" onclick={() => (range = 30)}>{t("近 30 天")}</button>
          <button class={range === 0 ? "active" : ""} type="button" onclick={() => (range = 0)}>{t("全部")}</button>
        </div>
      </div>

      {#if detail.days.length === 0}
        <div class="stats-empty">
          <span class="empty-icon"><Icon name="chart" size={22} /></span>
          <strong>{t("还没有按日游玩记录")}</strong>
          <span>{t("启动一次游戏并结束后，这里会按天记录游玩时长。")}</span>
        </div>
      {:else}
        <div class="trend-summary">
          <div class="trend-metric">
            <span>{t("所选范围总时长")}</span>
            <strong>{formatDuration(rangeTotal)}</strong>
          </div>
          <div class="trend-metric">
            <span>{t("有记录的天数")}</span>
            <strong>{t("{0} 天", [rangeActiveDays])}</strong>
          </div>
          {#if bestDay && bestDay.durationMs > 0}
            <div class="trend-metric">
              <span>{t("最多的一天")}</span>
              <strong>{formatDuration(bestDay.durationMs)}</strong>
              <small>{bestDay.date}</small>
            </div>
          {/if}
        </div>
        <PlayTimeChart {points} />
        <div class="daily-section">
          <h4>{t("每日明细")}</h4>
          <DailyPlayTable {points} />
        </div>
      {/if}
    </section>

    <section class="panel panel-pad session-panel">
      <div class="section-title">
        <h3>{t("最近游玩记录")}</h3>
        <span class="tag">{t("{0} 次", [sessions.length])}</span>
      </div>
      {#if recentSessions.length === 0}
        <div class="stats-empty">{t("还没有游玩记录")}</div>
      {:else}
        <div class="session-list">
          {#each recentSessions as session (session.startedAt)}
            <div class="session-row">
              <span class="session-date">
                {formatDateKeyLong(localDateKey(new Date(session.startedAt)))}
              </span>
              <span class="session-time">
                {formatClockTime(session.startedAt)} – {formatClockTime(session.endedAt)}
              </span>
              <strong class="session-duration">{formatDuration(session.durationMs)}</strong>
            </div>
          {/each}
        </div>
        {#if sessions.length > recentSessions.length}
          <p class="session-more">{t("仅显示最近 {0} 次游玩记录。", [recentSessions.length])}</p>
        {/if}
      {/if}
    </section>
  {/if}
</div>

<style>
  .instance-stats-page {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .instance-head {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 16px;
    margin-bottom: 8px;
  }

  .instance-head-main {
    min-width: 0;
  }

  .back-link {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    margin-bottom: 10px;
    padding: 0;
    border: none;
    background: none;
    color: var(--accent);
    font-size: 12px;
    cursor: pointer;
  }

  .back-link:hover {
    text-decoration: underline;
  }

  .instance-open {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex: 0 0 auto;
  }

  .instance-hero {
    display: flex;
    align-items: stretch;
    justify-content: space-between;
    gap: 24px;
    overflow: hidden;
    background:
      radial-gradient(ellipse 70% 120% at 0% 0%, rgba(var(--gold-rgb), 0.12), transparent 62%),
      radial-gradient(ellipse 60% 100% at 100% 100%, rgba(var(--gold-rgb), 0.07), transparent 70%),
      var(--surface);
  }

  .hero-main {
    flex: 1 1 auto;
    min-width: 0;
    display: flex;
    flex-direction: column;
    justify-content: center;
    padding: 6px 4px;
  }

  .hero-label {
    color: var(--muted-2);
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.16em;
  }

  .hero-value {
    margin-top: 10px;
    font-size: clamp(30px, 3.4vw, 44px);
    font-weight: 680;
    letter-spacing: -0.045em;
    line-height: 1.15;
    color: var(--text);
  }

  .hero-sub {
    margin-top: 10px;
    color: var(--muted);
    font-size: 12px;
  }

  .instance-metrics {
    display: grid;
    flex: 0 1 520px;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 10px;
  }

  .instance-metric {
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-width: 0;
    padding: 13px 14px;
    border: 1px solid var(--border);
    border-radius: 13px;
    background: var(--surface-soft);
  }

  .instance-metric span {
    color: var(--muted-2);
    font-size: 10.5px;
  }

  .instance-metric strong {
    color: var(--text);
    font-size: 14px;
    font-weight: 650;
    white-space: nowrap;
  }

  .trend-title {
    align-items: flex-start;
  }

  .trend-heading {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .trend-hint {
    color: var(--muted-2);
    font-size: 11px;
  }

  .range-tabs {
    display: inline-flex;
    flex: 0 0 auto;
    gap: 3px;
    padding: 3px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface-soft);
  }

  .range-tabs button {
    padding: 5px 11px;
    border: none;
    border-radius: 7px;
    background: transparent;
    color: var(--muted);
    font-size: 11.5px;
    cursor: pointer;
  }

  .range-tabs button.active {
    background: rgba(var(--accent-rgb), 0.16);
    color: var(--text);
    font-weight: 620;
  }

  .trend-summary {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    margin: 12px 0 14px;
  }

  .trend-metric {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 135px;
    padding: 10px 13px;
    border: 1px solid var(--border);
    border-radius: 11px;
    background: var(--surface-soft);
  }

  .trend-metric span {
    color: var(--muted-2);
    font-size: 10.5px;
  }

  .trend-metric strong {
    color: var(--text);
    font-size: 15px;
    font-weight: 650;
  }

  .trend-metric small {
    color: var(--muted-2);
    font-size: 10px;
  }

  .daily-section {
    margin-top: 14px;
    padding-top: 12px;
    border-top: 1px solid var(--border);
  }

  .daily-section h4 {
    margin: 0;
    color: var(--text);
    font-size: 13px;
    font-weight: 620;
  }

  .stats-loading,
  .stats-error {
    padding: 22px 8px;
    color: var(--muted);
    font-size: 12px;
    text-align: center;
  }

  .stats-error {
    color: var(--danger, #e37c7c);
  }

  .stats-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 26px 12px;
    color: var(--muted);
    font-size: 12px;
    text-align: center;
  }

  .stats-empty strong {
    color: var(--text);
    font-size: 14px;
    font-weight: 620;
  }

  .empty-icon {
    display: grid;
    place-items: center;
    width: 46px;
    height: 46px;
    margin-bottom: 6px;
    border: 1px solid var(--border);
    border-radius: 14px;
    background: var(--surface-soft);
    color: var(--muted-2);
  }

  .session-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .session-row {
    display: grid;
    grid-template-columns: minmax(180px, 1.2fr) 140px minmax(120px, 1fr);
    align-items: center;
    gap: 12px;
    padding: 8px 12px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface-soft);
    font-size: 12px;
  }

  .session-date {
    color: var(--text);
    font-weight: 580;
  }

  .session-time {
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }

  .session-duration {
    color: var(--text);
    font-weight: 620;
    text-align: right;
  }

  .session-more {
    margin-top: 8px;
    color: var(--muted-2);
    font-size: 11px;
  }

  @media (max-width: 1050px) {
    .instance-hero {
      flex-direction: column;
    }

    .instance-metrics {
      flex: 1 1 auto;
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
</style>
