<script lang="ts">
  import type { SaveDetail, SaveMiscStat } from "../types";
  import { formatBytes, formatGameDate, formatGameTime, relativeTime } from "../format";
  import { intlLocale, t } from "../i18n.svelte";
  import { raceLabel, sexLabel } from "../saveDisplay";
  import { HIGHLIGHT_STAT_NAMES, miscCategoryLabel, statLabel, statValue } from "../saveStats";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  type Props = {
    saveDetail: SaveDetail;
    detailed?: boolean;
  };
  let { saveDetail, detailed = false }: Props = $props();

  let allPluginsOpen = $state(false);
  let coverOpen = $state(false);
  let missingListEl = $state<HTMLDivElement | null>(null);
  let missingListClipped = $state(false);

  const pluginInfo = $derived(saveDetail.plugins);
  const saveTime = $derived(saveDetail.writtenAt ?? saveDetail.modifiedAt);
  const xpPercent = $derived.by(() => {
    if (!(saveDetail.levelUpXp > 0)) return 0;
    const value = Math.round((saveDetail.currentXp / saveDetail.levelUpXp) * 100);
    return Math.max(0, Math.min(100, value));
  });
  const missingPlugins = $derived(pluginInfo?.missing ?? []);
  const missingLower = $derived(new Set(missingPlugins.map((name) => name.toLowerCase())));
  const missingPreview = $derived(pluginInfo?.missing.slice(0, 8) ?? []);
  const gameDateText = $derived(formatGameDate(saveDetail.gameDate));
  const gameTimeText = $derived(formatGameTime(saveDetail.gameDate));
  const relative = $derived(relativeTime(saveTime));
  const miscStats = $derived(saveDetail.miscStats ?? []);
  const statGroups = $derived.by(() => {
    const groups = new Map<number, SaveMiscStat[]>();
    for (const stat of miscStats) {
      // "Favorite X" values are internal form IDs/indices, not readable counts.
      if (stat.name.startsWith("Favorite ")) continue;
      const list = groups.get(stat.category) ?? [];
      list.push(stat);
      groups.set(stat.category, list);
    }
    return [...groups.entries()]
      .sort(([a], [b]) => a - b)
      .map(([category, stats]) => ({
        category,
        stats: [...stats].sort((a, b) => Number(b.value !== 0) - Number(a.value !== 0))
      }));
  });
  const statCount = $derived(statGroups.reduce((total, group) => total + group.stats.length, 0));
  const numberFormatter = $derived(new Intl.NumberFormat(intlLocale()));
  const highlights = $derived(
    HIGHLIGHT_STAT_NAMES.map((name) => ({
      name,
      label: statLabel(name),
      value: statValue(miscStats, name)
    }))
  );

  function pluginInactive(name: string): boolean {
    return missingLower.has(name.toLowerCase());
  }

  // Keep the one-line plugin strip faded at the right edge only when the
  // chips actually overflow.
  $effect(() => {
    if (!missingPreview.length) {
      missingListClipped = false;
      return;
    }
    const list = missingListEl;
    if (!list) return;
    const measure = () => {
      missingListClipped = list.scrollWidth > list.clientWidth + 1;
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(list);
    return () => observer.disconnect();
  });
</script>

<div class="save-hero">
  <div class="save-shot">
    {#if saveDetail.cover}
      <button
        type="button"
        class="save-shot-open"
        onclick={() => (coverOpen = true)}
        title={t("查看大图")}
        aria-label={t("查看大图")}
      >
        <img src={saveDetail.cover} alt={t("存档截图")} />
      </button>
    {:else}
      <Icon name="save" size={36} />
    {/if}
    <span class="save-shot-time">{relative}</span>
  </div>
  <div class="save-identity">
    <div class="save-char" title={saveDetail.playerName}>{saveDetail.playerName || "—"}</div>
    <div class="save-tags">
      <span class="tag gold">{t("等级 {0}", [saveDetail.playerLevel])}</span>
      <span class="tag">{raceLabel(saveDetail.race)}</span>
      <span class="tag">{sexLabel(saveDetail.sex)}</span>
      {#if saveDetail.hasCoSave}<span class="tag success">.skse</span>{/if}
    </div>
    <div class="save-xp">
      <div class="save-xp-head">
        <span>{t("经验")}</span>
        <span>
          {Math.max(0, Math.round(saveDetail.currentXp))} / {Math.max(0, Math.round(saveDetail.levelUpXp))}
        </span>
      </div>
      <div class="save-xp-track">
        <div class="save-xp-fill" style={`width: ${xpPercent}%`}></div>
      </div>
    </div>
  </div>
</div>

<dl class="save-facts">
  <div class="save-fact">
    <dt>{t("位置")}</dt>
    <dd title={saveDetail.playerLocation}>{saveDetail.playerLocation || "—"}</dd>
  </div>
  <div class="save-fact">
    <dt>{t("游戏内日期")}</dt>
    <dd title={gameDateText}>{gameDateText}</dd>
  </div>
  <div class="save-fact">
    <dt>{t("游戏内时间")}</dt>
    <dd>{gameTimeText}</dd>
  </div>
  <div class="save-fact">
    <dt>{t("文件大小")}</dt>
    <dd>{formatBytes(saveDetail.sizeBytes)}</dd>
  </div>
  <div class="save-fact">
    <dt>{t("存档编号")}</dt>
    <dd>#{saveDetail.saveNumber}</dd>
  </div>
</dl>

<div class="save-plugins">
  {#if pluginInfo}
    <div class="save-plugin-stats">
      <div class="save-plugin-stat">
        <strong>{pluginInfo.savedCount + pluginInfo.savedLightCount}</strong>
        <span>{t("存档插件")}</span>
      </div>
      <div class="save-plugin-stat">
        <strong>{pluginInfo.activeCount}</strong>
        <span>{t("当前实例启用")}</span>
      </div>
      {#if pluginInfo.savedLightCount > 0}
        <div class="save-plugin-stat">
          <strong>{pluginInfo.savedLightCount}</strong>
          <span>{t("轻量插件")}</span>
        </div>
      {/if}
    </div>
    {#if pluginInfo.missing.length > 0}
      <div class="save-plugin-note warn with-action">
        <span class="save-note-icon"><Icon name="alert" size={14} /></span>
        <span class="save-plugin-warning-text">
          {t("有 {0} 个插件在当前实例中未启用", [pluginInfo.missing.length])}
        </span>
        <button
          class="save-plugin-all"
          type="button"
          aria-haspopup="dialog"
          onclick={() => (allPluginsOpen = true)}
        >
          <Icon name="eye" size={13} />
          {t("显示全部")}
        </button>
      </div>
      <div
        class={`save-missing-list${missingListClipped ? " clipped" : ""}`}
        bind:this={missingListEl}
      >
        {#each missingPreview as name (name)}
          <span class="save-missing-chip" title={name}>{name}</span>
        {/each}
      </div>
    {:else}
      <div class="save-plugin-note ok with-action">
        <span class="save-note-icon"><Icon name="check" size={14} /></span>
        <span class="save-plugin-warning-text">{t("与当前实例启用列表一致")}</span>
        {#if pluginInfo.savedPlugins.length > 0}
          <button
            class="save-plugin-all"
            type="button"
            aria-haspopup="dialog"
            onclick={() => (allPluginsOpen = true)}
          >
            <Icon name="eye" size={13} />
            {t("显示全部")}
          </button>
        {/if}
      </div>
    {/if}
    {#if pluginInfo.addedCount > 0}
      <div class="save-plugin-note">
        <span class="save-note-icon"><Icon name="info" size={14} /></span>
        <span>{t("当前比存档多启用 {0} 个插件", [pluginInfo.addedCount])}</span>
      </div>
    {/if}
  {:else}
    <div class="save-plugin-note">
      <span class="save-note-icon"><Icon name="info" size={14} /></span>
      <span>{t("无法读取这个存档的插件列表")}</span>
    </div>
  {/if}
</div>

{#if !detailed && saveDetail.miscStats && saveDetail.miscStats.length > 0}
  <div class="save-highlights" aria-label={t("角色统计")}>
    {#each highlights as item (item.name)}
      <div class="save-highlight">
        <strong>{item.value === null ? "—" : numberFormatter.format(item.value)}</strong>
        <span>{item.label}</span>
      </div>
    {/each}
  </div>
{/if}

{#if detailed && statCount > 0}
  <section class="save-stats">
    <div class="save-stats-head">
      <div>
        <div class="eyebrow">MISC STATS</div>
        <h3>{t("角色统计")}</h3>
      </div>
      <span class="save-stats-count">{t("共 {0} 项", [statCount])}</span>
    </div>
    {#each statGroups as group (group.category)}
      <div class="save-stats-group">
        <h4>{miscCategoryLabel(group.category)}</h4>
        <dl class="save-stats-grid">
          {#each group.stats as stat (stat.name)}
            <div class={`save-stat${stat.value === 0 ? " zero" : ""}`}>
              <dt title={statLabel(stat.name)}>{statLabel(stat.name)}</dt>
              <dd>{numberFormatter.format(stat.value)}</dd>
            </div>
          {/each}
        </dl>
      </div>
    {/each}
  </section>
{:else if detailed && saveDetail.miscStats === null}
  <div class="save-plugin-note">
    <span class="save-note-icon"><Icon name="info" size={14} /></span>
    <span>{t("无法读取角色统计")}</span>
  </div>
{/if}

<div class="save-file" title={saveDetail.fileName}>
  <span>{t("文件名")}</span>
  <code>{saveDetail.fileName}</code>
</div>

<Modal
  open={allPluginsOpen}
  title={t("存档插件列表")}
  subtitle={t("共 {0} 个插件，{1} 个未在当前实例启用", [
    pluginInfo?.savedPlugins.length ?? 0,
    pluginInfo?.missing.length ?? 0
  ])}
  width="680px"
  onClose={() => (allPluginsOpen = false)}
>
  <div class="missing-modal-list plugin-list-modal">
    {#each pluginInfo?.savedPlugins ?? [] as name, index (name)}
      <div class={`missing-modal-item${pluginInactive(name) ? " inactive" : ""}`}>
        <span class="missing-modal-index">{index + 1}</span>
        <code title={name}>{name}</code>
        <span class={`tag ${pluginInactive(name) ? "danger" : "success"}`}>
          {pluginInactive(name) ? t("未启用") : t("已启用")}
        </span>
      </div>
    {/each}
  </div>
  {#snippet footer()}
    <button class="btn btn-primary" type="button" onclick={() => (allPluginsOpen = false)}>
      {t("关闭")}
    </button>
  {/snippet}
</Modal>

<Modal
  open={coverOpen && Boolean(saveDetail.cover)}
  title={t("存档截图")}
  width="min(960px, calc(100vw - 64px))"
  onClose={() => (coverOpen = false)}
>
  {#if saveDetail.cover}
    <img class="save-preview-image" src={saveDetail.cover} alt={t("存档截图")} />
  {/if}
</Modal>

<style>
  .save-preview-image {
    display: block;
    max-width: 100%;
    max-height: calc(100vh - 220px);
    margin: 0 auto;
    border-radius: 8px;
    object-fit: contain;
  }
</style>
