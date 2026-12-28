<script lang="ts">
  import type {
    ArchiveGroup,
    ArchiveGroupChoice,
    ArchiveGroupKind,
    ArchivePreview,
    InstanceDetail,
    ModEntry
  } from "../types";
  import { api, errorText } from "../api";
  import { fileName, formatBytes } from "../format";
  import { toast } from "../toast.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  type Props = {
    detail: InstanceDetail;
    onUpdate: (detail: InstanceDetail) => void;
  };
  let { detail, onUpdate }: Props = $props();

  type WizardChoice = ArchiveGroupChoice & { group: ArchiveGroup };

  type WizardState = {
    path: string;
    preview: ArchivePreview;
    choices: WizardChoice[];
  };

  const KIND_OPTIONS: { value: ArchiveGroupKind; label: string }[] = [
    { value: "data", label: "游戏 Data 目录" },
    { value: "root", label: "游戏根目录" },
    { value: "config", label: "实例配置（INI）" },
    { value: "skip", label: "跳过不安装" }
  ];

  let installing = $state<{ current: number; total: number; name: string } | null>(null);
  let scanning = $state<{ current: number; total: number; name: string } | null>(null);
  let wizard = $state<WizardState | null>(null);
  let removeTarget = $state<ModEntry | null>(null);
  let removing = $state(false);

  let queue: string[] = [];
  let resolveWizard: ((choices: ArchiveGroupChoice[] | null) => void) | null = null;

  const busyProgress = $derived(installing ?? scanning);
  const isBusy = $derived(busyProgress !== null || wizard !== null);

  async function importMods() {
    if (isBusy) return;
    try {
      const paths = await api.pickArchives();
      if (paths.length > 0) await installPaths(paths);
    } catch (error) {
      toast.error(errorText(error), "导入失败");
    }
  }

  function openWizard(path: string, preview: ArchivePreview): Promise<ArchiveGroupChoice[] | null> {
    return new Promise((resolve) => {
      resolveWizard = resolve;
      wizard = {
        path,
        preview,
        choices: preview.groups.map((group) => ({
          prefix: group.prefix,
          kind: group.kind,
          group
        }))
      };
    });
  }

  function confirmWizard() {
    if (!wizard || installing) return;
    const choices: ArchiveGroupChoice[] = wizard.choices.map((choice) => ({
      prefix: choice.prefix,
      kind: choice.kind
    }));
    const resolve = resolveWizard;
    resolveWizard = null;
    resolve?.(choices);
  }

  function cancelWizard() {
    if (installing) return;
    queue = [];
    const resolve = resolveWizard;
    resolveWizard = null;
    wizard = null;
    resolve?.(null);
  }

  async function installPaths(paths: string[]) {
    const archives = paths.filter((path) => /\.(zip|7z)$/i.test(path));
    if (archives.length === 0) {
      toast.error("请选择 .zip 或 .7z 格式的 Mod 压缩包");
      return;
    }
    const instanceId = detail.summary.id;
    const total = archives.length;
    let latest = detail;
    let succeeded = 0;
    queue = [...archives];
    try {
      for (let index = 0; index < archives.length; index += 1) {
        const path = archives[index];
        const label = fileName(path);
        const position = { current: index + 1, total, name: label };
        try {
          scanning = position;
          const preview = await api.scanArchive(path);
          scanning = null;
          const choices = await openWizard(path, preview);
          if (choices === null) break;
          installing = position;
          latest = await api.installModWith(instanceId, path, choices);
          onUpdate(latest);
          succeeded += 1;
          installing = null;
          wizard = null;
          queue = queue.slice(1);
        } catch (error) {
          scanning = null;
          installing = null;
          resolveWizard = null;
          wizard = null;
          queue = queue.slice(1);
          toast.error(`${label}：${errorText(error)}`, "安装失败");
        }
      }
    } finally {
      scanning = null;
      installing = null;
    }
    if (succeeded > 0) {
      toast.success(`已导入 ${succeeded} 个 Mod`);
    }
  }

  async function toggle(mod: ModEntry, enabled: boolean) {
    try {
      const updated = await api.setModEnabled(detail.summary.id, mod.id, enabled);
      onUpdate(updated);
    } catch (error) {
      toast.error(errorText(error), "无法切换 Mod");
    }
  }

  async function move(mod: ModEntry, direction: 1 | -1) {
    try {
      const updated = await api.moveMod(detail.summary.id, mod.id, direction);
      onUpdate(updated);
    } catch (error) {
      toast.error(errorText(error), "无法调整顺序");
    }
  }

  async function confirmRemove() {
    if (!removeTarget) return;
    removing = true;
    try {
      const updated = await api.removeMod(detail.summary.id, removeTarget.id);
      onUpdate(updated);
      toast.success(`已移除 ${removeTarget.name}`);
      removeTarget = null;
    } catch (error) {
      toast.error(errorText(error), "移除失败");
    } finally {
      removing = false;
    }
  }
