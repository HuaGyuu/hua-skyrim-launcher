<script lang="ts">
  import type { InstanceDetail } from "../types";
  import { formatDateTime, formatDuration, relativeTime } from "../format";
  import Icon from "./Icon.svelte";

  type Props = {
    detail: InstanceDetail;
    onOpenTab: (tab: "mods" | "saves" | "settings") => void;
    onOpenLog: () => void;
    onBackup: () => void;
    onOpenFolder: () => void;
    onRepair: () => void;
    repairing: boolean;
    onExportDiagnostics: () => void;
    diagnosticsBusy: boolean;
    diagnosticsPath: string;
    onOpenReportFolder: () => void;
  };
  let {
    detail,
    onOpenTab,
    onOpenLog,
    onBackup,
    onOpenFolder,
    onRepair,
    repairing,
    onExportDiagnostics,
    diagnosticsBusy,
    diagnosticsPath,
    onOpenReportFolder
  }: Props = $props();

  const base = $derived(detail.base);
  const latestBackup = $derived(detail.backups[0]);
  const missingPreview = $derived(detail.missingMasters.slice(0, 3));
</script>

{#if !base?.valid}
  <div class="notice-strip danger">
    <Icon name="alert" size={17} />
    <span>{base?.errors.join("；") || "游戏本体不可用，请到设置中重新选择。"}</span>
  </div>
{:else if detail.missingMasters.length > 0}
  <div class="notice-strip danger missing-notice">
    <Icon name="alert" size={17} />
    <span class="notice-text">
      有 {detail.missingMasters.length} 项缺失前置，启动会被阻止：
      {#each missingPreview as item, index}
        {index > 0 ? "；" : ""}{item.plugin} 需要 {item.master}
      {/each}{detail.missingMasters.length > 3 ? "…" : ""}
    </span>
    <button class="btn btn-sm repair-btn" onclick={onRepair} disabled={repairing}>
      {#if repairing}
        <span class="spinner" style="width:13px;height:13px;"></span>
        正在修复…
      {:else}
        <Icon name="spark" size={14} />
        自动修复前置
      {/if}
    </button>
  </div>
{/if}

{#if diagnosticsPath}
  <div class="notice-strip diagnostic-result">
    <Icon name="check" size={16} />
    <span class="notice-text">
      诊断信息已导出：<code title={diagnosticsPath}>{diagnosticsPath}</code>
    </span>
    <button class="btn btn-sm" onclick={onOpenReportFolder}>
      <Icon name="folder" size={14} />
      打开所在文件夹
    </button>
  </div>
{/if}

<div class="stats-grid">
  <div class="stat-card">
    <div class="stat-label">MOD</div>
    <div class="stat-value">{detail.summary.modCount}<small>个</small></div>
  </div>
  <div class="stat-card">
    <div class="stat-label">启用中</div>
    <div class="stat-value">{detail.summary.enabledModCount}<small>个</small></div>
  </div>
  <div class="stat-card">
    <div class="stat-label">激活插件</div>
    <div class="stat-value">{detail.summary.activePluginCount}<small>个</small></div>
  </div>
  <div class="stat-card">
    <div class="stat-label">存档</div>
    <div class="stat-value">{detail.summary.saveCount}<small>个</small></div>
  </div>
  <div class="stat-card">
    <div class="stat-label">游玩时长</div>
    <div class="stat-value time">{formatDuration(detail.summary.playTimeMs)}</div>
  </div>
</div>

<div class="overview-grid">
  <section class="panel panel-pad">
    <div class="section-title">
      <h3>运行环境</h3>
      <span class="tag" class:success={base?.valid} class:danger={base && !base.valid}>
        {base?.valid ? "本体就绪" : "需要处理"}
      </span>
    </div>
    <div class="status-list">
      <div class="status-row">
        <span class="status-dot" class:ok={base?.valid} class:bad={base && !base.valid}></span>
        <div class="status-copy">
          <strong>游戏本体</strong>
          <span>{base?.path ?? "未登记"}</span>
        </div>
        <span class="tag">{base?.gameVersion ?? "未知版本"}</span>
      </div>
      <div class="status-row">
        <span class="status-dot" class:ok={base?.sksePresent} class:warn={base && !base.sksePresent}></span>
        <div class="status-copy">
          <strong>SKSE</strong>
          <span>{base?.sksePresent ? "已找到 skse64_loader.exe" : "缺少 SKSE，无法启动"}</span>
        </div>
        <span class="tag" class:success={base?.sksePresent}>{base?.sksePresent ? "就绪" : "缺失"}</span>
      </div>
      <div class="status-row">
        <span class="status-dot" class:ok={detail.missingMasters.length === 0} class:bad={detail.missingMasters.length > 0}></span>
        <div class="status-copy">
          <strong>插件前置</strong>
          <span>
            {detail.missingMasters.length === 0
              ? "所有激活插件的前置都已满足"
              : `${detail.missingMasters.length} 项前置缺失，启动前需要修复`}
          </span>
        </div>
        <span class="tag" class:danger={detail.missingMasters.length > 0}>
          {detail.missingMasters.length === 0 ? "正常" : "缺失"}
        </span>
      </div>
      <div class="status-row">
        <span class="status-dot ok"></span>
        <div class="status-copy">
          <strong>实例隔离</strong>
          <span>存档、INI、plugins.txt 与根目录层均只属于本实例</span>
        </div>
        <span class="tag success">独立</span>
      </div>
    </div>
  </section>

  <section class="panel panel-pad">
    <div class="section-title"><h3>快速操作</h3></div>
    <div class="quick-actions">
      <button class="quick-action" onclick={() => onOpenTab("mods")}>
        <Icon name="package" size={17} />管理 Mod
      </button>
      <button class="quick-action" onclick={() => onOpenTab("saves")}>
        <Icon name="save" size={17} />查看存档
      </button>
      <button class="quick-action" onclick={onBackup}>
        <Icon name="upload" size={17} />立即备份
      </button>
      <button class="quick-action" onclick={onOpenFolder}>
        <Icon name="folder" size={17} />打开实例目录
      </button>
      <button class="quick-action" onclick={onExportDiagnostics} disabled={diagnosticsBusy}>
        {#if diagnosticsBusy}
          <span class="spinner" style="width:14px;height:14px;"></span>
        {:else}
          <Icon name="file" size={17} />
        {/if}
        导出诊断信息
      </button>
    </div>
    <div class="section-title" style="margin-top:18px;"><h3>最近记录</h3></div>
    <div class="recent-list">
      <div class="recent-row">
        <span class="recent-icon"><Icon name="upload" size={15} /></span>
        <div class="recent-copy">
          <strong>{latestBackup ? `${latestBackup.kind === "auto" ? "自动" : "手动"}备份` : "尚未备份"}</strong>
          <span>{latestBackup ? formatDateTime(latestBackup.createdAt) : "启动前会自动备份已有存档"}</span>
        </div>
        {#if latestBackup}<span class="tag">{latestBackup.fileCount} 文件</span>{/if}
      </div>
      <div class="recent-row">
        <span class="recent-icon"><Icon name="file" size={15} /></span>
        <div class="recent-copy">
          <strong>{detail.latestLog?.fileName ?? "暂无启动日志"}</strong>
          <span>{detail.latestLog ? formatDateTime(detail.latestLog.modifiedAt) : "第一次启动后会在这里留下日志"}</span>
        </div>
        <button class="btn btn-sm" onclick={onOpenLog} disabled={!detail.latestLog}>
          <Icon name="eye" size={13} />查看
        </button>
      </div>
      <div class="recent-row">
        <span class="recent-icon"><Icon name="clock" size={15} /></span>
        <div class="recent-copy">
          <strong>上次游玩</strong>
          <span>{relativeTime(detail.summary.lastPlayedAt)}</span>
        </div>
      </div>
    </div>
  </section>
</div>

<style>
  .notice-text {
    flex: 1;
    min-width: 0;
  }

  .missing-notice {
    align-items: center;
  }

  .repair-btn {
    flex: 0 0 auto;
  }

  .diagnostic-result {
    align-items: center;
  }

  .diagnostic-result code {
    padding: 1px 4px;
    border-radius: 4px;
    background: var(--surface-soft);
    font-family: "Cascadia Code", Consolas, monospace;
    font-size: 10.5px;
    word-break: break-all;
  }

  .stat-value.time {
    font-size: 17px;
    letter-spacing: -0.02em;
    line-height: 1.5;
  }
</style>
