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
  import { t } from "../i18n.svelte";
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

  const KIND_OPTIONS = $derived<{ value: ArchiveGroupKind; label: string }[]>([
    { value: "data", label: t("游戏 Data 目录", "Game Data folder") },
    { value: "root", label: t("游戏根目录", "Game root folder") },
    { value: "config", label: t("实例配置（INI）", "Instance config (INI)") },
    { value: "skip", label: t("跳过不安装", "Do not install") }
  ]);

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
      toast.error(errorText(error), t("导入失败", "Import failed"));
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
      toast.error(t("请选择 .zip 或 .7z 格式的 Mod 压缩包", "Choose .zip or .7z mod archives"));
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
          toast.error(
            t(`${label}：${errorText(error)}`, `${label}: ${errorText(error)}`),
            t("安装失败", "Install failed")
          );
        }
      }
    } finally {
      scanning = null;
      installing = null;
    }
    if (succeeded > 0) {
      toast.success(t(`已导入 ${succeeded} 个 Mod`, `Imported ${succeeded} mod(s)`));
    }
  }

  async function toggle(mod: ModEntry, enabled: boolean) {
    try {
      const updated = await api.setModEnabled(detail.summary.id, mod.id, enabled);
      onUpdate(updated);
    } catch (error) {
      toast.error(errorText(error), t("无法切换 Mod", "Cannot toggle mod"));
    }
  }

  async function move(mod: ModEntry, direction: 1 | -1) {
    try {
      const updated = await api.moveMod(detail.summary.id, mod.id, direction);
      onUpdate(updated);
    } catch (error) {
      toast.error(errorText(error), t("无法调整顺序", "Cannot reorder"));
    }
  }

  async function confirmRemove() {
    if (!removeTarget) return;
    removing = true;
    try {
      const updated = await api.removeMod(detail.summary.id, removeTarget.id);
      onUpdate(updated);
      toast.success(t(`已移除 ${removeTarget.name}`, `Removed ${removeTarget.name}`));
      removeTarget = null;
    } catch (error) {
      toast.error(errorText(error), t("移除失败", "Remove failed"));
    } finally {
      removing = false;
    }
  }
</script>

