<script lang="ts">
  import type { ArchivePreview, FomodGroup, FomodPlugin } from "../types";
  import { api, errorText } from "../api";
  import { fileName } from "../format";
  import { t } from "../i18n.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  type Props = {
    open: boolean;
    archivePath: string | null;
    busy?: boolean;
    onConfirm: (selected: string[]) => void;
    onCancel: () => void;
  };
  let { open, archivePath, busy = false, onConfirm, onCancel }: Props = $props();

  let preview = $state<ArchivePreview | null>(null);
  let loading = $state(false);
  let error = $state("");
  let selected = $state<string[]>([]);
  let step = $state(0);
  let lastPath = "";

  $effect(() => {
    if (!open) return;
    const path = archivePath ?? "";
    if (!path || path === lastPath) return;
    lastPath = path;
    void load(path);
  });

  async function load(path: string) {
    loading = true;
    error = "";
    preview = null;
    selected = [];
    step = 0;
    try {
      const result = await api.scanArchive(path);
      preview = result;
      const initial: string[] = [];
      for (const stepItem of result.fomod?.steps ?? []) {
        for (const group of stepItem.groups) {
          for (const plugin of group.plugins) {
            if (plugin.selected) initial.push(plugin.id);
          }
        }
      }
      selected = initial;
    } catch (cause) {
      error = errorText(cause);
    } finally {
      loading = false;
    }
  }

  function toggle(group: FomodGroup, plugin: FomodPlugin) {
    if (busy || plugin.locked) return;
    const kind = group.kind.toLowerCase();
    const ids = group.plugins.map((item) => item.id);
    if (kind === "selectexactlyone" || kind === "selectatmostone") {
      if (kind === "selectatmostone" && selected.includes(plugin.id)) {
        selected = selected.filter((id) => id !== plugin.id);
      } else {
        selected = selected.filter((id) => !ids.includes(id)).concat(plugin.id);
      }
      return;
    }
    if (selected.includes(plugin.id)) {
      selected = selected.filter((id) => id !== plugin.id);
    } else {
      selected = [...selected, plugin.id];
    }
  }

  function chosen(id: string) {
    return selected.includes(id);
  }

  const steps = $derived(preview?.fomod?.steps ?? []);
  const currentStep = $derived(steps[step] ?? null);
  const needsPick = $derived(steps.length > 0 && selected.length === 0);

  function handleCancel() {
    if (!busy) onCancel();
  }
</script>

<Modal
  {open}
  title={t("选择 FOMOD 安装选项")}
  subtitle={archivePath ? fileName(archivePath) : ""}
  width="720px"
  onClose={handleCancel}
>
  {#if loading}
    <div class="fomod-loading">
      <span class="spinner" style="width:16px;height:16px;"></span>
      {t("正在读取 FOMOD 配置…")}
    </div>
  {:else if error}
    <div class="notice-strip danger"><Icon name="alert" size={16} /><span>{error}</span></div>
  {:else if preview && currentStep}
    <div class="fomod-head">
      <strong>{preview.fomod?.moduleName || t("安装选项")}</strong>
      <span class="tag">{t("第 {0} / {1} 步", [step + 1, steps.length])}</span>
    </div>
    {#if currentStep.name}
      <h4 class="fomod-step-name">{currentStep.name}</h4>
    {/if}
    {#each currentStep.groups as group}
      <div class="fomod-group">
        <div class="fomod-group-head">
          <strong>{group.name}</strong>
          <span class="tag">{group.kind}</span>
        </div>
        {#each group.plugins as plugin (plugin.id)}
          <label class="fomod-plugin" class:selected={chosen(plugin.id)}>
            <input
              type="checkbox"
              checked={chosen(plugin.id)}
              disabled={plugin.locked || busy}
              onchange={() => toggle(group, plugin)}
            />
            <span class="fomod-plugin-copy">
              <strong>{plugin.name}</strong>
              {#if plugin.description}
                <small title={plugin.description}>{plugin.description}</small>
              {/if}
            </span>
          </label>
        {/each}
      </div>
    {/each}
    {#if needsPick}
      <p class="fomod-hint">{t("请至少选择一个要安装的选项，再开始导入。")}</p>
    {/if}
    <p class="fomod-note">
      {t("选完后启动器会把压缩包导入当前实例，并在成功后删除下载的压缩包。")}
    </p>
  {:else}
    <p class="fomod-hint">{t("这个压缩包没有需要选择的 FOMOD 选项。")}</p>
  {/if}
  {#snippet footer()}
    <button class="btn" onclick={handleCancel} disabled={busy}>{t("取消")}</button>
    {#if steps.length > 1}
      <button class="btn" onclick={() => (step = Math.max(0, step - 1))} disabled={step === 0 || busy}>
        {t("上一步")}
      </button>
      {#if step < steps.length - 1}
        <button class="btn" onclick={() => (step = Math.min(steps.length - 1, step + 1))} disabled={busy}>
          {t("下一步")}
        </button>
      {/if}
    {/if}
    <button
      class="btn btn-primary"
      onclick={() => onConfirm([...selected])}
      disabled={busy || loading || !!error || !preview || needsPick}
    >
      {#if busy}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
      {busy ? t("正在导入…") : t("确认并安装")}
    </button>
  {/snippet}
</Modal>

<style>
  .fomod-loading {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 24px 0;
    color: var(--muted);
    font-size: 12.5px;
  }

  .fomod-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    margin-bottom: 10px;
  }

  .fomod-head strong {
    font-size: 13px;
  }

  .fomod-step-name {
    margin: 0 0 10px;
    font-size: 13px;
    font-weight: 600;
  }

  .fomod-group {
    margin-bottom: 12px;
    padding: 10px;
    border: 1px solid var(--border);
    border-radius: 12px;
    background: rgba(255, 255, 255, 0.02);
  }

  .fomod-group-head {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 8px;
    font-size: 12px;
  }

  .fomod-plugin {
    display: flex;
    align-items: flex-start;
    gap: 9px;
    margin: 5px 0;
    padding: 7px 9px;
    border: 1px solid transparent;
    border-radius: 9px;
    cursor: pointer;
  }

  .fomod-plugin.selected {
    border-color: rgba(var(--gold-rgb), 0.35);
    background: rgba(var(--gold-rgb), 0.07);
  }

  .fomod-plugin input {
    margin-top: 3px;
    accent-color: var(--gold-strong);
  }

  .fomod-plugin-copy strong {
    display: block;
    font-size: 12px;
    font-weight: 550;
  }

  .fomod-plugin-copy small {
    display: block;
    margin-top: 2px;
    color: var(--muted-2);
    font-size: 11px;
    line-height: 1.5;
    white-space: pre-wrap;
  }

  .fomod-hint {
    margin: 8px 0 0;
    color: var(--danger);
    font-size: 11.5px;
  }

  .fomod-note {
    margin: 8px 0 0;
    color: var(--muted-2);
    font-size: 11px;
    line-height: 1.55;
  }
</style>
