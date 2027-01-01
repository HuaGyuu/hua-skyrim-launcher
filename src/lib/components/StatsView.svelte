<script lang="ts">
  import type { Dashboard, PlayStats, RunningGame } from "../types";
  import type { DailyPoint } from "../playStats";
  import { formatDateTime, formatDuration, formatDurationShort, relativeTime } from "../format";
  import { activeDayCount, buildDailySeries, sumDuration } from "../playStats";
  import { t } from "../i18n.svelte";
  import Icon from "./Icon.svelte";
  import PlayTimeChart from "./PlayTimeChart.svelte";
  import DailyPlayTable from "./DailyPlayTable.svelte";
  import PlayHeatmap from "./PlayHeatmap.svelte";

  type Props = {
    dashboard: Dashboard;
    running: RunningGame[];
    stats: PlayStats | null;
    statsLoading: boolean;
    statsError: string;
    onOpenInstanceStats: (id: string) => void;
  };
  let { dashboard, running, stats, statsLoading, statsError, onOpenInstanceStats }: Props = $props();

  let range = $state(7);

  const instances = $derived(
    [...dashboard.instances].sort((a, b) => (b.playTimeMs ?? 0) - (a.playTimeMs ?? 0))
  );
  const totalMs = $derived(instances.reduce((sum, item) => sum + (item.playTimeMs ?? 0), 0));
  const playedCount = $derived(instances.filter((item) => (item.playTimeMs ?? 0) > 0).length);
  const longest = $derived(instances.find((item) => (item.playTimeMs ?? 0) > 0) ?? null);
  const maxMs = $derived(Math.max(1, ...instances.map((item) => item.playTimeMs ?? 0)));
  const runningIds = $derived(new Set(running.map((game) => game.instanceId)));
  const runningGames = $derived(
    running
      .map((game) => ({
        game,
        name: dashboard.instances.find((item) => item.id === game.instanceId)?.name ?? game.instanceId
      }))
      .slice(0, 3)
  );
  const statsById = $derived(new Map((stats?.instances ?? []).map((item) => [item.instanceId, item])));

  const points = $derived(stats ? buildDailySeries(stats.days, range) : []);
  const rangeTotal = $derived(sumDuration(points));
  const rangeActiveDays = $derived(activeDayCount(points));
  const rangeAverage = $derived(rangeActiveDays > 0 ? rangeTotal / rangeActiveDays : 0);
  const bestDay = $derived(
    points.reduce<DailyPoint | null>(
      (best, point) => (best === null || point.durationMs > best.durationMs ? point : best),
      null
    )
  );

  function barWidth(ms: number): string {
    if (!ms || ms <= 0) return "0%";
    return `${Math.max(4, Math.min(100, (ms / maxMs) * 100))}%`;
  }

  function instanceDayCount(id: string): number {
    return statsById.get(id)?.days.length ?? 0;
  }
</script>