</script>

<div class="mods-toolbar">
  <div class="toolbar-copy">
    <h3>Mod</h3>
    <p>支持 .zip / .7z 本地导入；导入前会预扫描压缩包并按文件类型归类，确认后再安装，只影响当前实例。排在列表顶部的 Mod 文件优先级更高；新导入的 Mod 默认排在底部（最低优先级）。</p>
  </div>
  <div class="toolbar-actions">
    <button class="btn btn-primary" onclick={importMods} disabled={isBusy}>
      {#if isBusy}
        <span class="spinner" style="width: 14px; height: 14px;"></span>
      {:else}
        <Icon name="upload" size={15} />
      {/if}
      导入 Mod
    </button>
  </div>
</div>

{#if busyProgress}
  <div class="install-panel">
    <span class="spinner" style="width: 15px; height: 15px;"></span>
    <span>正在{busyProgress === installing ? "安装" : "扫描"} {busyProgress.current} / {busyProgress.total}：{busyProgress.name}</span>
    <span class="muted">请不要关闭启动器</span>
    <div class="modal-progress"><span style={`width: ${(busyProgress.current / busyProgress.total) * 100}%`}></span></div>
  </div>
{/if}

{#if detail.mods.length === 0}
  <div class="empty-state">
    <div class="empty-icon"><Icon name="package" size={24} /></div>
    <h3>这个实例是干净的</h3>
    <p>把本地 .zip / .7z 压缩包导入进来。每个 Mod 都会单独存放，启用与停用不会污染共享本体。</p>
    <button class="btn btn-primary" onclick={importMods} disabled={isBusy}>
      <Icon name="plus" size={15} />导入第一个 Mod
    </button>
  </div>
{:else}
  <div class="mod-list">
    {#each detail.mods as mod, index (mod.id)}
      <div class="mod-row" class:disabled={!mod.enabled}>
        <div class="mod-priority">{String(index + 1).padStart(2, "0")}</div>
        <div class="mod-main">
          <div class="mod-name" title={mod.name}>{mod.name}</div>
          <div class="mod-badges">
            <span class="tag">{mod.plugins.length} 插件</span>
            {#if mod.rootFileCount > 0}<span class="tag">根目录 {mod.rootFileCount}</span>{/if}
            <span class="tag">{mod.fileCount} 文件</span>
            <span class="tag">{formatBytes(mod.sizeBytes)}</span>
          </div>
        </div>
        <div class="mod-actions">
          <button
            class="btn-icon"
            title="提高优先级"
            aria-label="提高优先级"
            onclick={() => move(mod, 1)}
            disabled={index === 0}
          >
            <Icon name="chevronUp" size={16} />
          </button>
          <button
            class="btn-icon"
            title="降低优先级"
            aria-label="降低优先级"
            onclick={() => move(mod, -1)}
            disabled={index === detail.mods.length - 1}
          >
            <Icon name="chevronDown" size={16} />
          </button>
          <label class="switch" title={mod.enabled ? "停用" : "启用"}>
            <input
              type="checkbox"
              checked={mod.enabled}
              onchange={(event) => toggle(mod, (event.currentTarget as HTMLInputElement).checked)}
            />
            <span class="switch-track"></span>
          </label>
          <button
            class="btn-icon danger"
            title="移除"
            aria-label="移除"
            onclick={() => (removeTarget = mod)}
          >
            <Icon name="trash" size={16} />
          </button>
        </div>
      </div>
    {/each}
  </div>
{/if}

<Modal
  open={wizard !== null}
  title="导入 Mod"
  subtitle="预扫描完成，请确认各分组的安装位置。"
  width="760px"
  onClose={cancelWizard}
>
  {#if wizard}
    <div class="archive-summary">
      <strong class="archive-name" title={wizard.path}>{fileName(wizard.path)}</strong>
      <span class="tag">{wizard.preview.totalFiles} 个文件</span>
      <span class="tag">{formatBytes(wizard.preview.totalBytes)}</span>
      {#if wizard.preview.fomodPresent}<span class="tag gold">含 FOMOD</span>{/if}
    </div>

    {#if wizard.preview.fomodRequiresChoice}
      <div class="notice-strip import-notice">
        <span class="notice-icon"><Icon name="alert" size={15} /></span>
        <span>
          该 FOMOD 含可选文件组，当前会按你选择的分类安装全部文件，如需精细选择请先用其他工具安装。
        </span>
      </div>
    {/if}

    {#each wizard.preview.warnings as warning}
      <div class="notice-strip danger import-notice">
        <span class="notice-icon"><Icon name="alert" size={15} /></span>
        <span>{warning}</span>
      </div>
    {/each}

    {#if wizard.choices.length === 0}
      <p class="muted empty-groups">压缩包内没有可安装的文件</p>
    {:else}
      <div class="group-list">
        {#each wizard.choices as choice (choice.prefix)}
          <div class="group-row">
            <div class="group-main">
              <div class="group-head">
                <span class="group-prefix">{choice.prefix || "压缩包根目录的散落文件"}</span>
                <span class="tag">{choice.group.fileCount} 个文件</span>
                <span class="tag">{formatBytes(choice.group.sizeBytes)}</span>
              </div>
              {#if choice.group.samples.length > 0}
                <div class="group-samples muted" title={choice.group.samples.join("\n")}>
                  {choice.group.samples.slice(0, 3).join("  ·  ")}
                </div>
              {/if}
            </div>
            <div class="group-picker">
              <select
                bind:value={choice.kind}
                disabled={installing !== null}
                aria-label={`${choice.prefix || "压缩包根目录的散落文件"} 的安装位置`}
              >
                {#each KIND_OPTIONS as option (option.value)}
                  <option value={option.value}>{option.label}</option>
                {/each}
              </select>
              <span class="picker-caret"><Icon name="chevronDown" size={14} /></span>
            </div>
          </div>
        {/each}
      </div>
    {/if}

    <p class="muted config-hint">仅当压缩包内含 INI 预设时使用，会写入本实例配置</p>
  {/if}
  {#snippet footer()}
    <button class="btn" onclick={cancelWizard} disabled={installing !== null}>取消</button>
    <button class="btn btn-primary" onclick={confirmWizard} disabled={installing !== null}>
      {#if installing}<span class="spinner" style="width: 14px; height: 14px;"></span>{/if}
      开始导入
    </button>
  {/snippet}
</Modal>

<Modal
  open={removeTarget !== null}
  title="移除 Mod"
  width="440px"
  onClose={() => {
    if (!removing) removeTarget = null;
  }}
>
  <div class="modal-icon-badge danger"><Icon name="trash" size={19} /></div>
  <div class="modal-copy">
    将从本实例中删除 <strong>{removeTarget?.name ?? "这个 Mod"}</strong> 的文件与配置。
    这不会影响共享游戏本体，也不会影响其他实例。
  </div>
  <div class="form-actions" style="margin-top:20px;">
    <button class="btn" onclick={() => (removeTarget = null)} disabled={removing}>取消</button>
    <button class="btn btn-danger" onclick={confirmRemove} disabled={removing}>
      {#if removing}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
      确认移除
    </button>
  </div>
</Modal>

<style>
  .archive-summary {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    margin-bottom: 12px;
  }

  .archive-name {
    min-width: 0;
    overflow: hidden;
    color: var(--text);
    font-size: 13.5px;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .import-notice {
    margin-bottom: 10px;
  }

  .notice-icon {
    display: inline-flex;
    flex: 0 0 auto;
    margin-top: 2px;
  }

  .group-list {
    display: flex;
    flex-direction: column;
    max-height: 360px;
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: 12px;
    background: var(--surface-soft);
  }

  .empty-groups {
    padding: 18px 0;
    font-size: 12px;
    text-align: center;
  }

  .group-row {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 11px 13px;
    border-bottom: 1px solid var(--border);
  }

  .group-row:last-child {
    border-bottom: 0;
  }

  .group-main {
    flex: 1;
    min-width: 0;
  }

  .group-head {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    min-width: 0;
  }

  .group-prefix {
    min-width: 0;
    max-width: 100%;
    color: var(--text);
    font-size: 12.5px;
    font-weight: 550;
    overflow-wrap: anywhere;
  }

  .group-samples {
    margin-top: 4px;
    overflow: hidden;
    font-size: 10.5px;
    line-height: 1.5;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .group-picker {
    position: relative;
    flex: 0 0 auto;
  }

  .group-picker select {
    min-height: 34px;
    max-width: 176px;
    padding: 0 30px 0 11px;
    border: 1px solid var(--border);
    border-radius: 9px;
    background: var(--surface-soft);
    color: var(--text);
    font-size: 12px;
    cursor: pointer;
    outline: none;
    appearance: none;
    -webkit-appearance: none;
    transition:
      border-color 0.18s ease,
      background 0.18s ease,
      box-shadow 0.18s ease;
  }

  .group-picker select:hover {
    border-color: var(--border-strong);
  }

  .group-picker select:focus-visible {
    border-color: rgba(var(--gold-rgb), 0.5);
    box-shadow: 0 0 0 3px rgba(var(--gold-rgb), 0.12);
  }

  .group-picker select:disabled {
    opacity: 0.6;
    cursor: not-allowed;
  }

  .group-picker option {
    background: var(--surface-solid);
    color: var(--text);
  }

  .picker-caret {
    position: absolute;
    top: 50%;
    right: 9px;
    display: inline-flex;
    color: var(--muted);
    pointer-events: none;
    transform: translateY(-50%);
  }

  .config-hint {
    margin-top: 10px;
    font-size: 11px;
    line-height: 1.6;
  }
</style>
