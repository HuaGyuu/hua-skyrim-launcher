<script lang="ts">
  import type { InstanceDetail, PreflightReport } from "../types";
  import { formatDateTime, formatDuration, relativeTime } from "../format";
  import { t } from "../i18n.svelte";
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
    preflight: PreflightReport | null;
    preflightLoading: boolean;
    onRecheckPreflight: () => void;
    onOpenErrorCenter: () => void;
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
    onOpenReportFolder,
    preflight,
    preflightLoading,
    onRecheckPreflight,
    onOpenErrorCenter
  }: Props = $props();

  const base = $derived(detail.base);
  const latestBackup = $derived(detail.backups[0]);
  const missingPreview = $derived(detail.missingMasters.slice(0, 3));

  function severityTag(severity: string): string {
    if (severity === "error") return " danger";
    if (severity === "warning") return " gold";
    return "";
  }

  function severityLabel(severity: string): string {
    if (severity === "error") return t("错误", "Error");
    if (severity === "warning") return t("警告", "Warning");
    return t("提示", "Info");
  }
</script>

{#if !base?.valid}
  <div class="notice-strip danger">
    <Icon name="alert" size={17} />
    <span>{base?.errors.join(t("；", "; ")) || t("游戏本体不可用，请到设置中重新选择。", "The game base is unavailable. Please choose it again in Settings.")}</span>
  </div>
{:else if detail.missingMasters.length > 0}
  <div class="notice-strip danger missing-notice">
    <Icon name="alert" size={17} />
    <span class="notice-text">
      {t(
        `有 ${detail.missingMasters.length} 项缺失前置，启动会被阻止：`,
        `${detail.missingMasters.length} missing master(s) will block launching:`
      )}
      {#each missingPreview as item, index}
        {index > 0 ? t("；", "; ") : ""}{t(`${item.plugin} 需要 ${item.master}`, `${item.plugin} requires ${item.master}`)}
      {/each}{detail.missingMasters.length > 3 ? "…" : ""}
    </span>
    <button class="btn btn-sm repair-btn" onclick={onRepair} disabled={repairing}>
      {#if repairing}
        <span class="spinner" style="width:13px;height:13px;"></span>
        {t("正在修复…", "Repairing…")}
      {:else}
        <Icon name="spark" size={14} />
        {t("自动修复前置", "Auto-fix masters")}
      {/if}
    </button>
  </div>
{/if}

{#if diagnosticsPath}
  <div class="notice-strip diagnostic-result">
    <Icon name="check" size={16} />
    <span class="notice-text">
      {t("诊断信息已导出：", "Diagnostics exported: ")}<code title={diagnosticsPath}>{diagnosticsPath}</code>
    </span>
    <button class="btn btn-sm" onclick={onOpenReportFolder}>
      <Icon name="folder" size={14} />
      {t("打开所在文件夹", "Open containing folder")}
    </button>
  </div>
{/if}

<div class="stats-grid">
  <div class="stat-card">
    <div class="stat-label">MOD</div>
    <div class="stat-value">{detail.summary.modCount}<small>{t("个", "")}</small></div>
  </div>
  <div class="stat-card">
    <div class="stat-label">{t("启用中", "Enabled")}</div>
    <div class="stat-value">{detail.summary.enabledModCount}<small>{t("个", "")}</small></div>
  </div>
  <div class="stat-card">
    <div class="stat-label">{t("激活插件", "Active plugins")}</div>
    <div class="stat-value">{detail.summary.activePluginCount}<small>{t("个", "")}</small></div>
  </div>
  <div class="stat-card">
    <div class="stat-label">{t("存档", "Saves")}</div>
    <div class="stat-value">{detail.summary.saveCount}<small>{t("个", "")}</small></div>
  </div>
  <div class="stat-card">
    <div class="stat-label">{t("游玩时长", "Playtime")}</div>
    <div class="stat-value time">{formatDuration(detail.summary.playTimeMs)}</div>
  </div>
</div>

<div class="overview-grid">
  <section class="panel panel-pad">
    <div class="section-title">
      <h3>{t("运行环境", "Environment")}</h3>
      <span class={`tag${base?.valid ? " success" : base ? " danger" : ""}`}>
        {base?.valid ? t("本体就绪", "Base ready") : t("需要处理", "Needs attention")}
      </span>
    </div>
    <div class="status-list">
      <div class="status-row">
        <span class={`status-dot${base?.valid ? " ok" : base ? " bad" : ""}`}></span>
        <div class="status-copy">
          <strong>{t("游戏本体", "Game base")}</strong>
          <span>{base?.path ?? t("未登记", "Not registered")}</span>
        </div>
        <span class="tag">{base?.gameVersion ?? t("未知版本", "Unknown version")}</span>
      </div>
      <div class="status-row">
        <span class={`status-dot${base?.sksePresent ? " ok" : base ? " warn" : ""}`}></span>
        <div class="status-copy">
          <strong>SKSE</strong>
          <span>{base?.sksePresent ? t("已找到 skse64_loader.exe", "Found skse64_loader.exe") : t("缺少 SKSE，无法启动", "SKSE is missing; the game cannot launch")}</span>
        </div>
        <span class={`tag${base?.sksePresent ? " success" : ""}`}>{base?.sksePresent ? t("就绪", "Ready") : t("缺失", "Missing")}</span>
      </div>
      <div class="status-row">
        <span class={`status-dot ${detail.missingMasters.length === 0 ? "ok" : "bad"}`}></span>
        <div class="status-copy">
          <strong>{t("插件前置", "Plugin masters")}</strong>
          <span>
            {detail.missingMasters.length === 0
              ? t("所有激活插件的前置都已满足", "All masters for active plugins are present")
              : t(`${detail.missingMasters.length} 项前置缺失，启动前需要修复`, `${detail.missingMasters.length} missing master(s) must be fixed before launching`)}
          </span>
        </div>
        <span class={`tag${detail.missingMasters.length > 0 ? " danger" : ""}`}>
          {detail.missingMasters.length === 0 ? t("正常", "OK") : t("缺失", "Missing")}
        </span>
      </div>
      <div class="status-row">
        <span class="status-dot ok"></span>
        <div class="status-copy">
          <strong>{t("实例隔离", "Instance isolation")}</strong>
          <span>{t("存档、INI、plugins.txt 与根目录层均只属于本实例", "Saves, INI files, plugins.txt and root-layer files belong only to this instance")}</span>
        </div>
        <span class="tag success">{t("独立", "Isolated")}</span>
      </div>
    </div>
  </section>

  <section class="panel panel-pad">
    <div class="section-title"><h3>{t("快速操作", "Quick actions")}</h3></div>
    <div class="quick-actions">
      <button class="quick-action" onclick={() => onOpenTab("mods")}>
        <Icon name="package" size={17} />{t("管理 Mod", "Manage Mods")}
      </button>
      <button class="quick-action" onclick={() => onOpenTab("saves")}>
        <Icon name="save" size={17} />{t("查看存档", "View saves")}
      </button>
      <button class="quick-action" onclick={onBackup}>
        <Icon name="upload" size={17} />{t("立即备份", "Back up now")}
      </button>
      <button class="quick-action" onclick={onOpenFolder}>
        <Icon name="folder" size={17} />{t("打开实例目录", "Open instance folder")}
      </button>
      <button class="quick-action" onclick={onExportDiagnostics} disabled={diagnosticsBusy}>
        {#if diagnosticsBusy}
          <span class="spinner" style="width:14px;height:14px;"></span>
        {:else}
          <Icon name="file" size={17} />
        {/if}
        {t("导出诊断信息", "Export diagnostics")}
      </button>
      <button class="quick-action" onclick={onOpenErrorCenter}>
        <Icon name="alert" size={17} />{t("错误中心", "Error Center")}
      </button>
    </div>
    <div class="section-title" style="margin-top:18px;"><h3>{t("最近记录", "Recent activity")}</h3></div>
    <div class="recent-list">
      <div class="recent-row">
        <span class="recent-icon"><Icon name="upload" size={15} /></span>
        <div class="recent-copy">
          <strong>{latestBackup ? t(`${latestBackup.kind === "auto" ? "自动" : "手动"}备份`, `${latestBackup.kind === "auto" ? "Automatic" : "Manual"} backup`) : t("尚未备份", "No backup yet")}</strong>
          <span>{latestBackup ? formatDateTime(latestBackup.createdAt) : t("启动前会自动备份已有存档", "Existing saves are backed up automatically before each launch")}</span>
        </div>
        {#if latestBackup}<span class="tag">{t(`${latestBackup.fileCount} 文件`, `${latestBackup.fileCount} files`)}</span>{/if}
      </div>
      <div class="recent-row">
        <span class="recent-icon"><Icon name="file" size={15} /></span>
        <div class="recent-copy">
          <strong>{detail.latestLog?.fileName ?? t("暂无启动日志", "No launch log yet")}</strong>
          <span>{detail.latestLog ? formatDateTime(detail.latestLog.modifiedAt) : t("第一次启动后会在这里留下日志", "A log will appear here after the first launch")}</span>
        </div>
        <button class="btn btn-sm" onclick={onOpenLog} disabled={!detail.latestLog}>
          <Icon name="eye" size={13} />{t("查看", "View")}
        </button>
      </div>
      <div class="recent-row">
        <span class="recent-icon"><Icon name="clock" size={15} /></span>
        <div class="recent-copy">
          <strong>{t("上次游玩", "Last played")}</strong>
          <span>{relativeTime(detail.summary.lastPlayedAt)}</span>
        </div>
      </div>
    </div>
  </section>
</div>

<section class="panel panel-pad preflight-panel">
  <div class="section-title">
    <div class="preflight-title">
      <h3>{t("兼容性预检", "Compatibility Check")}</h3>
      {#if preflightLoading}
        <span class="tag">{t("检查中…", "Checking…")}</span>
      {:else if preflight && preflight.errorCount > 0}
        <span class="tag danger">{t(`${preflight.errorCount} 个错误`, `${preflight.errorCount} error(s)`)}</span>
      {:else if preflight && preflight.warningCount > 0}
        <span class="tag gold">{t(`${preflight.warningCount} 个警告`, `${preflight.warningCount} warning(s)`)}</span>
      {:else if preflight?.ok}
        <span class="tag success">{t("通过", "Passed")}</span>
      {/if}
    </div>
    <div class="preflight-actions">
      <button class="btn btn-sm" onclick={onRecheckPreflight} disabled={preflightLoading}>
        {#if preflightLoading}
          <span class="spinner" style="width:13px;height:13px;"></span>
          {t("检查中…", "Checking…")}
        {:else}
          <Icon name="refresh" size={13} />{t("重新检查", "Re-check")}
        {/if}
      </button>
      <button class="btn btn-sm" onclick={onOpenErrorCenter}>
        <Icon name="alert" size={13} />{t("错误中心", "Error Center")}
      </button>
    </div>
  </div>

  {#if preflightLoading && !preflight}
    <p class="preflight-hint">{t("正在检查 SKSE / 脚本 / 插件兼容性…", "Checking SKSE, script and plugin compatibility…")}</p>
  {:else if preflight && preflight.issues.length > 0}
    <ul class="preflight-issues">
      {#each preflight.issues as issue}
        <li class="preflight-issue">
          <span class={`tag${severityTag(issue.severity)}`}>{severityLabel(issue.severity)}</span>
          <div class="preflight-issue-copy">
            <strong>{issue.title}</strong>
            {#if issue.suggestion}
              <span class="preflight-suggestion">{t("建议：", "Suggestion: ")}{issue.suggestion}</span>
            {/if}
          </div>
        </li>
      {/each}
    </ul>
  {:else if preflight}
    <p class="preflight-hint">
      {t(
        "未发现已知的 SKSE 运行时/脚本版本、RaceMenu 或 Address Library 兼容问题。",
        "No known compatibility issues were found with the SKSE runtime or script version, RaceMenu or Address Library."
      )}
    </p>
  {:else}
    <p class="preflight-hint">{t("暂时无法完成预检，可点击重新检查。", "The check could not be completed. Try re-checking.")}</p>
  {/if}
</section>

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

  .preflight-panel {
    margin-top: 16px;
  }

  .preflight-title {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .preflight-actions {
    display: flex;
    flex: 0 0 auto;
    flex-wrap: wrap;
    gap: 8px;
  }

  .preflight-hint {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.65;
  }

  .preflight-issues {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .preflight-issue {
    display: flex;
    align-items: flex-start;
    gap: 9px;
    padding: 9px 11px;
    border: 1px solid var(--border);
    border-radius: 11px;
    background: var(--surface-soft);
  }

  .preflight-issue > .tag {
    flex: 0 0 auto;
  }

  .preflight-issue-copy {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }

  .preflight-issue-copy strong {
    color: var(--text);
    font-size: 12.5px;
    font-weight: 600;
    line-height: 1.5;
    word-break: break-word;
  }

  .preflight-suggestion {
    color: var(--muted);
    font-size: 11.5px;
    line-height: 1.55;
    word-break: break-word;
  }
</style>
