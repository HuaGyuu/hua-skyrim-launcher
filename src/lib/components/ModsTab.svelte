<script lang="ts">
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { tick } from "svelte";
  import type {
    ArchiveGroup,
    ArchiveGroupChoice,
    ArchiveGroupKind,
    ArchivePreview,
    FomodGroup,
    FomodPlugin,
    InstanceDetail,
    ModEntry,
    ModInstallProgress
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
    fomodSelected: string[];
    fomodStep: number;
  };

  type WizardResult =
    | { kind: "groups"; choices: ArchiveGroupChoice[] }
    | { kind: "fomod"; selected: string[] };

  const KIND_OPTIONS = $derived<{ value: ArchiveGroupKind; label: string }[]>([
    { value: "data", label: t("游戏 Data 目录") },
    { value: "root", label: t("游戏根目录") },
    { value: "config", label: t("实例配置（INI）") },
    { value: "skip", label: t("跳过不安装") }
  ]);

  let installing = $state<{ current: number; total: number; name: string } | null>(null);
  let scanning = $state<{ current: number; total: number; name: string } | null>(null);
  let wizard = $state<WizardState | null>(null);
  let removeTarget = $state<ModEntry | null>(null);
  let removing = $state(false);
  let installProgress = $state<ModInstallProgress | null>(null);
  let modalTop = $state<HTMLElement | null>(null);
  const fomodImageCache = new Map<string, Promise<string | null>>();

  let dragIndex = $state<number | null>(null);
  let dropIndex = $state<number | null>(null);
  let reordering = $state(false);

  let queue: string[] = [];
  let resolveWizard: ((result: WizardResult | null) => void) | null = null;

  const busyProgress = $derived(installing ?? scanning);
  const isBusy = $derived(busyProgress !== null || wizard !== null);
  const installPercent = $derived(
    installing && installProgress && installProgress.totalBytes > 0
      ? Math.min(100, Math.round((installProgress.doneBytes / installProgress.totalBytes) * 100))
      : null
  );
  const fomodNeedsPick = $derived(
    (wizard?.preview.fomod?.steps.length ?? 0) > 0 && (wizard?.fomodSelected.length ?? 0) === 0
  );

  function loadFomodImage(archivePath: string, imagePath: string | null): Promise<string | null> {
    if (!imagePath) return Promise.resolve(null);
    const key = `${archivePath}\u0000${imagePath.toLowerCase()}`;
    let pending = fomodImageCache.get(key);
    if (!pending) {
      pending = api.getFomodImage(archivePath, imagePath).catch(() => null);
      fomodImageCache.set(key, pending);
    }
    return pending;
  }

  $effect(() => {
    let disposed = false;
    let unlisten: UnlistenFn | null = null;
    void listen<ModInstallProgress>("mod-install-progress", (event) => {
      if (!disposed) installProgress = event.payload;
    }).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  });

  async function importMods() {
    if (isBusy) return;
    try {
      const paths = await api.pickArchives();
      if (paths.length > 0) await installPaths(paths);
    } catch (error) {
      toast.error(errorText(error), t("导入失败"));
    }
  }

  function openWizard(path: string, preview: ArchivePreview): Promise<WizardResult | null> {
    return new Promise((resolve) => {
      resolveWizard = resolve;
      fomodImageCache.clear();
      const fomodSelected: string[] = [];
      for (const step of preview.fomod?.steps ?? []) {
        for (const group of step.groups) {
          for (const plugin of group.plugins) {
            if (plugin.selected) fomodSelected.push(plugin.id);
          }
        }
      }
      wizard = {
        path,
        preview,
        fomodSelected,
        fomodStep: 0,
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
    const resolve = resolveWizard;
    resolveWizard = null;
    const hasFomod = (wizard.preview.fomod?.steps.length ?? 0) > 0;
    if (hasFomod) {
      resolve?.({ kind: "fomod", selected: [...wizard.fomodSelected] });
      return;
    }
    const choices: ArchiveGroupChoice[] = wizard.choices.map((choice) => ({
      prefix: choice.prefix,
      kind: choice.kind
    }));
    resolve?.({ kind: "groups", choices });
  }

  function toggleFomod(group: FomodGroup, plugin: FomodPlugin) {
    if (!wizard || plugin.locked) return;
    const kind = group.kind.toLowerCase();
    const ids = group.plugins.map((item) => item.id);
    const selected = wizard.fomodSelected;
    if (kind === "selectexactlyone" || kind === "selectatmostone") {
      if (kind === "selectatmostone" && selected.includes(plugin.id)) {
        wizard.fomodSelected = selected.filter((id) => id !== plugin.id);
      } else {
        wizard.fomodSelected = selected.filter((id) => !ids.includes(id)).concat(plugin.id);
      }
      return;
    }
    if (selected.includes(plugin.id)) {
      wizard.fomodSelected = selected.filter((id) => id !== plugin.id);
    } else {
      wizard.fomodSelected = [...selected, plugin.id];
    }
  }

  function fomodChosen(id: string) {
    return wizard?.fomodSelected.includes(id) ?? false;
  }

  async function moveFomodStep(delta: number) {
    if (!wizard?.preview.fomod) return;
    const last = wizard.preview.fomod.steps.length - 1;
    wizard.fomodStep = Math.max(0, Math.min(last, wizard.fomodStep + delta));
    await tick();
    const panel = modalTop?.closest(".modal-panel") as HTMLElement | null;
    panel?.scrollTo({ top: 0 });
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
      toast.error(t("请选择 .zip 或 .7z 格式的 Mod 压缩包"));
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
          const decision = await openWizard(path, preview);
          if (decision === null) break;
          installing = position;
          installProgress = null;
          latest =
            decision.kind === "fomod"
              ? await api.installModFomod(instanceId, path, decision.selected)
              : await api.installModWith(instanceId, path, decision.choices);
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
            t("{0}：{1}", [label, errorText(error)]),
            t("安装失败")
          );
        }
      }
    } finally {
      scanning = null;
      installing = null;
    }
    if (succeeded > 0) {
      toast.success(t("已导入 {0} 个 Mod", [succeeded]));
    }
  }

  async function toggle(mod: ModEntry, enabled: boolean) {
    try {
      const updated = await api.setModEnabled(detail.summary.id, mod.id, enabled);
      onUpdate(updated);
    } catch (error) {
      toast.error(errorText(error), t("无法切换 Mod"));
    }
  }

  async function move(mod: ModEntry, direction: 1 | -1) {
    try {
      const updated = await api.moveMod(detail.summary.id, mod.id, direction);
      onUpdate(updated);
    } catch (error) {
      toast.error(errorText(error), t("无法调整顺序"));
    }
  }

  /** 拖动结束后一次性提交完整顺序，避免逐条调用导致的多次写盘。 */
  async function reorder(from: number, to: number) {
    if (from === to || reordering) return;
    const ids = detail.mods.map((mod) => mod.id);
    const [moved] = ids.splice(from, 1);
    if (!moved) return;
    ids.splice(to, 0, moved);
    reordering = true;
    try {
      const updated = await api.reorderMods(detail.summary.id, ids);
      onUpdate(updated);
    } catch (error) {
      toast.error(errorText(error), t("无法调整顺序"));
    } finally {
      reordering = false;
    }
  }

  function beginDrag(event: DragEvent, index: number) {
    if (isBusy || reordering) return;
    dragIndex = index;
    dropIndex = index;
    if (event.dataTransfer) {
      event.dataTransfer.effectAllowed = "move";
      event.dataTransfer.setData("text/plain", String(index));
    }
  }

  function dragOver(event: DragEvent, index: number) {
    if (dragIndex === null) return;
    event.preventDefault();
    if (event.dataTransfer) event.dataTransfer.dropEffect = "move";
    if (dropIndex !== index) dropIndex = index;
  }

  function endDrag() {
    dragIndex = null;
    dropIndex = null;
  }

  function dropOn(event: DragEvent, index: number) {
    event.preventDefault();
    const from = dragIndex;
    endDrag();
    if (from !== null && from !== index) void reorder(from, index);
  }

  async function confirmRemove() {
    if (!removeTarget) return;
    removing = true;
    try {
      const updated = await api.removeMod(detail.summary.id, removeTarget.id);
      onUpdate(updated);
      toast.success(t("已移除 {0}", [removeTarget.name]));
      removeTarget = null;
    } catch (error) {
      toast.error(errorText(error), t("移除失败"));
    } finally {
      removing = false;
    }
  }
