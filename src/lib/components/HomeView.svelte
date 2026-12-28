<script lang="ts">
  import type { BaseInfo, Dashboard, RunningGame } from "../types";
  import { formatDurationShort, relativeTime } from "../format";
  import { t } from "../i18n.svelte";
  import BrandMark from "./BrandMark.svelte";
  import Icon from "./Icon.svelte";
  import RuneArt from "./RuneArt.svelte";
  import BaseScanButton from "./BaseScanButton.svelte";

  type Props = {
    dashboard: Dashboard;
    busyId: string | null;
    stoppingId: string | null;
    running: RunningGame[];
    onOpenInstance: (id: string) => void;
    onCreate: () => void;
    onLaunch: (id: string) => void;
    onStop: (id: string) => void;
    onPickBase: () => void;
    onOpenBase: () => void;
    onOpenData: () => void;
    onBaseRegistered: (info: BaseInfo) => void;
  };
  let {
    dashboard,
    busyId,
    stoppingId,
    running,
    onOpenInstance,
    onCreate,
    onLaunch,
    onStop,
    onPickBase,
    onOpenBase,
    onOpenData,
    onBaseRegistered
  }: Props = $props();

  const base = $derived(dashboard.base);
  const accentClass = (accent: string) => `accent-${accent || "frost"}`;
  const warningText = $derived(base && base.warnings.length ? base.warnings.join("  ·  ") : "");
  const runningById = $derived(
    new Map<string, RunningGame>(running.map((game) => [game.instanceId, game]))
  );
  const rows = $derived(
    dashboard.instances.map((instance, index) => ({
      instance,
      index,
      game: runningById.get(instance.id)
    }))
  );
</script>

