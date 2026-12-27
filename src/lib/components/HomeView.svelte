<script lang="ts">
  import type { BaseInfo, Dashboard, InstanceSummary } from "../types";
  import { formatDateTime, relativeTime } from "../format";
  import BrandMark from "./BrandMark.svelte";
  import Icon from "./Icon.svelte";
  import RuneArt from "./RuneArt.svelte";
  import BaseScanButton from "./BaseScanButton.svelte";

  type Props = {
    dashboard: Dashboard;
    busyId: string | null;
    onOpenInstance: (id: string) => void;
    onCreate: () => void;
    onLaunch: (id: string) => void;
    onPickBase: () => void;
    onOpenBase: () => void;
    onOpenData: () => void;
    onBaseRegistered: (info: BaseInfo) => void;
  };
  let {
    dashboard,
    busyId,
    onOpenInstance,
    onCreate,
    onLaunch,
    onPickBase,
    onOpenBase,
    onOpenData,
    onBaseRegistered
  }: Props = $props();

  const base = $derived(dashboard.base);
  const accentClass = (accent: string) => `accent-${accent || "frost"}`;
  const warningText = $derived(base && base.warnings.length ? base.warnings.join("  ·  ") : "");
</script>

{#if !base}
  <section class="welcome">
    <div class="welcome-mark">
      <BrandMark size={98} />
    </div>
    <div class="eyebrow welcome-eyebrow">Hua Skyrim Launcher</div>
    <h1>把每一段天际，<br />留在自己的世界。</h1>
    <p>
      选择一份已经准备好的《上古卷轴5：天际特别版》本体，启动器会以它为共同底座，
      为你生成互不打扰的实例。每个实例都有独立的 mod、存档、INI 与根目录层。
    </p>
    <div class="welcome-actions">
      <BaseScanButton onregistered={onBaseRegistered} />
      <button class="btn btn-lg" onclick={onPickBase}>
        <Icon name="folder" size={17} />
        手动选择目录
      </button>
      <button class="btn btn-lg" onclick={onOpenData}>
        <Icon name="database" size={17} />
        打开数据目录
      </button>
    </div>
    <p class="welcome-note">
      启动器不提供游戏下载。建议选择干净的 Skyrim Special Edition 本体，并提前安装对应版本的 SKSE。
    </p>
  </section>
{:else}
  <div class="page">
    <div class="page-head">
      <div>
        <div class="eyebrow">YOUR WORLDS</div>
        <h1 class="page-title">我的实例</h1>
        <p class="page-subtitle">每个实例都是一段独立的天际旅程，共享同一份游戏本体。</p>
      </div>
      <button class="btn btn-primary btn-lg" onclick={onCreate} disabled={!base.valid}>
        <Icon name="plus" size={17} />
        新建实例
      </button>
    </div>

    <div class="base-banner">
      <div class="base-orb">
        <Icon name={base.valid ? "shield" : "alert"} size={20} />
      </div>
      <div class="base-copy">
        <strong>
          Skyrim Special Edition
          <span class="status-dot" class:ok={base.valid} class:bad={!base.valid}></span>
        </strong>
        <div class="base-path">{base.path}</div>
      </div>
      <div class="base-tags">
        {#if base.gameVersion}<span class="tag">{base.gameVersion}</span>{/if}
        <span class="tag" class:success={base.sksePresent} class:danger={!base.sksePresent}>
          {base.sksePresent ? "SKSE ✓" : "缺少 SKSE"}
        </span>
        <span class="tag">{base.pluginCount} 个本体插件</span>
        <button class="btn btn-sm" onclick={onOpenBase}>
          <Icon name="folder" size={14} />
          打开
        </button>
        <button class="btn btn-sm" onclick={onPickBase}>更换</button>
      </div>
    </div>

    {#if !base.valid}
      <div class="notice-strip danger">
        <Icon name="alert" size={17} />
        <span>{base.errors.join("；") || "游戏本体不可用，请重新选择。"}</span>
      </div>
    {:else if warningText}
      <div class="notice-strip">
        <Icon name="info" size={17} />
        <span>{warningText}</span>
      </div>
    {/if}

    <div class="instance-grid">
      {#each dashboard.instances as instance, index (instance.id)}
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
              {instance.steamSaves ? "Steam 存档" : "新存档"}
            </span>
            <span class="tag">{instance.modCount} Mod</span>
            <span class="tag">{instance.saveCount} 存档</span>
            {#if instance.missingMasterCount > 0}
              <span class="tag danger">缺前置 {instance.missingMasterCount}</span>
            {/if}
          </div>
          <div class="card-bottom">
            <span class="card-last">{relativeTime(instance.lastPlayedAt)}</span>
            <button
              class="card-play"
              onclick={(event) => {
                event.stopPropagation();
                onLaunch(instance.id);
              }}
              disabled={busyId === instance.id || !base.valid}
            >
              {#if busyId === instance.id}
                <span class="spinner" style="width: 14px; height: 14px;"></span>
                启动中
              {:else}
                <Icon name="play" size={13} />
                启动
              {/if}
            </button>
          </div>
        </article>
      {/each}
      <button class="create-card" onclick={onCreate} disabled={!base.valid}>
        <span class="create-plus"><Icon name="plus" size={19} /></span>
        <span>创建新的实例</span>
      </button>
    </div>
  </div>
{/if}