<div class="mods-toolbar">
  <div class="toolbar-copy">
    <h3>Mod</h3>
    <p>{t(
      "支持 .zip / .7z 本地导入；导入前会预扫描压缩包并按文件类型归类，确认后再安装，只影响当前实例。排在列表顶部的 Mod 文件优先级更高；新导入的 Mod 默认排在底部（最低优先级）。",
      "Supports local .zip / .7z archives. Each archive is pre-scanned and grouped by file type for confirmation before installing, and only this instance is affected. Mods higher in the list win conflicts; newly imported mods are added at the bottom (lowest priority)."
    )}</p>
  </div>
  <div class="toolbar-actions">
    <button class="btn btn-primary" onclick={importMods} disabled={isBusy}>
      {#if isBusy}
        <span class="spinner" style="width: 14px; height: 14px;"></span>
      {:else}
        <Icon name="upload" size={15} />
      {/if}
      {t("导入 Mod", "Import Mods")}
    </button>
  </div>
</div>

{#if busyProgress}
  <div class="install-panel">
    <span class="spinner" style="width: 15px; height: 15px;"></span>
    <span>
      {t(
        `正在${busyProgress === installing ? "安装" : "扫描"} ${busyProgress.current} / ${busyProgress.total}：${busyProgress.name}`,
        `${busyProgress === installing ? "Installing" : "Scanning"} ${busyProgress.current} / ${busyProgress.total}: ${busyProgress.name}`
      )}
    </span>
    <span class="muted">{t("请不要关闭启动器", "Please keep the launcher open")}</span>
    <div class="modal-progress"><span style={`width: ${(busyProgress.current / busyProgress.total) * 100}%`}></span></div>
  </div>
{/if}

{#if detail.mods.length === 0}
  <div class="empty-state">
    <div class="empty-icon"><Icon name="package" size={24} /></div>
    <h3>{t("这个实例是干净的", "This instance is clean")}</h3>
    <p>{t(
      "把本地 .zip / .7z 压缩包导入进来。每个 Mod 都会单独存放，启用与停用不会污染共享本体。",
      "Import local .zip / .7z archives. Each mod is stored separately, so enabling or disabling it never touches the shared game base."
    )}</p>
    <button class="btn btn-primary" onclick={importMods} disabled={isBusy}>
      <Icon name="plus" size={15} />{t("导入第一个 Mod", "Import your first mod")}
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
            <span class="tag">{t(`${mod.plugins.length} 插件`, `${mod.plugins.length} plugins`)}</span>
            {#if mod.rootFileCount > 0}
              <span class="tag">{t(`根目录 ${mod.rootFileCount}`, `Root ${mod.rootFileCount}`)}</span>
            {/if}
            <span class="tag">{t(`${mod.fileCount} 文件`, `${mod.fileCount} files`)}</span>
            <span class="tag">{formatBytes(mod.sizeBytes)}</span>
          </div>
        </div>
        <div class="mod-actions">
          <button
            class="btn-icon"
            title={t("提高优先级", "Increase priority")}
            aria-label={t("提高优先级", "Increase priority")}
            onclick={() => move(mod, 1)}
            disabled={index === 0}
          >
            <Icon name="chevronUp" size={16} />
          </button>
          <button
            class="btn-icon"
            title={t("降低优先级", "Decrease priority")}
            aria-label={t("降低优先级", "Decrease priority")}
            onclick={() => move(mod, -1)}
            disabled={index === detail.mods.length - 1}
          >
            <Icon name="chevronDown" size={16} />
          </button>
          <label class="switch" title={mod.enabled ? t("停用", "Disable") : t("启用", "Enable")}>
            <input
              type="checkbox"
              checked={mod.enabled}
              onchange={(event) => toggle(mod, (event.currentTarget as HTMLInputElement).checked)}
            />
            <span class="switch-track"></span>
          </label>
          <button
            class="btn-icon danger"
            title={t("移除", "Remove")}
            aria-label={t("移除", "Remove")}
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
  title={t("导入 Mod", "Import Mods")}
  subtitle={t("预扫描完成，请确认各分组的安装位置。", "Pre-scan complete. Confirm where each group should be installed.")}
  width="760px"
  onClose={cancelWizard}
>
  {#if wizard}
    <div class="archive-summary">
      <strong class="archive-name" title={wizard.path}>{fileName(wizard.path)}</strong>
      <span class="tag">{t(`${wizard.preview.totalFiles} 个文件`, `${wizard.preview.totalFiles} files`)}</span>
      <span class="tag">{formatBytes(wizard.preview.totalBytes)}</span>
      {#if wizard.preview.fomodPresent}<span class="tag gold">{t("含 FOMOD", "FOMOD included")}</span>{/if}
    </div>

    {#if wizard.preview.fomodRequiresChoice}
      <div class="notice-strip import-notice">
        <span class="notice-icon"><Icon name="alert" size={15} /></span>
        <span>
          {t(
            "该 FOMOD 含可选文件组，当前会按你选择的分类安装全部文件，如需精细选择请先用其他工具安装。",
            "This FOMOD contains optional file groups. All files will be installed according to the categories you choose; use another tool first if you need fine-grained selection."
          )}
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
      <p class="muted empty-groups">{t("压缩包内没有可安装的文件", "The archive contains no installable files")}</p>
    {:else}
      <div class="group-list">
        {#each wizard.choices as choice (choice.prefix)}
          <div class="group-row">
            <div class="group-main">
              <div class="group-head">
                <span class="group-prefix">
                  {choice.prefix || t("压缩包根目录的散落文件", "Loose files at the archive root")}
                </span>
                <span class="tag">{t(`${choice.group.fileCount} 个文件`, `${choice.group.fileCount} files`)}</span>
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
                aria-label={t(
                  `${choice.prefix || "压缩包根目录的散落文件"} 的安装位置`,
                  `Install location for ${choice.prefix || "loose files at the archive root"}`
                )}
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

    <p class="muted config-hint">{t(
      "仅当压缩包内含 INI 预设时使用，会写入本实例配置",
      "Only needed when the archive contains INI presets; they are written to this instance configuration"
    )}</p>
  {/if}
  {#snippet footer()}
    <button class="btn" onclick={cancelWizard} disabled={installing !== null}>{t("取消", "Cancel")}</button>
    <button class="btn btn-primary" onclick={confirmWizard} disabled={installing !== null}>
      {#if installing}<span class="spinner" style="width: 14px; height: 14px;"></span>{/if}
      {t("开始导入", "Start import")}
    </button>
  {/snippet}
</Modal>

<Modal
  open={removeTarget !== null}
  title={t("移除 Mod", "Remove Mod")}
  width="440px"
  onClose={() => {
    if (!removing) removeTarget = null;
  }}
>
  <div class="modal-icon-badge danger"><Icon name="trash" size={19} /></div>
  <div class="modal-copy">
    {t("将从本实例中删除 ", "This will delete the files and config of ")}<strong>{removeTarget?.name ?? t("这个 Mod", "this mod")}</strong>{t(" 的文件与配置。", " from this instance.")}
    {t(
      "这不会影响共享游戏本体，也不会影响其他实例。",
      "It does not affect the shared game base or any other instance."
    )}
  </div>
  <div class="form-actions" style="margin-top:20px;">
    <button class="btn" onclick={() => (removeTarget = null)} disabled={removing}>{t("取消", "Cancel")}</button>
    <button class="btn btn-danger" onclick={confirmRemove} disabled={removing}>
      {#if removing}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
      {t("确认移除", "Confirm removal")}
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
