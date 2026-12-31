<script lang="ts">
  import { untrack } from "svelte";
  import type { Dashboard, RunningGame, SaveDetail } from "../types";
  import { api, errorText } from "../api";
  import {
    formatBytes,
    formatDateTime,
    formatDurationShort,
    formatGameDate,
    formatGameTime,
    relativeTime
  } from "../format";
  import { t } from "../i18n.svelte";
  import Icon from "./Icon.svelte";
  import RuneArt from "./RuneArt.svelte";
  import Select from "./Select.svelte";
  import Modal from "./Modal.svelte";

  type Props = {
    dashboard: Dashboard;
    busyId: string | null;
    stoppingId: string | null;
    running: RunningGame[];
    onOpenInstance: (id: string) => void;
    onLaunch: (id: string) => void;
    onStop: (id: string) => void;
  };
  let {
    dashboard,
    busyId,
    stoppingId,
    running,
    onOpenInstance,
    onLaunch,
    onStop
  }: Props = $props();

  const SELECTED_INSTANCE_KEY = "hsl.home.selectedInstance";
  const RACE_LABELS: Record<string, string> = {
    NordRace: "诺德人",
    DarkElfRace: "暗精灵",
    HighElfRace: "高精灵",
    WoodElfRace: "木精灵",
    BretonRace: "布莱顿人",
    RedguardRace: "红卫人",
    ArgonianRace: "亚龙人",
    KhajiitRace: "虎人",
    OrcRace: "兽人",
    ImperialRace: "帝国人"
  };

  const base = $derived(dashboard.base);
  const accentClass = (accent: string) => `accent-${accent || "frost"}`;
  // SKSE 警告不再在主页横幅里重复：实例自己的 Mod 也可以提供 skse64_loader.exe，
  // 本体的 SKSE 状态已经由上方横幅里的标签单独表示。
  const warningText = $derived(
    (base?.warnings ?? []).filter((warning) => !warning.toLowerCase().includes("skse64")).join("  ·  ")
  );
  const runningById = $derived(
    new Map<string, RunningGame>(running.map((game) => [game.instanceId, game]))
  );
  let selectedId = $state("");
  let saveDetail = $state<SaveDetail | null>(null);
  let saveLoading = $state(false);
  let saveError = $state("");
  let saveRequest = 0;
  let lastSaveKey = "";
  let missingOpen = $state(false);
  let missingListEl = $state<HTMLDivElement | null>(null);
  let missingListClipped = $state(false);

  const selectedInstance = $derived(
    dashboard.instances.find((item) => item.id === selectedId) ?? null
  );
  const selectedGame = $derived(runningById.get(selectedId) ?? null);
  const instanceOptions = $derived(
    dashboard.instances.map((item) => ({ value: item.id, label: item.name }))
  );
  const pluginInfo = $derived(saveDetail?.plugins ?? null);
  const saveTime = $derived(saveDetail ? (saveDetail.writtenAt ?? saveDetail.modifiedAt) : 0);
  const xpPercent = $derived.by(() => {
    const detail = saveDetail;
    if (!detail || !(detail.levelUpXp > 0)) return 0;
    const value = Math.round((detail.currentXp / detail.levelUpXp) * 100);
    return Math.max(0, Math.min(100, value));
  });
  const missingPlugins = $derived(pluginInfo?.missing ?? []);
  const missingPreview = $derived(pluginInfo?.missing.slice(0, 8) ?? []);
  const gameDateText = $derived(formatGameDate(saveDetail?.gameDate));
  const gameTimeText = $derived(formatGameTime(saveDetail?.gameDate));
  const launchBusy = $derived(selectedId !== "" && busyId === selectedId);
  const launchStopping = $derived(selectedId !== "" && stoppingId === selectedId);
  const launchDisabled = $derived(
    !selectedInstance || !base?.valid || busyId !== null || stoppingId !== null
  );
  const characterName = $derived(
    saveDetail?.playerName?.trim() ? saveDetail.playerName : saveLoading ? "…" : "—"
  );
  const characterLine = $derived.by(() => {
    if (!selectedInstance) return t("还没有实例");
    if (saveError) return t("无法读取存档");
    if (saveDetail) {
      const race = raceLabel(saveDetail.race);
      const place = saveDetail.playerLocation ? ` · ${saveDetail.playerLocation}` : "";
      return `${t("等级 {0}", [saveDetail.playerLevel])} · ${race}${place}`;
    }
    return saveLoading ? t("正在读取存档…") : t("还没有存档");
  });

  function raceLabel(race: string): string {
    if (!race) return "—";
    const vampire = /Vampire$/i.test(race);
    const key = RACE_LABELS[race.replace(/Vampire$/i, "")];
    if (!key) return race;
    return vampire ? `${t(key)} · ${t("吸血鬼")}` : t(key);
  }

  function sexLabel(sex: number): string {
    if (sex === 0) return t("男");
    if (sex === 1) return t("女");
    return "—";
  }

  function rememberSelected(id: string) {
    try {
      localStorage.setItem(SELECTED_INSTANCE_KEY, id);
    } catch {
      // 本地存储不可用时只在本次运行内记住选择。
    }
  }

  function selectInstance(id: string) {
    if (id === selectedId) return;
    selectedId = id;
    rememberSelected(id);
  }

  // Keep the selected instance valid when instances are created, renamed
  // through a refresh, or deleted. The default is the instance that was
  // played most recently (or is running right now); only when no instance
  // has ever been played do we fall back to the last manual choice / first.
  $effect(() => {
    const list = dashboard.instances;
    if (list.length === 0) {
      if (selectedId !== "") selectedId = "";
      return;
    }
    if (list.some((item) => item.id === selectedId)) return;
    const runningInstance = list.find((item) => runningById.has(item.id));
    let recent: (typeof list)[number] | null = null;
    for (const item of list) {
      if (!item.lastPlayedAt || item.lastPlayedAt <= 0) continue;
      if (!recent || item.lastPlayedAt > (recent.lastPlayedAt ?? 0)) recent = item;
    }
    let preferred = runningInstance?.id ?? recent?.id ?? "";
    if (!preferred) {
      let remembered = "";
      try {
        remembered = localStorage.getItem(SELECTED_INSTANCE_KEY) ?? "";
      } catch {
        // Ignore unavailable local storage.
      }
      preferred = list.some((item) => item.id === remembered) ? remembered : list[0].id;
    }
    selectedId = preferred;
  });

  async function loadSaveDetail(id: string, reset: boolean) {
    const request = ++saveRequest;
    if (reset) {
      saveDetail = null;
      saveError = "";
    }
    saveLoading = id !== "";
    if (!id) return;
    try {
      const detail = await api.getLatestSaveDetail(id);
      if (request !== saveRequest || id !== selectedId) return;
      saveDetail = detail;
      saveError = "";
    } catch (error) {
      if (request !== saveRequest || id !== selectedId) return;
      saveDetail = null;
      saveError = errorText(error);
    } finally {
      if (request === saveRequest) saveLoading = false;
    }
  }

  // Reload when the instance changes, when saves are added/removed, or after
  // a play session ends (which refreshes the dashboard instance summary).
  $effect(() => {
    const key = `${selectedId}:${selectedInstance?.saveCount ?? 0}:${selectedInstance?.lastPlayedAt ?? 0}`;
    if (key === lastSaveKey) return;
    lastSaveKey = key;
    untrack(() => {
      void loadSaveDetail(selectedId, true);
    });
  });

  // Keep the one-line plugin strip faded at the right edge only when the
  // chips actually overflow, and close the "all plugins" dialog if a refresh
  // makes the missing list disappear.
  $effect(() => {
    if (!missingPreview.length) {
      missingListClipped = false;
      if (missingOpen) missingOpen = false;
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

  function handleLaunch() {
    if (!selectedInstance) return;
    if (selectedGame) onStop(selectedInstance.id);
    else onLaunch(selectedInstance.id);
  }

  function openSelected() {
    if (selectedInstance) onOpenInstance(selectedInstance.id);
  }
</script>

<div class="page home-page">
  <div class="page-head">
    <div>
      <div class="eyebrow">HOME</div>
      <h1 class="page-title">{t("主页")}</h1>
      <p class="page-subtitle">
        {t("选择一个实例开始游戏，右侧显示它最新存档的角色与进度。")}
      </p>
    </div>
  </div>

  {#if base && !base.valid}
    <div class="notice-strip danger">
      <Icon name="alert" size={17} />
      <span>{base.errors.join(t("；")) || t("游戏本体不可用，请重新选择。")}</span>
    </div>
  {:else if warningText}
    <div class="notice-strip">
      <Icon name="info" size={17} />
      <span>{warningText}</span>
    </div>
  {/if}

  <section class={`home-dash ${accentClass(selectedInstance?.accent ?? "")}`}>
    <aside class="play-panel">
      <div class="play-rune" aria-hidden="true"><RuneArt size={190} /></div>
      <div class="play-identity">
        <div class="eyebrow play-eyebrow">{t("当前角色")}</div>
        <div class="play-name" title={characterName}>{characterName}</div>
        <div class="play-sub">
          {#if selectedInstance && selectedGame}
            <span class="running-dot"></span>{t("运行中")} · {formatDurationShort(selectedGame.elapsedMs)}
          {:else}
            {characterLine}
          {/if}
        </div>
      </div>

      {#if selectedInstance}
        <div class="play-form">
          <label class="play-label" for="home-instance-select">{t("选择实例")}</label>
          <Select
            id="home-instance-select"
            class="play-select"
            options={instanceOptions}
            value={selectedId}
            onValueChange={selectInstance}
            ariaLabel={t("选择实例")}
          />
          <button
            class={`btn play-launch${selectedGame ? " stop" : " btn-primary"}`}
            onclick={handleLaunch}
            disabled={launchDisabled}
          >
            {#if selectedGame && launchStopping}
              <span class="spinner" style="width: 15px; height: 15px;"></span>
              {t("停止中")}
            {:else if launchBusy}
              <span class="spinner" style="width: 15px; height: 15px;"></span>
              {t("启动中")}
            {:else if selectedGame}
              <Icon name="stop" size={15} />
              {t("停止游戏")} · {formatDurationShort(selectedGame.elapsedMs)}
            {:else}
              <Icon name="play" size={15} />
              {t("开始游戏")}
            {/if}
          </button>
          <button class="play-link" onclick={openSelected}>
            <Icon name="arrowRight" size={14} />
            {t("进入实例")}
          </button>
        </div>
      {/if}
    </aside>

    <section class="save-panel" aria-live="polite">
      <div class="save-panel-head">
        <div>
          <div class="eyebrow">LATEST SAVE</div>
          <h2 class="save-panel-title">{t("最新存档")}</h2>
        </div>
        {#if saveDetail}
          <div class="save-panel-tools">
            <span class="save-panel-time" title={formatDateTime(saveTime)}>
              <Icon name="clock" size={13} />{formatDateTime(saveTime)}
            </span>
            <button
              class="btn-icon"
              onclick={() => void loadSaveDetail(selectedId, false)}
              title={t("刷新")}
              aria-label={t("刷新")}
              disabled={saveLoading}
            >
              <span class={`save-refresh${saveLoading ? " spinning" : ""}`}>
                <Icon name="refresh" size={14} />
              </span>
            </button>
          </div>
        {/if}
      </div>

      {#if !selectedInstance}
        <div class="save-empty">
          <div class="save-empty-icon"><Icon name="spark" size={26} /></div>
          <strong>{t("还没有实例")}</strong>
          <p>{t("创建一个实例，开始你的天际旅程。")}</p>
        </div>
      {:else if saveLoading && !saveDetail}
        <div class="save-empty">
          <span class="spinner" style="width: 22px; height: 22px;"></span>
          <p>{t("正在读取最新存档…")}</p>
        </div>
      {:else if saveError}
        <div class="save-empty">
          <div class="save-empty-icon danger"><Icon name="alert" size={24} /></div>
          <strong>{t("无法读取最新存档")}</strong>
          <p>{saveError}</p>
          <button class="btn" onclick={() => void loadSaveDetail(selectedId, false)}>
            <Icon name="refresh" size={14} />{t("重试")}
          </button>
        </div>
      {:else if saveDetail}
        <div class="save-hero">
          <div class="save-shot">
            {#if saveDetail.cover}
              <img src={saveDetail.cover} alt={t("存档截图")} />
            {:else}
              <Icon name="save" size={36} />
            {/if}
            <span class="save-shot-time">{relativeTime(saveTime)}</span>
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
                  onclick={() => (missingOpen = true)}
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
              <div class="save-plugin-note ok">
                <span class="save-note-icon"><Icon name="check" size={14} /></span>
                <span>{t("与当前实例启用列表一致")}</span>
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

        <div class="save-file" title={saveDetail.fileName}>
          <span>{t("文件名")}</span>
          <code>{saveDetail.fileName}</code>
        </div>
      {:else}
        <div class="save-empty">
          <div class="save-empty-icon"><Icon name="save" size={26} /></div>
          <strong>{t("这个实例还没有存档")}</strong>
          <p>{t("进入游戏保存一次后，这里会显示最新存档的角色与进度。")}</p>
          <button class="btn" onclick={openSelected}>
            <Icon name="arrowRight" size={14} />{t("进入实例")}
          </button>
        </div>
      {/if}
    </section>
  </section>
</div>

<Modal
  open={missingOpen}
  title={t("未启用的插件")}
  subtitle={t("有 {0} 个插件在当前实例中未启用", [missingPlugins.length])}
  width="560px"
  onClose={() => (missingOpen = false)}
>
  <div class="missing-modal-list">
    {#each missingPlugins as name, index (name)}
      <div class="missing-modal-item">
        <span class="missing-modal-index">{index + 1}</span>
        <code title={name}>{name}</code>
      </div>
    {/each}
  </div>
  {#snippet footer()}
    <button class="btn btn-primary" type="button" onclick={() => (missingOpen = false)}>
      {t("关闭")}
    </button>
  {/snippet}
</Modal>

<style>
  .running-dot {
    display: inline-block;
    width: 6px;
    height: 6px;
    margin-right: 4px;
    border-radius: 50%;
    background: #4cc38a;
    box-shadow: 0 0 8px rgba(76, 195, 138, 0.8);
    vertical-align: 1px;
    animation: running-pulse 1.6s ease-in-out infinite;
  }

  @keyframes running-pulse {
    0%,
    100% {
      opacity: 0.55;
    }
    50% {
      opacity: 1;
    }
  }
</style>
