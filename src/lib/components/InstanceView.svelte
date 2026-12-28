<script lang="ts">
  import type { InstanceDetail, InstanceSummary, PreflightReport } from "../types";
  import { api, errorText } from "../api";
  import { formatDuration, formatDurationShort, relativeTime } from "../format";
  import { t } from "../i18n.svelte";
  import { gameFor, refreshRuntime } from "../runtime.svelte";
  import { toast } from "../toast.svelte";
  import { errorDialog } from "../errorDialog.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";
  import RuneArt from "./RuneArt.svelte";
  import OverviewTab from "./OverviewTab.svelte";
  import ModsTab from "./ModsTab.svelte";
  import SavesTab from "./SavesTab.svelte";
  import InstanceSettingsTab from "./InstanceSettingsTab.svelte";
  import PreflightModal from "./PreflightModal.svelte";
  import ErrorCenterModal from "./ErrorCenterModal.svelte";

  type Tab = "overview" | "mods" | "saves" | "settings";
  type Props = {
    detail: InstanceDetail;
    instances: InstanceSummary[];
    onBack: () => void;
    onUpdate: (detail: InstanceDetail) => void;
    onDeleted: () => void;
  };
  let { detail, instances, onBack, onUpdate, onDeleted }: Props = $props();

  const tabs = $derived<{ id: Tab; label: string }[]>([
    { id: "overview", label: t("概览", "Overview") },
    { id: "mods", label: "Mod" },
    { id: "saves", label: t("存档", "Saves") },
    { id: "settings", label: t("设置", "Settings") }
  ]);
  let activeTab = $state<Tab>("overview");
  let launching = $state(false);
  let stopping = $state(false);
  let repairing = $state(false);
  let diagnosticsBusy = $state(false);
  let diagnosticsPath = $state("");
  let showLog = $state(false);
  let logText = $state("");
  let logLoading = $state(false);
  let preflight = $state<PreflightReport | null>(null);
  let preflightLoading = $state(true);
  let preflightReport = $state<PreflightReport | null>(null);
  let showErrorCenter = $state(false);
  let preflightToken = 0;
  let lastPreflightId = "";

  const tabIndex = $derived(tabs.findIndex((tab) => tab.id === activeTab));
  const accentClass = $derived(`accent-${detail.summary.accent || "frost"}`);
  const runningGame = $derived(gameFor(detail.summary.id));

  async function loadPreflight() {
    const id = detail.summary.id;
    const token = ++preflightToken;
    preflightLoading = true;
    try {
      const report = await api.preflightInstance(id);
      if (token === preflightToken) preflight = report;
    } catch {
      if (token === preflightToken) preflight = null;
    } finally {
      if (token === preflightToken) preflightLoading = false;
    }
  }

  $effect(() => {
    const id = detail.summary.id;
    if (id === lastPreflightId) return;
    lastPreflightId = id;
    preflight = null;
    void loadPreflight();
  });

  async function launch() {
    if (launching) return;
    launching = true;
    let report: PreflightReport | null = null;
    try {
      report = await api.preflightInstance(detail.summary.id);
    } catch (error) {
      toast.error(errorText(error), t("兼容性预检失败", "Compatibility check failed"));
    } finally {
      launching = false;
    }
    if (report && report.errorCount + report.warningCount > 0) {
      preflightReport = report;
      return;
    }
    await doLaunch();
  }

  async function doLaunch() {
    if (launching) return;
    launching = true;
    try {
      const result = await api.launchInstance(detail.summary.id);
      const logName = result.logPath.split(/[\\/]/).pop();
      toast.success(
        t(`已通过 SKSE 启动游戏。日志：${logName}`, `Game launched through SKSE. Log: ${logName}`)
      );
      await refreshRuntime();
      try {
        const fresh = await api.getInstance(detail.summary.id);
        onUpdate(fresh);
      } catch {
        // The game launched; a failed refresh only affects the last-played label.
      }
    } catch (error) {
      errorDialog.show({
        title: t("启动失败", "Launch failed"),
        message: errorText(error),
        instanceId: detail.summary.id
      });
    } finally {
      launching = false;
    }
  }

  async function confirmPreflight() {
    await doLaunch();
    preflightReport = null;
    void loadPreflight();
  }

  function cancelPreflight() {
    if (launching) return;
    preflightReport = null;
  }

  async function stop() {
    if (stopping || !runningGame) return;
    stopping = true;
    try {
      await api.stopGame(detail.summary.id);
      toast.success(t("已停止游戏", "Game stopped"));
      await refreshRuntime();
      try {
        const fresh = await api.getInstance(detail.summary.id);
        onUpdate(fresh);
      } catch {
        // 停止成功后的刷新失败只影响“上次游玩/游玩时长”的即时显示。
      }
    } catch (error) {
      errorDialog.show({
        title: t("停止游戏失败", "Failed to stop the game"),
        message: errorText(error),
        instanceId: detail.summary.id
      });
    } finally {
      stopping = false;
    }
  }

  async function repairMissingMasters() {
    if (repairing) return;
    repairing = true;
    try {
      const result = await api.repairMissingMasters(detail.summary.id);
      onUpdate(result.detail);
      const enabled = result.enabledMods.length;
      const moved = result.movedMods.length;
      if (enabled === 0 && moved === 0) {
        toast.info(
          result.remainingCount > 0
            ? t(
                `没有可自动修复的缺失前置（仍有 ${result.remainingCount} 个缺失前置）`,
                `No missing masters can be fixed automatically (${result.remainingCount} still missing)`
              )
            : t("没有可自动修复的缺失前置", "No missing masters can be fixed automatically"),
          t("自动修复前置", "Auto-fix masters")
        );
        return;
      }
      if (result.remainingCount > 0) {
        toast.info(
          t(
            `${enabled > 0 ? `已启用 ${enabled} 个前置 Mod` : ""}${enabled > 0 && moved > 0 ? "、" : ""}${moved > 0 ? `调整 ${moved} 个 Mod 顺序` : ""}，仍有 ${result.remainingCount} 个缺失前置`,
            `${enabled > 0 ? `Enabled ${enabled} master mod(s)` : ""}${enabled > 0 && moved > 0 ? ", " : ""}${moved > 0 ? `reordered ${moved} mod(s)` : ""}; ${result.remainingCount} master(s) are still missing`
          ),
          t("自动修复完成", "Auto-fix finished")
        );
      } else {
        toast.success(
          t(
            `${enabled > 0 ? `已启用 ${enabled} 个前置 Mod` : ""}${enabled > 0 && moved > 0 ? "、" : ""}${moved > 0 ? `调整 ${moved} 个 Mod 顺序` : ""}，缺失前置已全部解决`,
            `${enabled > 0 ? `Enabled ${enabled} master mod(s)` : ""}${enabled > 0 && moved > 0 ? ", " : ""}${moved > 0 ? `reordered ${moved} mod(s)` : ""}; all missing masters are resolved`
          ),
          t("自动修复完成", "Auto-fix finished")
        );
      }
    } catch (error) {
      toast.error(errorText(error), t("自动修复失败", "Auto-fix failed"));
    } finally {
      repairing = false;
    }
  }

  async function exportDiagnostics() {
    if (diagnosticsBusy) return;
    diagnosticsBusy = true;
    try {
      const path = await api.exportErrorReport(
        detail.summary.id,
        t("诊断信息", "Diagnostics"),
        t("用户主动导出的诊断信息", "Diagnostics exported by the user")
      );
      if (path) {
        diagnosticsPath = path;
        toast.success(
          t(`诊断信息已导出：${path}`, `Diagnostics exported: ${path}`),
          t("导出成功", "Export complete")
        );
      }
    } catch (error) {
      toast.error(errorText(error), t("导出诊断信息失败", "Failed to export diagnostics"));
    } finally {
      diagnosticsBusy = false;
    }
  }

  async function openReportFolder() {
    if (!diagnosticsPath) return;
    try {
      await api.openReportFolder(diagnosticsPath);
    } catch (error) {
      toast.error(errorText(error), t("无法打开文件夹", "Cannot open folder"));
    }
  }

  async function backup() {
    try {
      const updated = await api.backupSaves(detail.summary.id);
      onUpdate(updated);
      toast.success(t("存档备份完成", "Save backup complete"));
    } catch (error) {
      toast.error(errorText(error), t("备份失败", "Backup failed"));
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
      logText =
        text?.trim() ||
        t(
          "暂无启动日志。第一次启动游戏后会生成。",
          "No launch log yet. One will be created after the first launch."
        );
    } catch (error) {
      logText = t(`无法读取日志：${errorText(error)}`, `Cannot read log: ${errorText(error)}`);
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
          {t("返回实例", "Back to instances")}
        </button>
      </div>
      <div class="instance-title-row">
        <div class="instance-emblem"><RuneArt size={44} /></div>
        <div class="instance-title">
          <h1>{detail.summary.name}</h1>
          <p>
            {t(
              `${detail.summary.modCount} 个 Mod · ${detail.summary.saveCount} 个存档 · ${detail.summary.steamSaves ? "Steam 存档" : "新存档"} · 已游玩 ${formatDuration(detail.summary.playTimeMs)} · 上次游玩 ${relativeTime(detail.summary.lastPlayedAt)}`,
              `${detail.summary.modCount} mods · ${detail.summary.saveCount} saves · ${detail.summary.steamSaves ? "Steam saves" : "New saves"} · Playtime ${formatDuration(detail.summary.playTimeMs)} · Last played ${relativeTime(detail.summary.lastPlayedAt)}`
            )}
          </p>
        </div>
      </div>
    </div>
    <div class="instance-head-actions">
      {#if runningGame}
        <span class="running-pill">
          <span class="running-pill-dot"></span>
          {t("运行中", "Running")} · {formatDurationShort(runningGame.elapsedMs)}
        </span>
      {/if}
      <button class="btn" onclick={openInstanceFolder} title={t("打开实例目录", "Open instance folder")}>
        <Icon name="folder" size={16} />
        {t("目录", "Folder")}
      </button>
      {#if runningGame}
        <button class="play-main stop" onclick={stop} disabled={stopping}>
          {#if stopping}
            <span class="spinner" style="width: 15px; height: 15px;"></span>
            {t("正在停止", "Stopping")}
          {:else}
            <Icon name="stop" size={16} />
            {t("停止游戏", "Stop Game")}
          {/if}
        </button>
      {:else}
        <button class="play-main" onclick={launch} disabled={launching}>
          {#if launching}
            <span class="spinner" style="width: 15px; height: 15px;"></span>
            {t("正在启动", "Launching")}
          {:else}
            <Icon name="play" size={16} />
            {t("启动游戏", "Launch Game")}
          {/if}
        </button>
      {/if}
    </div>
  </div>

  <div class="tabs" style={`--tab: ${tabIndex};`}>
    <span class="tab-indicator"></span>
    {#each tabs as tab (tab.id)}
      <button
        class={`tab-button${activeTab === tab.id ? " active" : ""}`}
        onclick={() => (activeTab = tab.id)}
      >
        {tab.label}
      </button>
    {/each}
  </div>

  {#key activeTab}
    <div class="tab-panel">
      {#if activeTab === "overview"}
        <OverviewTab
          {detail}
          onOpenTab={(tab) => (activeTab = tab)}
          onOpenLog={openLog}
          onBackup={backup}
          onOpenFolder={openInstanceFolder}
          onRepair={repairMissingMasters}
          {repairing}
          onExportDiagnostics={exportDiagnostics}
          {diagnosticsBusy}
          {diagnosticsPath}
          onOpenReportFolder={openReportFolder}
          {preflight}
          {preflightLoading}
          onRecheckPreflight={() => void loadPreflight()}
          onOpenErrorCenter={() => (showErrorCenter = true)}
        />
      {:else if activeTab === "mods"}
        <ModsTab {detail} {onUpdate} />
      {:else if activeTab === "saves"}
        <SavesTab {detail} {instances} {onUpdate} running={runningGame !== null} />
      {:else}
        <InstanceSettingsTab {detail} {onUpdate} onDeleted={onDeleted} onOpenLog={openLog} />
      {/if}
    </div>
  {/key}
</div>

<Modal
  open={showLog}
  title={t("最近启动日志", "Latest launch log")}
  subtitle={detail.latestLog?.fileName ?? t("尚无日志文件", "No log file yet")}
  width="760px"
  onClose={() => (showLog = false)}
>
  {#if logLoading}
    <div style="display:flex;align-items:center;gap:10px;color:var(--muted);padding:24px 0;">
      <span class="spinner" style="width:16px;height:16px;"></span>
      {t("正在读取日志…", "Reading log…")}
    </div>
  {:else}
    <pre class="log-view">{logText}</pre>
  {/if}
  <div class="form-actions" style="margin-top:16px;">
    <button class="btn" onclick={() => (showLog = false)}>{t("关闭", "Close")}</button>
  </div>
</Modal>

<PreflightModal
  open={preflightReport !== null}
  report={preflightReport}
  busy={launching}
  onCancel={cancelPreflight}
  onConfirm={confirmPreflight}
/>

<ErrorCenterModal
  open={showErrorCenter}
  instanceId={detail.summary.id}
  instanceName={detail.summary.name}
  onClose={() => (showErrorCenter = false)}
/>

<style>
  .running-pill {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    min-height: 30px;
    padding: 0 11px;
    border: 1px solid rgba(76, 195, 138, 0.34);
    border-radius: 99px;
    background: rgba(76, 195, 138, 0.1);
    color: var(--text);
    font-size: 11.5px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .running-pill-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: #4cc38a;
    box-shadow: 0 0 8px rgba(76, 195, 138, 0.8);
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
