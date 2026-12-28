<script lang="ts">
  import type { ErrorCenterReport } from "../types";
  import { api, errorText } from "../api";
  import { formatBytes, formatDateTime } from "../format";
  import { t } from "../i18n.svelte";
  import { toast } from "../toast.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  type Props = {
    open: boolean;
    instanceId: string;
    instanceName?: string;
    onClose: () => void;
  };
  let { open, instanceId, instanceName = "", onClose }: Props = $props();

  let report = $state<ErrorCenterReport | null>(null);
  let loading = $state(false);
  let error = $state("");
  let papyrusBusy = $state(false);
  let expanded = $state<string | null>(null);
  let loadToken = 0;
  let wasOpen = false;
  let loadedInstance = "";

  $effect(() => {
    const isOpen = open;
    const id = instanceId;
    if (!isOpen) {
      wasOpen = false;
      return;
    }
    if (!wasOpen || loadedInstance !== id) {
      wasOpen = true;
      loadedInstance = id;
      expanded = null;
      report = null;
      error = "";
      void load(id);
    }
  });

  async function load(id: string) {
    if (!id) return;
    const token = ++loadToken;
    loading = true;
    error = "";
    try {
      const fresh = await api.getErrorCenter(id);
      if (token === loadToken) report = fresh;
    } catch (caught) {
      if (token === loadToken) error = errorText(caught);
    } finally {
      if (token === loadToken) loading = false;
    }
  }

  async function togglePapyrus() {
    if (!report || papyrusBusy) return;
    const id = report.instanceId || instanceId;
    const next = !report.papyrusEnabled;
    papyrusBusy = true;
    try {
      await api.setPapyrusLogging(id, next);
      toast.success(
        next
          ? t(
              "已开启 Papyrus 脚本日志，下次启动游戏后生效。",
              "Papyrus script logging is now enabled. It takes effect on the next launch."
            )
          : t("已关闭 Papyrus 脚本日志。", "Papyrus script logging is now disabled."),
        t("Papyrus 日志", "Papyrus logging")
      );
      await load(id);
    } catch (caught) {
      toast.error(
        errorText(caught),
        t("修改 Papyrus 日志设置失败", "Failed to change Papyrus logging settings")
      );
    } finally {
      papyrusBusy = false;
    }
  }

  function toggleLog(key: string) {
    expanded = expanded === key ? null : key;
  }

  function severityTag(severity: string): string {
    const value = severity.toLowerCase();
    if (value === "error" || value === "fatal" || value === "critical") return " danger";
    if (value === "warning" || value === "warn") return " gold";
    return "";
  }

  function severityLabel(severity: string): string {
    const value = severity.toLowerCase();
    if (value === "error") return t("错误", "Error");
    if (value === "fatal" || value === "critical") return t("严重", "Critical");
    if (value === "warning" || value === "warn") return t("警告", "Warning");
    if (value === "info") return t("提示", "Info");
    return severity || t("信息", "Info");
  }
</script>

<Modal
  {open}
  title={t("错误中心", "Error Center")}
  subtitle={instanceName
    ? t(`${instanceName} · 兼容性预检与游戏日志`, `${instanceName} · Compatibility check and game logs`)
    : t("兼容性预检与游戏日志", "Compatibility check and game logs")}
  width="860px"
  {onClose}
