<script lang="ts">
  import { api, errorText } from "../api";
  import { errorDialog } from "../errorDialog.svelte";
  import { t } from "../i18n.svelte";
  import { toast } from "../toast.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  let copied = $state(false);
  let exporting = $state(false);
  let exportedPath = $state("");
  let exportError = $state("");
  let opening = $state(false);

  $effect(() => {
    if (errorDialog.version < 0) return;
    copied = false;
    exporting = false;
    exportedPath = "";
    exportError = "";
    opening = false;
  });

  async function copyMessage() {
    const text = `${errorDialog.title}\n\n${errorDialog.message}`;
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
    } catch {
      toast.error(
        t(
          "无法写入剪贴板，请手动选中文本复制",
          "Could not write to the clipboard. Please select the text and copy it manually."
        ),
        t("复制失败", "Copy failed")
      );
    }
  }

  async function exportReport() {
    if (exporting) return;
    exporting = true;
    exportError = "";
    try {
      const path = await api.exportErrorReport(
        errorDialog.instanceId,
        errorDialog.title,
        errorDialog.message
      );
      if (path) {
        exportedPath = path;
        toast.success(t("错误报告已导出", "Error report exported"));
      }
      // null 表示用户取消了保存，静默处理。
    } catch (error) {
      exportError = errorText(error);
      toast.error(exportError, t("导出失败", "Export failed"));
    } finally {
      exporting = false;
    }
  }

  async function openFolder() {
    if (!exportedPath || opening) return;
    opening = true;
    try {
      await api.openReportFolder(exportedPath);
    } catch (error) {
      toast.error(errorText(error), t("无法打开文件夹", "Cannot open folder"));
    } finally {
      opening = false;
    }
  }
</script>

<Modal
  open={errorDialog.open}
  title={errorDialog.title}
  subtitle={t("完整错误信息", "Full error details")}
  width="760px"
  onClose={() => errorDialog.close()}
>
  <div class="error-meta">
    <span class="tag danger"><Icon name="alert" size={13} />{t("错误详情", "Error details")}</span>
    <span class="error-hint">
      {t(
        "导出的报告包含实例信息、Mod / 插件列表、缺失前置、最近启动日志、SKSE 日志与最近崩溃日志。",
        "The exported report contains instance info, the Mod and plugin lists, missing masters, the latest launch log, SKSE logs and the latest crash log."
      )}
    </span>
  </div>

  <pre class="log-view error-full">{errorDialog.message}</pre>

  {#if exportedPath}
    <div class="export-result">
      <div class="export-result-copy">
        <span>{t("已导出到", "Exported to")}</span>
        <code title={exportedPath}>{exportedPath}</code>
      </div>
      <button class="btn btn-sm" onclick={openFolder} disabled={opening}>
        <Icon name="folder" size={14} />
        {t("打开所在文件夹", "Open containing folder")}
      </button>
    </div>
  {/if}

  {#if exportError}
    <div class="notice-strip danger" style="margin:12px 0 0;">
      <Icon name="alert" size={16} />
      <span>{exportError}</span>
    </div>
  {/if}

  <div class="error-actions">
    <button class="btn" onclick={copyMessage}>
      <Icon name="copy" size={15} />
      {copied ? t("已复制", "Copied") : t("复制错误信息", "Copy error info")}
    </button>
    <button class="btn btn-primary" onclick={exportReport} disabled={exporting}>
      {#if exporting}
        <span class="spinner" style="width:14px;height:14px;"></span>
      {:else}
        <Icon name="file" size={15} />
      {/if}
      {t("导出错误信息", "Export error info")}
    </button>
    <button class="btn" onclick={() => errorDialog.close()}>{t("关闭", "Close")}</button>
  </div>
</Modal>

<style>
  .error-meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin-bottom: 10px;
  }

  .error-hint {
    color: var(--muted-2);
    font-size: 11px;
    line-height: 1.55;
  }

  .error-full {
    user-select: text;
    cursor: text;
    font-size: 11.5px;
  }

  .export-result {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: 12px;
    padding: 10px 12px;
    border: 1px solid rgba(var(--gold-rgb), 0.26);
    border-radius: 11px;
    background: rgba(var(--gold-rgb), 0.07);
  }

  .export-result-copy {
    flex: 1;
    min-width: 0;
  }

  .export-result-copy span {
    display: block;
    margin-bottom: 2px;
    color: var(--muted-2);
    font-size: 10.5px;
  }

  .export-result-copy code {
    display: block;
    overflow: hidden;
    color: var(--text);
    font-family: "Cascadia Code", Consolas, monospace;
    font-size: 11px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .error-actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 9px;
    margin-top: 16px;
  }
</style>
