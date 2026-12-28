<script lang="ts">
  import type { Dashboard, RunningGame } from "../types";
  import { formatDateTime, formatDuration, formatDurationShort, relativeTime } from "../format";
  import { t } from "../i18n.svelte";
  import Icon from "./Icon.svelte";

  type Props = {
    dashboard: Dashboard;
    running: RunningGame[];
    onOpenInstance: (id: string) => void;
  };
  let { dashboard, running, onOpenInstance }: Props = $props();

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

  function barWidth(ms: number): string {
    if (!ms || ms <= 0) return "0%";
    return `${Math.max(4, Math.min(100, (ms / maxMs) * 100))}%`;
  }
</script>

<div class="page stats-page">
  <div class="page-head">
    <div>
      <div class="eyebrow">PLAY TIME</div>
      <h1 class="page-title">{t("游玩统计", "Playtime")}</h1>
      <p class="page-subtitle">
        {t(
          "记录每一次在实例中度过的天际时光，游戏结束后自动结算。",
          "Track every hour you spend in each instance; sessions are counted when the game exits."
        )}
      </p>
    </div>
  </div>

  <section class="panel panel-pad stats-hero">
    <div class="hero-main">
      <span class="hero-label">{t("总游玩时长", "Total playtime")}</span>
      <div class="hero-value">{formatDuration(totalMs)}</div>
      <p class="hero-sub">
        {t(
          `共 ${instances.length} 个实例 · ${playedCount} 个有游玩记录`,
          `${instances.length} instance(s) · ${playedCount} with playtime`
        )}{#if running.length}{t(` · ${running.length} 个正在运行`, ` · ${running.length} running`)}{/if}
      </p>
    </div>
    <div class="hero-side">
      <div class="hero-tile">
        <span class="hero-tile-label"><Icon name="clock" size={14} />{t("最长游玩", "Most played")}</span>
        {#if longest}
          <strong title={longest.name}>{longest.name}</strong>
          <small>{formatDuration(longest.playTimeMs)}</small>
        {:else}
          <strong>{t("尚未开始", "Not started yet")}</strong>
          <small>{t("启动一次游戏就会被记录", "Playtime is recorded after the first launch")}</small>
        {/if}
      </div>
      <div class="hero-tile">
        <span class="hero-tile-label"><Icon name="play" size={13} />{t("当前运行", "Running now")}</span>
        {#if runningGames.length}
          <strong>{t(`${running.length} 个实例运行中`, `${running.length} instance(s) running`)}</strong>
          <small>
            {#each runningGames as item, index (item.game.instanceId)}
              {index > 0 ? t("、", ", ") : ""}{item.name} {formatDurationShort(item.game.elapsedMs)}
            {/each}{#if running.length > runningGames.length}…{/if}
          </small>
        {:else}
          <strong>{t("没有正在运行的游戏", "No game is running")}</strong>
          <small>{t("从实例列表或详情页启动游戏", "Launch a game from the instance list or detail page")}</small>
        {/if}
      </div>
    </div>
  </section>

  <section class="panel panel-pad stats-list-panel">
    <div class="section-title">
      <h3>{t("各实例时长", "Playtime by instance")}</h3>
      <span class="tag">{t(`${instances.length} 个实例`, `${instances.length} instance(s)`)}</span>
    </div>

    {#if instances.length === 0}
      <div class="stats-empty">
        <span class="empty-icon"><Icon name="chart" size={22} /></span>
        <strong>{t("还没有实例", "No instances yet")}</strong>
        <span>{t("先在“我的实例”里创建一个实例并启动游戏，时长会自动统计。", "Create an instance on “My Instances” and launch the game; playtime is tracked automatically.")}</span>
      </div>
    {:else}
      <div class="play-list">
        {#each instances as instance, index (instance.id)}
          <button
            type="button"
            class={`play-row accent-${instance.accent || "frost"}`}
            onclick={() => onOpenInstance(instance.id)}
            title={t(`进入实例：${instance.name}`, `Open instance: ${instance.name}`)}
          >
            <span class="play-rank">{String(index + 1).padStart(2, "0")}</span>
            <span class="play-identity">
              <span class="play-name">
                <span class="play-dot"></span>
                <span class="play-name-text">{instance.name}</span>
                {#if runningIds.has(instance.id)}
                  <span class="running-tag">{t("运行中", "Running")}</span>
                {/if}
              </span>
              <span class="play-meta">
                {t(
                  `上次游玩 ${relativeTime(instance.lastPlayedAt)} · ${instance.modCount} 个 Mod · ${instance.saveCount} 个存档`,
                  `Last played ${relativeTime(instance.lastPlayedAt)} · ${instance.modCount} mods · ${instance.saveCount} saves`
                )}
              </span>
              <span class="play-bar" aria-hidden="true">
                <span class="play-bar-fill" style={`width: ${barWidth(instance.playTimeMs ?? 0)};`}></span>
              </span>
            </span>
            <span class="play-time">
              <strong>{formatDuration(instance.playTimeMs ?? 0)}</strong>
              <small>{instance.lastPlayedAt ? formatDateTime(instance.lastPlayedAt) : t("尚未游玩", "Never played")}</small>
            </span>
            <span class="play-arrow"><Icon name="chevronRight" size={16} /></span>
          </button>
        {/each}
      </div>
      {#if playedCount === 0}
        <p class="stats-tip">
          <Icon name="info" size={14} />
          {t(
            "还没有游玩记录。启动游戏后会自动开始计时，停止或退出游戏时结算到对应实例。",
            "No playtime recorded yet. Timing starts when the game launches and is added to the instance when you stop or exit the game."
          )}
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
