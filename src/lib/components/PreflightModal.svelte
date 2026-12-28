<script lang="ts">
  import type { PreflightReport } from "../types";
  import { formatDateTime } from "../format";
  import { t } from "../i18n.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  type Props = {
    open: boolean;
    report: PreflightReport | null;
    busy?: boolean;
    onCancel: () => void;
    onConfirm: () => void;
  };
  let { open, report, busy = false, onCancel, onConfirm }: Props = $props();

  const visibleIssues = $derived(
    report ? report.issues.filter((issue) => issue.severity !== "info") : []
  );
  const subtitle = $derived(
    !report
      ? t("启动前兼容性检查", "Compatibility check before launch")
      : report.errorCount > 0
        ? t(
            `启动前发现 ${report.errorCount} 个错误${report.warningCount > 0 ? `、${report.warningCount} 个警告` : ""}`,
            `Found ${report.errorCount} error(s)${report.warningCount > 0 ? ` and ${report.warningCount} warning(s)` : ""} before launch`
          )
        : report.warningCount > 0
          ? t(
              `启动前发现 ${report.warningCount} 个警告，建议处理后启动`,
              `Found ${report.warningCount} warning(s) before launch; fixing them first is recommended`
            )
          : t("未发现兼容性问题", "No compatibility issues found")
  );
</script>

<Modal
  {open}
  title={t("兼容性预检", "Compatibility Check")}
  {subtitle}
  width="680px"
  onClose={() => {
    if (!busy) onCancel();
  }}
>
  {#if report}
    {#if report.errorCount > 0}
      <div class="notice-strip danger preflight-summary">
        <Icon name="alert" size={17} />
        <span>
          {t(
            `发现 ${report.errorCount} 个错误${report.warningCount > 0 ? `、${report.warningCount} 个警告` : ""}。`,
            `Found ${report.errorCount} error(s)${report.warningCount > 0 ? ` and ${report.warningCount} warning(s)` : ""}.`
          )}
          {t(
            "继续启动可能导致游戏弹窗报错、闪退或存档异常，建议先按下方建议处理。",
            "Launching anyway may cause in-game error dialogs, crashes or save corruption. Fix the items below first if possible."
          )}
        </span>
      </div>
    {:else if report.warningCount > 0}
      <div class="notice-strip preflight-summary">
        <Icon name="info" size={17} />
        <span>
          {t(
            `发现 ${report.warningCount} 个警告，建议处理后启动；也可以忽略警告继续。`,
            `Found ${report.warningCount} warning(s). Fixing them first is recommended, but you can ignore them and continue.`
          )}
        </span>
      </div>
    {/if}

    <p class="preflight-meta">
      {t("检查时间 ", "Checked at ")}{formatDateTime(report.checkedAt)}{#if report.gameVersion}{t(" · 游戏本体版本 ", " · Game version ")}{report.gameVersion}{/if}
    </p>

    {#if visibleIssues.length > 0}
      <div class="issue-list">
        {#each visibleIssues as issue}
          <article class="issue-card">
            <div class="issue-head">
              <span class={`tag${issue.severity === "error" ? " danger" : " gold"}`}>
                {issue.severity === "error" ? t("错误", "Error") : t("警告", "Warning")}
              </span>
              <strong class="issue-title">{issue.title}</strong>
              {#if issue.modName}
                <span class="tag issue-mod" title={issue.modName}>{issue.modName}</span>
              {/if}
            </div>
            {#if issue.detail}
              <p class="issue-detail">{issue.detail}</p>
            {/if}
            {#if issue.suggestion}
              <p class="issue-suggestion"><span>{t("建议：", "Suggestion: ")}</span>{issue.suggestion}</p>
            {/if}
          </article>
        {/each}
      </div>
    {:else}
      <p class="preflight-empty">{t("没有需要处理的兼容性问题。", "There are no compatibility issues to resolve.")}</p>
    {/if}
  {/if}

  {#snippet footer()}
    <button class="btn" onclick={onCancel} disabled={busy}>{t("取消", "Cancel")}</button>
    <button class="btn btn-primary" onclick={onConfirm} disabled={busy}>
      {#if busy}
        <span class="spinner" style="width: 14px; height: 14px;"></span>
        {t("正在启动…", "Launching…")}
      {:else}
        {t("仍然启动", "Launch anyway")}
      {/if}
    </button>
  {/snippet}
</Modal>

<style>
  .preflight-summary {
    margin-bottom: 10px;
    line-height: 1.65;
  }

  .preflight-meta {
    margin: 0 0 12px;
    color: var(--muted-2);
    font-size: 11px;
    line-height: 1.5;
  }

  .issue-list {
    display: flex;
    flex-direction: column;
    gap: 10px;
    max-height: 50vh;
    overflow-y: auto;
    padding-right: 4px;
  }

  .issue-card {
    padding: 11px 12px;
    border: 1px solid var(--border);
    border-radius: 12px;
    background: var(--surface-soft);
  }

  .issue-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .issue-title {
    color: var(--text);
    font-size: 13px;
    font-weight: 620;
    line-height: 1.45;
    word-break: break-word;
  }

  .issue-mod {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .issue-detail {
    margin: 6px 0 0;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.65;
    white-space: pre-wrap;
    word-break: break-word;
  }

  .issue-suggestion {
    margin: 6px 0 0;
    color: var(--muted);
    font-size: 11.5px;
    line-height: 1.6;
    word-break: break-word;
  }

  .issue-suggestion span {
    color: var(--gold);
    font-weight: 600;
  }

  .preflight-empty {
    color: var(--muted);
    font-size: 12px;
  }
</style>