<div class="page stats-page">
  <div class="page-head">
    <div>
      <div class="eyebrow">PLAY TIME</div>
      <h1 class="page-title">{t("游玩统计")}</h1>
      <p class="page-subtitle">
        {t("记录每一次在实例中度过的天际时光，游戏结束后自动结算。")}
      </p>
    </div>
  </div>

  <section class="panel panel-pad stats-hero">
    <div class="hero-main">
      <span class="hero-label">{t("总游玩时长")}</span>
      <div class="hero-value">{formatDuration(totalMs)}</div>
      <p class="hero-sub">
        {t("共 {0} 个实例 · {1} 个有游玩记录", [instances.length, playedCount])}{#if running.length}{t(" · {0} 个正在运行", [running.length])}{/if}
      </p>
    </div>
    <div class="hero-side">
      <div class="hero-tile">
        <span class="hero-tile-label"><Icon name="clock" size={14} />{t("最长游玩")}</span>
        {#if longest}
          <strong title={longest.name}>{longest.name}</strong>
          <small>{formatDuration(longest.playTimeMs)}</small>
        {:else}
          <strong>{t("尚未开始")}</strong>
          <small>{t("启动一次游戏就会被记录")}</small>
        {/if}
      </div>
      <div class="hero-tile">
        <span class="hero-tile-label"><Icon name="play" size={13} />{t("当前运行")}</span>
        {#if runningGames.length}
          <strong>{t("{0} 个实例运行中", [running.length])}</strong>
          <small>
            {#each runningGames as item, index (item.game.instanceId)}
              {index > 0 ? t("、") : ""}{item.name} {formatDurationShort(item.game.elapsedMs)}
            {/each}{#if running.length > runningGames.length}…{/if}
          </small>
        {:else}
          <strong>{t("没有正在运行的游戏")}</strong>
          <small>{t("从实例列表或详情页启动游戏")}</small>
        {/if}
      </div>
    </div>
  </section>

  <section class="panel panel-pad stats-trend-panel">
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

    {#if statsError}
      <div class="stats-error">{statsError}</div>
    {:else if !stats}
      <div class="stats-loading">{statsLoading ? t("正在读取游玩统计…") : t("暂无游玩统计")}</div>
    {:else if stats.days.length === 0}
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
        <div class="trend-metric">
          <span>{t("平均每个游玩日")}</span>
          <strong>{formatDuration(Math.round(rangeAverage))}</strong>
        </div>
        {#if bestDay && bestDay.durationMs > 0}
          <div class="trend-metric trend-best">
            <span>{t("最多的一天")}</span>
            <strong>{formatDuration(bestDay.durationMs)}</strong>
            <small>{bestDay.date}</small>
          </div>
        {/if}
      </div>
      <PlayTimeChart {points} />
      <p class="trend-caption">
        <Icon name="info" size={13} />
        {t("鼠标悬停在折线上可查看当天详情；下方列出有游玩记录的日期。")}
      </p>
      <div class="daily-section">
        <h4>{t("每日明细")}</h4>
        <DailyPlayTable {points} />
      </div>
    {/if}
  </section>

  {#if stats && stats.days.length > 0}
    <section class="panel panel-pad stats-heatmap-panel">
      <PlayHeatmap days={stats.days} />
    </section>
  {/if}

  <section class="panel panel-pad stats-list-panel">
    <div class="section-title">
      <h3>{t("各实例时长")}</h3>
      <span class="tag">{t("{0} 个实例", [instances.length])}</span>
    </div>

    {#if instances.length === 0}
      <div class="stats-empty">
        <span class="empty-icon"><Icon name="chart" size={22} /></span>
        <strong>{t("还没有实例")}</strong>
        <span>{t("先在“我的实例”里创建一个实例并启动游戏，时长会自动统计。")}</span>
      </div>
    {:else}
      <div class="play-list">
        {#each instances as instance, index (instance.id)}
          <button
            type="button"
            class={`play-row accent-${instance.accent || "frost"}`}
            onclick={() => onOpenInstanceStats(instance.id)}
            title={t("查看实例统计：{0}", [instance.name])}
          >
            <span class="play-rank">{String(index + 1).padStart(2, "0")}</span>
            <span class="play-identity">
              <span class="play-name">
                <span class="play-dot"></span>
                <span class="play-name-text">{instance.name}</span>
                {#if runningIds.has(instance.id)}
                  <span class="running-tag">{t("运行中")}</span>
                {/if}
              </span>
              <span class="play-meta">
                {t("上次游玩 {0} · {1} 个 Mod · {2} 个存档", [relativeTime(instance.lastPlayedAt), instance.modCount, instance.saveCount])}{#if instanceDayCount(instance.id) > 0}{" · "}{t("游玩 {0} 天", [instanceDayCount(instance.id)])}{/if}
              </span>
              <span class="play-bar" aria-hidden="true">
                <span class="play-bar-fill" style={`width: ${barWidth(instance.playTimeMs ?? 0)};`}></span>
              </span>
            </span>
            <span class="play-time">
              <strong>{formatDuration(instance.playTimeMs ?? 0)}</strong>
              <small>{instance.lastPlayedAt ? formatDateTime(instance.lastPlayedAt) : t("尚未游玩")}</small>
            </span>
            <span class="play-arrow"><Icon name="chevronRight" size={16} /></span>
          </button>
        {/each}
      </div>
      {#if playedCount === 0}
        <p class="stats-tip">
          <Icon name="info" size={14} />
          {t("还没有游玩记录。启动游戏后会自动开始计时，停止或退出游戏时结算到对应实例。")}
        </p>
      {/if}
    {/if}
  </section>
</div>

<style>
  .stats-page {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .stats-page .page-head {
    margin-bottom: 8px;
  }

  .stats-hero {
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

  .hero-side {
    display: grid;
    flex: 0 1 380px;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }

  .hero-tile {
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-width: 0;
    padding: 13px 14px;
    border: 1px solid var(--border);
    border-radius: 13px;
    background: var(--surface-soft);
  }

  .hero-tile-label {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--muted-2);
    font-size: 10.5px;
    letter-spacing: 0.04em;
  }

  .hero-tile strong {
    overflow: hidden;
    color: var(--text);
    font-size: 13px;
    font-weight: 620;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .hero-tile small {
    overflow: hidden;
    color: var(--muted);
    font-size: 10.5px;
    line-height: 1.45;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .stats-trend-panel {
    min-height: 160px;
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

  .range-tabs button:hover {
    color: var(--text);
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

  .trend-caption {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 4px;
    color: var(--muted-2);
    font-size: 11px;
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

  .stats-list-panel {
    min-height: 160px;
  }

  .play-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .play-row {
    position: relative;
    display: grid;
    grid-template-columns: 34px minmax(0, 1fr) auto 20px;
    align-items: center;
    gap: 12px;
    width: 100%;
    padding: 12px 14px;
    border: 1px solid var(--border);
    border-radius: 13px;
    background: var(--surface-soft);
    text-align: left;
    transition:
      border-color 0.18s ease,
      background 0.18s ease,
      transform 0.18s var(--ease-out);
  }

  .play-row:hover {
    border-color: rgba(var(--accent-rgb), 0.36);
    background: rgba(var(--accent-rgb), 0.06);
    transform: translateY(-1px);
  }

  .play-rank {
    color: var(--muted-2);
    font-size: 11px;
    font-weight: 650;
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.08em;
  }

  .play-identity {
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-width: 0;
  }

  .play-name {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
  }

  .play-dot {
    width: 7px;
    height: 7px;
    flex: 0 0 auto;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: 0 0 9px rgba(var(--accent-rgb), 0.65);
  }

  .play-name-text {
    overflow: hidden;
    color: var(--text);
    font-size: 13.5px;
    font-weight: 620;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .running-tag {
    flex: 0 0 auto;
    padding: 1px 7px;
    border: 1px solid rgba(76, 195, 138, 0.34);
    border-radius: 99px;
    background: rgba(76, 195, 138, 0.1);
    color: var(--text);
    font-size: 10px;
    font-weight: 600;
  }

  .play-meta {
    overflow: hidden;
    color: var(--muted-2);
    font-size: 11px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .play-bar {
    display: block;
    height: 4px;
    max-width: 420px;
    margin-top: 2px;
    overflow: hidden;
    border-radius: 99px;
    background: rgba(var(--accent-rgb), 0.12);
  }

  .play-bar-fill {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: linear-gradient(90deg, var(--accent), rgba(var(--accent-rgb), 0.65));
    transition: width 0.4s var(--ease-out);
  }

  .play-time {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 3px;
    min-width: 118px;
    text-align: right;
  }

  .play-time strong {
    color: var(--text);
    font-size: 13px;
    font-weight: 650;
    white-space: nowrap;
  }

  .play-time small {
    color: var(--muted-2);
    font-size: 10.5px;
    white-space: nowrap;
  }

  .play-arrow {
    display: grid;
    place-items: center;
    color: var(--muted-2);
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

  .stats-tip {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 12px;
    color: var(--muted);
    font-size: 11.5px;
  }

  @media (max-width: 1050px) {
    .stats-hero {
      flex-direction: column;
    }

    .hero-side {
      flex: 1 1 auto;
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }

  @media (max-width: 760px) {
    .play-row {
      grid-template-columns: minmax(0, 1fr) auto 18px;
    }

    .play-rank {
      display: none;
    }

    .play-time small {
      display: none;
    }
  }
</style>
