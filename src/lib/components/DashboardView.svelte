<script lang="ts">
  import { untrack } from "svelte";
  import type { Dashboard, RunningGame, SaveDetail } from "../types";
  import { api, errorText } from "../api";
  import { formatDateTime, formatDurationShort } from "../format";
  import { t } from "../i18n.svelte";
  import { raceLabel } from "../saveDisplay";
  import Icon from "./Icon.svelte";
  import RuneArt from "./RuneArt.svelte";
  import Select from "./Select.svelte";
  import SaveSnapshot from "./SaveSnapshot.svelte";

  type Props = {
    dashboard: Dashboard;
    busyId: string | null;
    stoppingId: string | null;
    running: RunningGame[];
    onOpenInstance: (id: string) => void;
    onOpenSaveDetail: (instanceId: string, fileName: string) => void;
    onLaunch: (id: string) => void;
    onStop: (id: string) => void;
  };
  let {
    dashboard,
    busyId,
    stoppingId,
    running,
    onOpenInstance,
    onOpenSaveDetail,
    onLaunch,
    onStop
  }: Props = $props();

  const SELECTED_INSTANCE_KEY = "hsl.home.selectedInstance";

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

  const selectedInstance = $derived(
    dashboard.instances.find((item) => item.id === selectedId) ?? null
  );
  const selectedGame = $derived(runningById.get(selectedId) ?? null);
  const instanceOptions = $derived(
    dashboard.instances.map((item) => ({ value: item.id, label: item.name }))
  );
  const saveTime = $derived(saveDetail ? (saveDetail.writtenAt ?? saveDetail.modifiedAt) : 0);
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

  function handleLaunch() {
    if (!selectedInstance) return;
    if (selectedGame) onStop(selectedInstance.id);
    else onLaunch(selectedInstance.id);
  }

  function openSelected() {
    if (selectedInstance) onOpenInstance(selectedInstance.id);
  }

  function openCurrentSaveDetail() {
    if (selectedId && saveDetail) onOpenSaveDetail(selectedId, saveDetail.fileName);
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
          <div class="save-panel-tools-col">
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
            <button
              class="btn btn-sm save-detail-button"
              type="button"
              onclick={openCurrentSaveDetail}
            >
              <Icon name="eye" size={14} />
              {t("查看详情")}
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
        <SaveSnapshot {saveDetail} />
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