>
  {#if loading && !report}
    <div class="ec-loading">
      <span class="spinner" style="width: 16px; height: 16px;"></span>
      {t("正在收集预检结果与日志…", "Collecting check results and logs…")}
    </div>
  {:else if error && !report}
    <div class="ec-error">
      <div class="notice-strip danger" style="margin-bottom: 10px;">
        <Icon name="alert" size={16} />
        <span>{t(`无法读取错误中心：${error}`, `Cannot load Error Center: ${error}`)}</span>
      </div>
      <button class="btn btn-primary btn-sm" onclick={() => load(instanceId)}>
        <Icon name="refresh" size={14} />{t("重试", "Retry")}
      </button>
    </div>
  {:else if report}
    {#if error}
      <div class="notice-strip danger ec-banner">
        <Icon name="alert" size={16} />
        <span class="ec-banner-text">{t(`刷新失败：${error}`, `Refresh failed: ${error}`)}</span>
        <button class="btn btn-sm" onclick={() => load(instanceId)}>{t("重试", "Retry")}</button>
      </div>
    {/if}
    {#if loading}
      <div class="ec-refreshing">
        <span class="spinner" style="width: 13px; height: 13px;"></span>
        {t("正在刷新…", "Refreshing…")}
      </div>
    {/if}

    <section class="ec-section">
      <div class="ec-section-head">
        <h3>{t("兼容性预检", "Compatibility Check")}</h3>
        <div class="ec-tags">
          {#if report.preflight.errorCount > 0}
            <span class="tag danger">
              {t(`${report.preflight.errorCount} 个错误`, `${report.preflight.errorCount} error(s)`)}
            </span>
          {/if}
          {#if report.preflight.warningCount > 0}
            <span class="tag gold">
              {t(`${report.preflight.warningCount} 个警告`, `${report.preflight.warningCount} warning(s)`)}
            </span>
          {/if}
          {#if report.preflight.errorCount === 0 && report.preflight.warningCount === 0}
            <span class="tag success">{t("通过", "Passed")}</span>
          {/if}
          {#if report.preflight.gameVersion}
            <span class="tag">{t(`本体 ${report.preflight.gameVersion}`, `Base ${report.preflight.gameVersion}`)}</span>
          {/if}
        </div>
      </div>
      {#if report.preflight.issues.length === 0}
        <div class="ec-ok">
          <Icon name="check" size={15} />
          <span>
            {t(
              "未发现已知的 SKSE / RaceMenu / Address Library 版本兼容问题",
              "No known compatibility issues were found with SKSE, RaceMenu or Address Library versions"
            )}
          </span>
        </div>
      {:else}
        <div class="ec-issues">
          {#each report.preflight.issues as issue}
            <div class="ec-issue">
              <div class="ec-issue-head">
                <span class={`tag${severityTag(issue.severity)}`}>{severityLabel(issue.severity)}</span>
                <strong>{issue.title}</strong>
                {#if issue.modName}
                  <span class="tag ec-mod" title={issue.modName}>{issue.modName}</span>
                {/if}
              </div>
              {#if issue.detail}
                <p class="ec-detail">{issue.detail}</p>
              {/if}
              {#if issue.suggestion}
                <p class="ec-suggestion"><span>{t("建议：", "Suggestion: ")}</span>{issue.suggestion}</p>
              {/if}
            </div>
          {/each}
        </div>
      {/if}
    </section>

    <section class="ec-section">
      <div class="ec-section-head">
        <h3>{t("错误摘要", "Error summary")}</h3>
        <span class="tag">{t(`${report.findings.length} 条`, `${report.findings.length} item(s)`)}</span>
      </div>
      {#if report.findings.length === 0}
        <p class="ec-hint">{t("日志中没有发现错误行。", "No error lines were found in the logs.")}</p>
      {:else}
        <div class="ec-findings">
          {#each report.findings as finding}
            <div class="ec-finding">
              <div class="ec-finding-tags">
                <span class="tag ec-source" title={finding.source}>{finding.source}</span>
                <span class={`tag${severityTag(finding.severity)}`}>{severityLabel(finding.severity)}</span>
              </div>
              <div class="ec-finding-body">
                <span class="ec-finding-message">{finding.message}</span>
                {#if finding.line != null}
                  <span class="ec-finding-line">{t(`第 ${finding.line} 行`, `Line ${finding.line}`)}</span>
                {/if}
              </div>
            </div>
          {/each}
        </div>
      {/if}
    </section>

    {#if report.notes.length > 0}
      <section class="ec-section">
        <div class="ec-section-head"><h3>{t("备注", "Notes")}</h3></div>
        <ul class="ec-notes">
          {#each report.notes as note}
            <li><Icon name="info" size={13} /><span>{note}</span></li>
          {/each}
        </ul>
      </section>
    {/if}

    <section class="ec-section">
      <div class="ec-section-head">
        <h3>{t("Papyrus 脚本日志", "Papyrus script log")}</h3>
        <span class={`tag${report.papyrusEnabled ? " success" : ""}`}>
          {report.papyrusEnabled ? t("已启用", "Enabled") : t("未启用", "Disabled")}
        </span>
      </div>
      <div class="ec-papyrus">
        <p class="ec-hint">
          {#if report.papyrusEnabled}
            {t(
              "Papyrus 脚本日志已启用。下次运行游戏时，脚本错误会写入日志并可在下方查看。",
              "Papyrus script logging is enabled. On the next run, script errors will be written to the log and can be viewed below."
            )}
          {:else}
            {t(
              "Papyrus 脚本日志未启用，开启后下次运行游戏可在此查看脚本报错。开启会修改当前实例 config/Skyrim.ini 的 [Papyrus] bEnableLogging。",
              "Papyrus script logging is disabled. Enable it to read script errors here after the next run. Enabling it changes [Papyrus] bEnableLogging in this instance's config/Skyrim.ini."
            )}
          {/if}
        </p>
        <button class="btn btn-sm" onclick={togglePapyrus} disabled={papyrusBusy || loading}>
          {#if papyrusBusy}
            <span class="spinner" style="width: 13px; height: 13px;"></span>
            {t("正在保存…", "Saving…")}
          {:else}
            <Icon name={report.papyrusEnabled ? "x" : "check"} size={14} />
            {report.papyrusEnabled
              ? t("关闭 Papyrus 日志", "Disable Papyrus logging")
              : t("开启 Papyrus 日志", "Enable Papyrus logging")}
          {/if}
        </button>
      </div>
    </section>

    <section class="ec-section">
      <div class="ec-section-head">
        <h3>{t("日志文件", "Log files")}</h3>
        <span class="tag">{t(`${report.logs.length} 个`, `${report.logs.length} file(s)`)}</span>
      </div>
      {#if report.logs.length === 0}
        <p class="ec-hint">
          {t(
            "还没有可查看的日志。启动一次游戏后，SKSE / 游戏 / 崩溃日志会出现在这里。",
            "No logs to show yet. After one launch, SKSE, game and crash logs will appear here."
          )}
        </p>
      {:else}
        <div class="ec-logs">
          {#each report.logs as log (log.key)}
            <div class="ec-log">
              <button
                type="button"
                class="ec-log-head"
                onclick={() => toggleLog(log.key)}
                aria-expanded={expanded === log.key}
              >
                <span class="ec-log-label">{log.label}</span>
                <span class="ec-log-meta">{formatDateTime(log.modifiedAt)} · {formatBytes(log.sizeBytes)}</span>
                <span class={`ec-log-chevron${expanded === log.key ? " open" : ""}`}>
                  <Icon name="chevronDown" size={15} />
                </span>
              </button>
              {#if expanded === log.key}
                <pre class="log-view ec-log-content">{log.content || t("（日志为空）", "(log is empty)")}</pre>
              {/if}
            </div>
          {/each}
        </div>
      {/if}
    </section>
  {:else}
    <div class="ec-loading">
      <span class="spinner" style="width: 16px; height: 16px;"></span>
      {t("正在准备错误中心…", "Preparing Error Center…")}
    </div>
  {/if}

  {#snippet footer()}
    <button class="btn" onclick={() => load(instanceId)} disabled={loading || !instanceId}>
      {#if loading}
        <span class="spinner" style="width: 14px; height: 14px;"></span>
        {t("刷新中…", "Refreshing…")}
      {:else}
        <Icon name="refresh" size={14} />{t("刷新", "Refresh")}
      {/if}
    </button>
    <button class="btn btn-primary" onclick={onClose}>{t("关闭", "Close")}</button>
  {/snippet}
</Modal>

<style>
  .ec-loading {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 26px 0;
    color: var(--muted);
    font-size: 12px;
  }

  .ec-error {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
  }

  .ec-banner {
    align-items: center;
    margin-bottom: 10px;
  }

  .ec-banner-text {
    flex: 1;
    min-width: 0;
    word-break: break-word;
  }

  .ec-refreshing {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 10px;
    color: var(--muted-2);
    font-size: 11px;
  }

  .ec-section {
    padding: 13px 0;
  }

  .ec-section + .ec-section {
    border-top: 1px solid var(--border);
  }

  .ec-section-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    margin-bottom: 9px;
  }

  .ec-section-head h3 {
    color: var(--text);
    font-size: 13.5px;
    font-weight: 620;
    letter-spacing: -0.01em;
  }

  .ec-tags {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .ec-ok {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 12px;
    border: 1px solid rgba(76, 195, 138, 0.3);
    border-radius: 11px;
    background: rgba(76, 195, 138, 0.08);
    color: var(--text);
    font-size: 12px;
    line-height: 1.55;
  }

  .ec-ok :global(svg) {
    flex: 0 0 auto;
    color: var(--success);
  }

  .ec-issues {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .ec-issue {
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: 11px;
    background: var(--surface-soft);
  }

  .ec-issue-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .ec-issue-head strong {
    color: var(--text);
    font-size: 12.5px;
    font-weight: 620;
    line-height: 1.5;
    word-break: break-word;
  }

  .ec-mod {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .ec-detail {
    margin: 6px 0 0;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.65;
    white-space: pre-wrap;
    word-break: break-word;
  }

  .ec-suggestion {
    margin: 6px 0 0;
    color: var(--muted);
    font-size: 11.5px;
    line-height: 1.6;
    word-break: break-word;
  }

  .ec-suggestion span {
    color: var(--gold);
    font-weight: 600;
  }

  .ec-hint {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.65;
    word-break: break-word;
  }

  .ec-papyrus {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: 10px;
  }

  .ec-papyrus .ec-hint {
    flex: 1 1 320px;
    min-width: 0;
  }

  .ec-papyrus .btn {
    flex: 0 0 auto;
  }

  .ec-findings {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 320px;
    overflow-y: auto;
    padding-right: 4px;
  }

  .ec-finding {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 8px 10px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface-soft);
  }

  .ec-finding-tags {
    display: flex;
    flex: 0 0 auto;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px;
  }

  .ec-source {
    max-width: 180px;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .ec-finding-body {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }

  .ec-finding-message {
    color: var(--text);
    font-family: "Cascadia Code", Consolas, monospace;
    font-size: 11px;
    line-height: 1.6;
    white-space: pre-wrap;
    word-break: break-word;
  }

  .ec-finding-line {
    color: var(--muted-2);
    font-size: 10.5px;
  }

  .ec-notes {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .ec-notes li {
    display: flex;
    align-items: flex-start;
    gap: 7px;
    color: var(--muted);
    font-size: 11.5px;
    line-height: 1.6;
    word-break: break-word;
  }

  .ec-notes :global(svg) {
    flex: 0 0 auto;
    margin-top: 3px;
    color: var(--gold);
  }

  .ec-logs {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .ec-log {
    overflow: hidden;
    border: 1px solid var(--border);
    border-radius: 11px;
    background: var(--surface-soft);
  }

  .ec-log-head {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 9px 11px;
    color: var(--text);
    text-align: left;
    transition: background 0.16s ease;
  }

  .ec-log-head:hover {
    background: rgba(var(--gold-rgb), 0.06);
  }

  .ec-log-label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    color: var(--text);
    font-size: 12px;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .ec-log-meta {
    flex: 0 0 auto;
    color: var(--muted-2);
    font-size: 10.5px;
    white-space: nowrap;
  }

  .ec-log-chevron {
    display: grid;
    flex: 0 0 auto;
    place-items: center;
    color: var(--muted-2);
    transition: transform 0.18s ease;
  }

  .ec-log-chevron.open {
    transform: rotate(180deg);
  }

  .ec-log-content {
    max-height: 340px;
    margin: 0 10px 10px;
    cursor: text;
    user-select: text;
    word-break: break-word;
  }
</style>