{#if !base}
  <section class="welcome">
    <div class="welcome-mark">
      <BrandMark size={98} />
    </div>
    <div class="eyebrow welcome-eyebrow">{t("花际启动器", "Hua Skyrim Launcher")}</div>
    <h1>
      {t("把每一段天际，", "Keep every Skyrim journey")}<br />
      {t("留在自己的世界。", "in a world of its own.")}
    </h1>
    <p>
      {t(
        "选择一份已经准备好的《上古卷轴5：天际特别版》本体，启动器会以它为共同底座，为你生成互不打扰的实例。每个实例都有独立的 mod、存档、INI 与根目录层。",
        "Choose a ready-to-use Skyrim Special Edition game base. The launcher uses it as a shared foundation and creates isolated instances for you. Each instance has its own mods, saves, INI files and root-layer files."
      )}
    </p>
    <div class="welcome-actions">
      <BaseScanButton onregistered={onBaseRegistered} />
      <button class="btn btn-lg" onclick={onPickBase}>
        <Icon name="folder" size={17} />
        {t("手动选择目录", "Choose folder manually")}
      </button>
      <button class="btn btn-lg" onclick={onOpenData}>
        <Icon name="database" size={17} />
        {t("打开数据目录", "Open data directory")}
      </button>
    </div>
    <p class="welcome-note">
      {t(
        "启动器不提供游戏下载。建议选择干净的 Skyrim Special Edition 本体，并提前安装对应版本的 SKSE。",
        "The launcher does not provide game downloads. Use a clean Skyrim Special Edition game base and install the matching SKSE version beforehand."
      )}
    </p>
  </section>
{:else}
  <div class="page">
    <div class="page-head">
      <div>
        <div class="eyebrow">YOUR WORLDS</div>
        <h1 class="page-title">{t("我的实例", "My Instances")}</h1>
        <p class="page-subtitle">
          {t(
            "每个实例都是一段独立的天际旅程，共享同一份游戏本体。",
            "Every instance is a separate Skyrim journey that shares the same game base."
          )}
        </p>
      </div>
      <button class="btn btn-primary btn-lg" onclick={onCreate} disabled={!base.valid}>
        <Icon name="plus" size={17} />
        {t("新建实例", "New Instance")}
      </button>
    </div>

    <div class="base-banner">
      <div class="base-orb">
        <Icon name={base.valid ? "shield" : "alert"} size={20} />
      </div>
      <div class="base-copy">
        <strong>
          Skyrim Special Edition
          <span class={`status-dot ${base.valid ? "ok" : "bad"}`}></span>
        </strong>
        <div class="base-path">{base.path}</div>
      </div>
      <div class="base-tags">
        {#if base.gameVersion}<span class="tag">{base.gameVersion}</span>{/if}
        <span class={`tag ${base.sksePresent ? "success" : "danger"}`}>
          {base.sksePresent ? "SKSE ✓" : t("缺少 SKSE", "SKSE missing")}
        </span>
        <span class="tag">{t(`${base.pluginCount} 个本体插件`, `${base.pluginCount} base plugins`)}</span>
        <button class="btn btn-sm" onclick={onOpenBase}>
          <Icon name="folder" size={14} />
          {t("打开", "Open")}
        </button>
        <button class="btn btn-sm" onclick={onPickBase}>{t("更换", "Change")}</button>
      </div>
    </div>

    {#if !base.valid}
      <div class="notice-strip danger">
        <Icon name="alert" size={17} />
        <span>{base.errors.join(t("；", "; ")) || t("游戏本体不可用，请重新选择。", "The game base is unavailable. Please choose it again.")}</span>
      </div>
    {:else if warningText}
      <div class="notice-strip">
        <Icon name="info" size={17} />
        <span>{warningText}</span>
      </div>
    {/if}

    <div class="instance-grid">
      {#each rows as { instance, index, game } (instance.id)}
        <article
          class={`instance-card ${accentClass(instance.accent)}`}
          style={`--i: ${index};`}
          onclick={() => onOpenInstance(instance.id)}
        >
          <div class="card-art"><RuneArt size={156} /></div>
          <div class="card-top">
            <div class="card-kicker"><span class="dot"></span> INSTANCE</div>
          </div>
          <h2 class="card-name">{instance.name}</h2>
          <div class="card-meta">
            <span class={`tag${instance.steamSaves ? " gold" : ""}`}>
              {instance.steamSaves ? t("Steam 存档", "Steam saves") : t("新存档", "New saves")}
            </span>
            <span class="tag">{instance.modCount} Mod</span>
            <span class="tag">{t(`${instance.saveCount} 存档`, `${instance.saveCount} saves`)}</span>
            {#if instance.missingMasterCount > 0}
              <span class="tag danger">
                {t(`缺前置 ${instance.missingMasterCount}`, `Missing masters ${instance.missingMasterCount}`)}
              </span>
            {/if}
          </div>
          <div class="card-bottom">
            <span class="card-last">
              {#if game}
                <span class="running-dot"></span>{t("运行中", "Running")} · {formatDurationShort(game.elapsedMs)}
              {:else}
                {relativeTime(instance.lastPlayedAt)}
              {/if}
            </span>
            <button
              class={`card-play${game ? " stop" : ""}`}
              onclick={(event) => {
                event.stopPropagation();
                if (game) onStop(instance.id);
                else onLaunch(instance.id);
              }}
              disabled={game
                ? stoppingId === instance.id
                : busyId === instance.id || !base.valid}
            >
              {#if game && stoppingId === instance.id}
                <span class="spinner" style="width: 14px; height: 14px;"></span>
                {t("停止中", "Stopping")}
              {:else if game}
                <Icon name="stop" size={13} />
                {t("停止", "Stop")}
              {:else if busyId === instance.id}
                <span class="spinner" style="width: 14px; height: 14px;"></span>
                {t("启动中", "Starting")}
              {:else}
                <Icon name="play" size={13} />
                {t("启动", "Launch")}
              {/if}
            </button>
          </div>
        </article>
      {/each}
      <button class="create-card" onclick={onCreate} disabled={!base.valid}>
        <span class="create-plus"><Icon name="plus" size={19} /></span>
        <span>{t("创建新的实例", "Create a new instance")}</span>
      </button>
    </div>
  </div>
{/if}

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