</script>

<div class="mods-toolbar">
  <div class="toolbar-copy">
    <h3>Mod</h3>
    <p>{t("支持 .zip / .7z 本地导入；导入前会预扫描压缩包并按文件类型归类，确认后再安装，只影响当前实例。排在列表顶部的 Mod 文件优先级更高；新导入的 Mod 默认排在底部（最低优先级）。")}</p>
  </div>
  <div class="toolbar-actions">
    <button class="btn btn-primary" onclick={importMods} disabled={isBusy}>
      {#if isBusy}
        <span class="spinner" style="width: 14px; height: 14px;"></span>
      {:else}
        <Icon name="upload" size={15} />
      {/if}
      {t("导入 Mod")}
    </button>
  </div>
</div>

{#if busyProgress && !wizard}
  <div class="install-panel">
    <span class="spinner" style="width: 15px; height: 15px;"></span>
    <span>
      {t("正在{0} {1} / {2}：{3}", [busyProgress === installing ? "安装" : "扫描", busyProgress.current, busyProgress.total, busyProgress.name])}
    </span>
    {#if installPercent !== null}
      <span class="install-percent">{t("解压 {0}%", [installPercent])}</span>
    {/if}
    <span class="muted">{t("请不要关闭启动器")}</span>
    <div class="modal-progress"><span style={`width: ${installPercent ?? (busyProgress.current / busyProgress.total) * 100}%`}></span></div>
  </div>
{/if}

{#if detail.mods.length === 0}
  <div class="empty-state">
    <div class="empty-icon"><Icon name="package" size={24} /></div>
    <h3>{t("这个实例是干净的")}</h3>
    <p>{t("把本地 .zip / .7z 压缩包导入进来。每个 Mod 都会单独存放，启用与停用不会污染共享本体。")}</p>
    <button class="btn btn-primary" onclick={importMods} disabled={isBusy}>
      <Icon name="plus" size={15} />{t("导入第一个 Mod")}
    </button>
  </div>
{:else}
  <div class="mod-list">
    {#each detail.mods as mod, index (mod.id)}
      <div
        class="mod-row"
        class:disabled={!mod.enabled}
        class:dragging={dragIndex === index}
        class:drop-target={dropIndex === index && dragIndex !== null && dragIndex !== index}
        draggable={!isBusy && !reordering}
        ondragstart={(event) => beginDrag(event, index)}
        ondragover={(event) => dragOver(event, index)}
        ondrop={(event) => dropOn(event, index)}
        ondragend={endDrag}
      >
        <div class="mod-grip" title={t("拖动调整顺序")} aria-hidden="true">
          <Icon name="grip" size={14} />
        </div>
        <div class="mod-priority">{String(index + 1).padStart(2, "0")}</div>
        <div class="mod-main">
          <div class="mod-name" title={mod.name}>{mod.name}</div>
          <div class="mod-badges">
            <span class="tag">{t("{0} 插件", [mod.plugins.length])}</span>
            {#if mod.rootFileCount > 0}
              <span class="tag">{t("根目录 {0}", [mod.rootFileCount])}</span>
            {/if}
            <span class="tag">{t("{0} 文件", [mod.fileCount])}</span>
            <span class="tag">{formatBytes(mod.sizeBytes)}</span>
          </div>
        </div>
        <div class="mod-actions">
          <button
            class="btn-icon"
            title={t("提高优先级")}
            aria-label={t("提高优先级")}
            onclick={() => move(mod, 1)}
            disabled={index === 0}
          >
            <Icon name="chevronUp" size={16} />
          </button>
          <button
            class="btn-icon"
            title={t("降低优先级")}
            aria-label={t("降低优先级")}
            onclick={() => move(mod, -1)}
            disabled={index === detail.mods.length - 1}
          >
            <Icon name="chevronDown" size={16} />
          </button>
          <label class="switch" title={mod.enabled ? t("停用") : t("启用")}>
            <input
              type="checkbox"
              checked={mod.enabled}
              onchange={(event) => toggle(mod, (event.currentTarget as HTMLInputElement).checked)}
            />
            <span class="switch-track"></span>
          </label>
          <button
            class="btn-icon danger"
            title={t("移除")}
            aria-label={t("移除")}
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
  title={t("导入 Mod")}
  subtitle={(wizard?.preview.fomod?.steps.length ?? 0) > 0
    ? t("预扫描完成，请按向导选择要安装的选项。")
    : t("预扫描完成，请确认各分组的安装位置。")}
  width="760px"
  onClose={cancelWizard}
>
  {#if wizard}
    <div class="archive-summary" bind:this={modalTop}>
      <strong class="archive-name" title={wizard.path}>{fileName(wizard.path)}</strong>
      <span class="tag">{t("{0} 个文件", [wizard.preview.totalFiles])}</span>
      <span class="tag">{formatBytes(wizard.preview.totalBytes)}</span>
      {#if wizard.preview.fomodPresent}<span class="tag gold">{t("含 FOMOD")}</span>{/if}
    </div>

    {#if wizard.preview.fomod && wizard.preview.fomod.steps.length > 0}
      <div class="fomod-head">
        <strong>{wizard.preview.fomod.moduleName}</strong>
        <span class="tag">{t("第 {0} / {1} 步", [wizard.fomodStep + 1, wizard.preview.fomod.steps.length])}</span>
      </div>
      {#each wizard.preview.fomod.steps as step, stepIndex}
        {#if stepIndex === wizard.fomodStep}
          <h4 class="fomod-step-name">{step.name || t("步骤 {0}", [stepIndex + 1])}</h4>
          {#each step.groups as group}
            <div class="fomod-group">
              <div class="fomod-group-head">
                <strong>{group.name}</strong>
                <span class="tag">{group.kind}</span>
              </div>
              {#each group.plugins as plugin (plugin.id)}
                <label class="fomod-plugin" class:selected={fomodChosen(plugin.id)}>
                  <input
                    type="checkbox"
                    checked={fomodChosen(plugin.id)}
                    disabled={plugin.locked || installing !== null}
                    onchange={() => toggleFomod(group, plugin)}
                  />
                  <span class="fomod-plugin-copy">
                    <strong>{plugin.name}</strong>
                    {#if plugin.description}
                      <small title={plugin.description}>{plugin.description}</small>
                    {/if}
                    {#if plugin.image}
                      {#await loadFomodImage(wizard.path, plugin.image) then src}
                        {#if src}
                          <img class="fomod-image" src={src} alt={plugin.name} loading="lazy" />
                        {/if}
                      {/await}
                    {/if}
                  </span>
                </label>
              {/each}
            </div>
          {/each}
          <div class="fomod-nav">
            <button class="btn" onclick={() => moveFomodStep(-1)} disabled={wizard.fomodStep === 0}>
              {t("上一步")}
            </button>
            {#if wizard.fomodStep < wizard.preview.fomod.steps.length - 1}
              <button class="btn" onclick={() => moveFomodStep(1)}>{t("下一步")}</button>
            {/if}
          </div>
          {#if fomodNeedsPick}
            <p class="fomod-pick-hint">{t("请至少选择一个要安装的选项，再开始导入。")}</p>
          {/if}
        {/if}
      {/each}
    {:else}
      {#each wizard.preview.warnings as warning}
        <div class="notice-strip warning import-notice">
          <span class="notice-icon"><Icon name="alert" size={15} /></span>
          <span>{warning}</span>
        </div>
      {/each}

      {#if wizard.choices.length === 0}
        <p class="muted empty-groups">{t("压缩包内没有可安装的文件")}</p>
      {:else}
        <div class="group-list">
          {#each wizard.choices as choice (choice.prefix)}
            <div class="group-row">
              <div class="group-main">
                <div class="group-head">
                  <span class="group-prefix">
                    {choice.prefix || t("压缩包根目录的散落文件")}
                  </span>
                  <span class="tag">{t("{0} 个文件", [choice.group.fileCount])}</span>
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
                  aria-label={t("{0} 的安装位置", [choice.prefix || "压缩包根目录的散落文件"])}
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

      <p class="muted config-hint">{t("仅当压缩包内含 INI 预设时使用，会写入本实例配置")}</p>
    {/if}
  {/if}
  {#snippet footer()}
    {#if installing}
      <div class="modal-install-status">
        <div class="modal-install-line">
          <span class="spinner" style="width: 14px; height: 14px;"></span>
          <span class="modal-install-label">
            {t("正在{0} {1} / {2}：{3}", ["安装", installing.current, installing.total, installing.name])}
          </span>
          {#if installPercent !== null}
            <span class="install-percent">{t("解压 {0}%", [installPercent])}</span>
          {/if}
        </div>
        <div class="modal-progress">
          <span style={`width: ${installPercent ?? (installing.current / installing.total) * 100}%`}></span>
        </div>
      </div>
    {/if}
    <button class="btn" onclick={cancelWizard} disabled={installing !== null}>{t("取消")}</button>
    <button class="btn btn-primary" onclick={confirmWizard} disabled={installing !== null || fomodNeedsPick}>
      {#if installing}<span class="spinner" style="width: 14px; height: 14px;"></span>{/if}
      {installing ? t("正在导入") : t("开始导入")}
    </button>
  {/snippet}
</Modal>

<Modal
  open={removeTarget !== null}
  title={t("移除 Mod")}
  width="440px"
  onClose={() => {
    if (!removing) removeTarget = null;
  }}
>
  <div class="modal-icon-badge danger"><Icon name="trash" size={19} /></div>
  <div class="modal-copy">
    {t("将从本实例中删除 ")}<strong>{removeTarget?.name ?? t("这个 Mod")}</strong>{t(" 的文件与配置。")}
    {t("这不会影响共享游戏本体，也不会影响其他实例。")}
  </div>
  <div class="form-actions" style="margin-top:20px;">
    <button class="btn" onclick={() => (removeTarget = null)} disabled={removing}>{t("取消")}</button>
    <button class="btn btn-danger" onclick={confirmRemove} disabled={removing}>
      {#if removing}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
      {t("确认移除")}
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
