<script lang="ts">
  import { fade, fly } from "svelte/transition";
  import type { InstanceDetail, InstanceSummary } from "../types";
  import { api, errorText } from "../api";
  import { relativeTime } from "../format";
  import { toast } from "../toast.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";
  import RuneArt from "./RuneArt.svelte";
  import OverviewTab from "./OverviewTab.svelte";
  import ModsTab from "./ModsTab.svelte";
  import SavesTab from "./SavesTab.svelte";
  import InstanceSettingsTab from "./InstanceSettingsTab.svelte";

  type Tab = "overview" | "mods" | "saves" | "settings";
  type Props = {
    detail: InstanceDetail;
    instances: InstanceSummary[];
    onBack: () => void;
    onUpdate: (detail: InstanceDetail) => void;
    onDeleted: () => void;
  };
  let { detail, instances, onBack, onUpdate, onDeleted }: Props = $props();

  const tabs: { id: Tab; label: string }[] = [
    { id: "overview", label: "概览" },
    { id: "mods", label: "Mod" },
    { id: "saves", label: "存档" },
    { id: "settings", label: "设置" }
  ];
  let activeTab = $state<Tab>("overview");
  let launching = $state(false);
  let showLog = $state(false);
  let logText = $state("");
  let logLoading = $state(false);
  let logTitle = $state("最近启动日志");

  const tabIndex = $derived(tabs.findIndex((tab) => tab.id === activeTab));
  const accentClass = $derived(`accent-${detail.summary.accent || "frost"}`);

  async function launch() {
    launching = true;
    try {
      const result = await api.launchInstance(detail.summary.id);
      toast.success(`已通过 SKSE 启动游戏。日志：${result.logPath.split(/[\\/]/).pop()}`);
      try {
        const fresh = await api.getInstance(detail.summary.id);
        onUpdate(fresh);
      } catch {
        // The game launched; a failed refresh only affects the last-played label.
      }
    } catch (error) {
      toast.error(errorText(error), "启动失败");
    } finally {
      launching = false;
    }
  }

  async function backup() {
    try {
      const updated = await api.backupSaves(detail.summary.id);
      onUpdate(updated);
      toast.success("存档备份完成");
    } catch (error) {
      toast.error(errorText(error), "备份失败");
    }
  }

  async function openInstanceFolder() {
    try {
      await api.openInstanceFolder(detail.summary.id);
    } catch (error) {
      toast.error(errorText(error));
    }
  }

  async function openLog() {
    showLog = true;
    logLoading = true;
    logText = "";
    try {
      const text = await api.readLatestLog(detail.summary.id);
      logText = text?.trim() || "暂无启动日志。第一次启动游戏后会生成。";
    } catch (error) {
      logText = `无法读取日志：${errorText(error)}`;
    } finally {
      logLoading = false;
    }
  }
</script>

<div class={`instance-page ${accentClass}`}>
  <div class="instance-head">
    <div class="instance-head-left">
      <div class="back-row">
        <button class="back-button" onclick={onBack}>
          <Icon name="back" size={15} />
          返回实例
        </button>
      </div>
      <div class="instance-title-row">
        <div class="instance-emblem"><RuneArt size={44} /></div>
        <div class="instance-title">
          <h1>{detail.summary.name}</h1>
          <p>
            {detail.summary.modCount} 个 Mod · {detail.summary.saveCount} 个存档 · {detail.summary.steamSaves ? "Steam 存档" : "新存档"} · 上次游玩 {relativeTime(detail.summary.lastPlayedAt)}
          </p>
        </div>
      </div>
    </div>
    <div class="instance-head-actions">
      <button class="btn" onclick={openInstanceFolder} title="打开实例目录">
        <Icon name="folder" size={16} />
        目录
      </button>
      <button class="play-main" onclick={launch} disabled={launching}>
        {#if launching}
          <span class="spinner" style="width: 15px; height: 15px;"></span>
          正在启动
        {:else}
          <Icon name="play" size={16} />
          启动游戏
        {/if}
      </button>
    </div>
  </div>

  <div class="tabs" style={`--tab: ${tabIndex};`}>
    <span class="tab-indicator"></span>
    {#each tabs as tab}
      <button
        class="tab-button"
        class:active={activeTab === tab.id}
        onclick={() => (activeTab = tab.id)}
      >
        {tab.label}
      </button>
    {/each}
  </div>

  {#key activeTab}
    <div class="tab-panel" in:fly={{ y: 8, duration: 220 }} out:fade={{ duration: 100 }}>
      {#if activeTab === "overview"}
        <OverviewTab
          {detail}
          onOpenTab={(tab) => (activeTab = tab)}
          onOpenLog={openLog}
          onBackup={backup}
          onOpenFolder={openInstanceFolder}
        />
      {:else if activeTab === "mods"}
        <ModsTab {detail} {onUpdate} />
      {:else if activeTab === "saves"}
        <SavesTab {detail} {instances} {onUpdate} />
      {:else}
        <InstanceSettingsTab {detail} {onUpdate} onDeleted={onDeleted} onOpenLog={openLog} />
      {/if}
    </div>
  {/key}
</div>

<Modal
  open={showLog}
  title={logTitle}
  subtitle={detail.latestLog?.fileName ?? "尚无日志文件"}
  width="760px"
  onClose={() => (showLog = false)}
>
  {#if logLoading}
    <div style="display:flex;align-items:center;gap:10px;color:var(--muted);padding:24px 0;">
      <span class="spinner" style="width:16px;height:16px;"></span>
      正在读取日志…
    </div>
  {:else}
    <pre class="log-view">{logText}</pre>
  {/if}
  <div class="form-actions" style="margin-top:16px;">
    <button class="btn" onclick={() => (showLog = false)}>关闭</button>
  </div>
</Modal>
