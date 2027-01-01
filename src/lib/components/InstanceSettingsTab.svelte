<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import type {
    Accent,
    InstanceConfigPick,
    InstanceDetail,
    InstanceExportProgress,
    InstanceImportProgress,
    InstancePackagePick
  } from "../types";
  import { ACCENTS } from "../types";
  import { api, errorText } from "../api";
  import { formatBytes, formatDateTime } from "../format";
  import { accentLabel, t } from "../i18n.svelte";
  import { toast } from "../toast.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  type Props = {
    detail: InstanceDetail;
    locked: boolean;
    onUpdate: (detail: InstanceDetail) => void;
    onDeleted: () => void;
    onOpenLog: () => void;
    onOpenInstance: (id: string) => void;
  };
  let { detail, locked, onUpdate, onDeleted, onOpenLog, onOpenInstance }: Props = $props();

  let name = $state(detail.summary.name);
  let accent = $state<Accent>((detail.summary.accent as Accent) || "frost");
  let savedId = $state(detail.summary.id);
  let saving = $state(false);
  let deleteOpen = $state(false);
  let deleting = $state(false);
  let cloneOpen = $state(false);
  let cloning = $state(false);
  let exporting = $state(false);
  let importPick = $state<InstanceConfigPick | null>(null);
  let importPreview = $derived(importPick?.preview ?? null);
  let importing = $state(false);
  let importIni = $state(true);
  let exportingAll = $state(false);
  let exportProgress = $state<InstanceExportProgress | null>(null);
  let unlistenExport: UnlistenFn | null = null;
  let packagePick = $state<InstancePackagePick | null>(null);
  let packagePreview = $derived(packagePick?.preview ?? null);
  let importingAll = $state(false);
  let importProgress = $state<InstanceImportProgress | null>(null);
  let unlistenImport: UnlistenFn | null = null;
  let disposed = false;
  let savingSnapshotKeep = $state(false);
  let snapshotKeep = $state("");
  let lastKeepSyncId = "";
  let lastKeepSyncValue = "";

  const exportPercent = $derived(
    exportProgress && exportProgress.totalBytes > 0
      ? Math.min(100, Math.round((exportProgress.doneBytes / exportProgress.totalBytes) * 100))
      : 0
  );

  const importPercent = $derived(
    importProgress && importProgress.totalBytes > 0
      ? Math.min(100, Math.round((importProgress.doneBytes / importProgress.totalBytes) * 100))
      : 0
  );

  onMount(() => {
    void listen<InstanceExportProgress>("instance-export-progress", (event) => {
      if (exportingAll) exportProgress = event.payload;
    })
      .then((unlisten) => {
        if (disposed) unlisten();
        else unlistenExport = unlisten;
      })
      .catch(() => {
        // 进度事件监听失败不影响导出本身；完成后仍会弹出结果提示。
      });
    void listen<InstanceImportProgress>("instance-import-progress", (event) => {
      if (importingAll) importProgress = event.payload;
    })
      .then((unlisten) => {
        if (disposed) unlisten();
        else unlistenImport = unlisten;
      })
      .catch(() => {
        // 进度事件监听失败不影响导入本身；完成后仍会弹出结果提示。
      });
  });

  onDestroy(() => {
    disposed = true;
    unlistenExport?.();
    unlistenExport = null;
    unlistenImport?.();
    unlistenImport = null;
  });

  $effect(() => {
    const id = detail.summary.id;
    const persisted = detail.autoSnapshotKeep == null ? "" : String(detail.autoSnapshotKeep);
    // 只在外观保存等刷新后保留尚未保存的输入；切换实例或已保存值变化时才回填。
    if (id === lastKeepSyncId && persisted === lastKeepSyncValue) return;
    lastKeepSyncId = id;
    lastKeepSyncValue = persisted;
    snapshotKeep = persisted;
  });

  $effect(() => {
    if (detail.summary.id !== savedId) {
      savedId = detail.summary.id;
      name = detail.summary.name;
      accent = (detail.summary.accent as Accent) || "frost";
    }
  });

  async function save() {
    if (locked) return;
    if (!name.trim()) {
      toast.error(t("实例名称不能为空"));
      return;
    }
    saving = true;
    try {
      const updated = await api.updateInstance(detail.summary.id, name.trim(), accent);
      onUpdate(updated);
      toast.success(t("已保存实例外观"));
    } catch (error) {
      toast.error(errorText(error), t("保存失败"));
    } finally {
      saving = false;
    }
  }

  async function saveSnapshotKeep() {
    if (locked) return;
    // type="number" inputs bind a number in Svelte, so coerce before trimming.
    const rawKeep = String(snapshotKeep ?? "").trim();
    let limit: number | null = null;
    if (rawKeep !== "") {
      const parsed = Number(rawKeep);
      if (!Number.isInteger(parsed) || parsed < 1 || parsed > 500) {
        toast.error(t("自动快照保留份数应为 1–500 的整数，留空则使用全局设置"));
        return;
      }
      limit = parsed;
    }
    savingSnapshotKeep = true;
    try {
      const withSnapshot = await api.setInstanceAutoSnapshotKeep(detail.summary.id, limit);
      onUpdate(withSnapshot);
      toast.success(t("已保存自动快照保留份数"));
    } catch (error) {
      toast.error(errorText(error), t("保存失败"));
    } finally {
      savingSnapshotKeep = false;
    }
  }

  async function openRoot() {
    try {
      await api.openInstanceFolder(detail.summary.id);
    } catch (error) {
      toast.error(errorText(error));
    }
  }

  async function openSaves() {
    try {
      await api.openSavesFolder(detail.summary.id);
    } catch (error) {
      toast.error(errorText(error));
    }
  }

  async function deleteInstance() {
    if (locked) return;
    deleting = true;
    try {
      await api.deleteInstance(detail.summary.id);
      deleteOpen = false;
      toast.success(t("已删除实例 {0}", [detail.summary.name]));
      onDeleted();
    } catch (error) {
      toast.error(errorText(error), t("删除失败"));
    } finally {
      deleting = false;
    }
  }

  async function cloneInstance() {
    if (locked || cloning) return;
    cloning = true;
    try {
      const copy = await api.cloneInstance(detail.summary.id);
      cloneOpen = false;
      toast.success(t("已复制为「{0}」", [copy.summary.name]));
      onOpenInstance(copy.summary.id);
    } catch (error) {
      toast.error(errorText(error), t("复制实例失败"));
    } finally {
      cloning = false;
    }
  }

  async function exportConfig() {
    if (exporting) return;
    exporting = true;
    try {
      const path = await api.exportInstanceConfig(detail.summary.id);
      if (!path) return;
      toast.success(t("实例配置已导出到 {0}", [path]), t("导出完成"));
    } catch (error) {
      toast.error(errorText(error), t("导出配置失败"));
    } finally {
      exporting = false;
    }
  }

  async function pickImport() {
    if (locked) return;
    try {
      const picked = await api.pickInstanceConfig(detail.summary.id);
      if (!picked) return;
      importPick = picked;
      importIni = picked.preview.hasIni;
    } catch (error) {
      toast.error(errorText(error), t("读取配置失败"));
    }
  }

  async function confirmImport() {
    if (!importPick || importing) return;
    importing = true;
    try {
      const result = await api.importInstanceConfig(
        detail.summary.id,
        importPick.path,
        importIni && importPick.preview.hasIni
      );
      importPick = null;
      onUpdate(result.detail);
      toast.success(
        t("已导入配置：匹配 {0} 个 Mod，导入 {1} 个预设", [
          result.matchedMods,
          result.importedPresets
        ])
      );
    } catch (error) {
      toast.error(errorText(error), t("导入配置失败"));
    } finally {
      importing = false;
    }
  }

  async function exportAll() {
    if (exportingAll) return;
    try {
      const path = await api.pickInstancePackage(detail.summary.id);
      if (!path) return;
      exportingAll = true;
      exportProgress = null;
      const result = await api.exportInstancePackage(detail.summary.id, path);
      toast.success(
        t("已导出全部内容到 {0}（{1}，{2} 个文件）", [
          result.path,
          formatBytes(result.archiveBytes),
          result.fileCount
        ]),
        t("导出完成")
      );
    } catch (error) {
      toast.error(errorText(error), t("导出全部内容失败"));
    } finally {
      exportingAll = false;
      exportProgress = null;
    }
  }

  async function pickPackageImport() {
    if (importingAll || exportingAll) return;
    try {
      const picked = await api.pickInstancePackageImport(detail.summary.id);
      if (!picked) return;
      packagePick = picked;
      importProgress = null;
    } catch (error) {
      toast.error(errorText(error), t("读取实例包失败"));
    }
  }

  async function confirmPackageImport() {
    if (!packagePick || importingAll) return;
    importingAll = true;
    importProgress = null;
    try {
      const result = await api.importInstancePackage(detail.summary.id, packagePick.path);
      packagePick = null;
      onUpdate(result.detail);
      toast.success(
        t("已把全部内容导入当前实例「{0}」（{1} 个文件）", [
          result.detail.summary.name,
          result.fileCount
        ]),
        t("导入完成")
      );
    } catch (error) {
      toast.error(errorText(error), t("导入全部内容失败"));
    } finally {
      importingAll = false;
      importProgress = null;
    }
  }
</script>

<div class="settings-grid">
  <section class="panel panel-pad">
    <div class="section-title"><h3>{t("实例外观")}</h3></div>
    <div class="form-row">
      <label class="field-label" for="edit-instance-name">{t("实例名称")}</label>
      <input id="edit-instance-name" class="input" bind:value={name} maxlength="48" disabled={locked} />
    </div>
    <div class="form-row">
      <span class="field-label">{t("主题色")}</span>
      <div class="accent-picker">
        {#each ACCENTS as item}
          <button
            class={`accent-swatch${accent === item.id ? " selected" : ""}`}
            style={`--swatch:${item.color};`}
            title={accentLabel(item.id)}
            aria-label={accentLabel(item.id)}
            onclick={() => (accent = item.id)}
            disabled={locked}
          ></button>
        {/each}
      </div>
    </div>
    <div class="form-actions">
      <button class="btn btn-primary" onclick={save} disabled={saving || locked}>
        {#if saving}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
        {t("保存设置")}
      </button>
    </div>
  </section>

  <section class="panel panel-pad">
    <div class="section-title"><h3>{t("路径")}</h3></div>
    <div class="path-list">
      <div class="path-row">
        <span class="path-label">{t("实例")}</span>
        <span class="path-value" title={detail.paths.root}>{detail.paths.root}</span>
        <button
          class="btn-icon"
          onclick={openRoot}
          title={t("打开实例目录")}
          aria-label={t("打开实例目录")}
        >
          <Icon name="folder" size={15} />
        </button>
      </div>
      <div class="path-row">
        <span class="path-label">{t("存档")}</span>
        <span class="path-value" title={detail.paths.saves}>{detail.paths.saves}</span>
        <button
          class="btn-icon"
          onclick={openSaves}
          title={t("打开存档目录")}
          aria-label={t("打开存档目录")}
        >
          <Icon name="folder" size={15} />
        </button>
      </div>
      <div class="path-row">
        <span class="path-label">{t("日志")}</span>
        <span class="path-value" title={detail.paths.logs}>{detail.paths.logs}</span>
        <button
          class="btn-icon"
          onclick={onOpenLog}
          title={t("查看日志")}
          aria-label={t("查看日志")}
        >
          <Icon name="eye" size={15} />
        </button>
      </div>
    </div>
    <button class="btn btn-sm" style="margin-top:12px;" onclick={onOpenLog}>
      <Icon name="file" size={14} />{t("查看最近启动日志")}
    </button>
  </section>
</div>

<section class="panel panel-pad" style="margin-top:16px;">
  <div class="section-title"><h3>{t("排序快照")}</h3></div>
  <div class="form-row">
    <label class="field-label" for="edit-snapshot-keep">{t("自动快照保留份数")}</label>
    <div style="display:flex; align-items:center; gap:8px; flex-wrap:wrap;">
      <input
        id="edit-snapshot-keep"
        class="input"
        type="number"
        min="1"
        max="500"
        style="max-width:180px;"
        placeholder={t("留空 = 跟随全局设置")}
        bind:value={snapshotKeep}
        disabled={locked}
      />
      <button
        class="btn"
        onclick={() => void saveSnapshotKeep()}
        disabled={savingSnapshotKeep || locked}
      >
        {#if savingSnapshotKeep}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
        {t("保存")}
      </button>
    </div>
    <p class="muted" style="font-size:11.5px; margin-top:6px; line-height:1.6;">
      {t("每次 Mod 顺序或启用状态变化后自动留下的排序快照数量，超出后删除最旧的。留空则使用全局设置；这里的值优先于全局设置。")}
    </p>
  </div>
</section>

<section class="panel panel-pad" style="margin-top:16px;">
  <div class="section-title"><h3>{t("复制实例")}</h3></div>
  <p class="modal-copy">
    {t("把当前实例的 Mod、存档、配置和排序快照复制成一个新实例，新实例的名称会加上「（复制）」后缀。")}
  </p>
  <button
    class="btn"
    onclick={() => (cloneOpen = true)}
    disabled={cloning || locked}
    title={locked ? t("游戏运行中，退出后可修改") : undefined}
  >
    {#if cloning}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
    <Icon name="copy" size={14} />{t("复制这个实例")}
  </button>
</section>

<section class="panel panel-pad" style="margin-top:16px;">
  <div class="section-title"><h3>{t("实例导入导出")}</h3></div>
  <p class="modal-copy">
    {t("导出配置保存 Mod 列表、启用状态、排序、预设与 INI 设置（不含 Mod 文件和存档）；导出全部内容会把实例目录中除存档与存档备份外的文件（含 Mod 文件、配置、覆盖层、工具、快照与日志）打包成 ZIP。导入配置会按 Mod 名称套用到当前实例；导入全部内容会把 ZIP 还原到当前实例并替换其内容，不导入存档。")}
  </p>
  <div class="form-actions config-actions">
    <button
      class="btn"
      onclick={() => void exportConfig()}
      disabled={exporting || exportingAll || importingAll}
    >
      {#if exporting}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
      <Icon name="export" size={14} />{t("导出配置")}
    </button>
    <button
      class="btn"
      onclick={() => void pickImport()}
      disabled={locked || exportingAll || importingAll}
      title={locked ? t("游戏运行中，退出后可修改") : undefined}
    >
      <Icon name="import" size={14} />{t("导入配置")}
    </button>
    <button
      class="btn"
      onclick={() => void exportAll()}
      disabled={exportingAll || locked || importingAll}
      title={locked ? t("游戏运行中，退出后可修改") : undefined}
    >
      {#if exportingAll}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
      <Icon name="export" size={14} />{t("导出全部内容")}
    </button>
    <button
      class="btn"
      onclick={() => void pickPackageImport()}
      disabled={importingAll || exportingAll || locked}
      title={locked ? t("游戏运行中，退出后可修改") : undefined}
    >
      <Icon name="import" size={14} />{t("导入全部内容")}
    </button>
  </div>
  {#if exportingAll}
    <div class="export-progress" aria-label={t("导出进度")}>
      <div class="export-progress-track">
        <span
          class={`export-progress-fill${exportProgress && exportProgress.totalBytes > 0 ? "" : " indeterminate"}`}
          style={exportProgress && exportProgress.totalBytes > 0 ? `width: ${exportPercent}%;` : ""}
        ></span>
      </div>
      <span class="export-progress-copy">
        {#if exportProgress}
          {t("正在打包 {0} / {1} 个文件 · {2} / {3}", [
            exportProgress.doneFiles,
            exportProgress.totalFiles,
            formatBytes(exportProgress.doneBytes),
            formatBytes(exportProgress.totalBytes)
          ])}
        {:else}
          {t("正在统计要导出的文件…")}
        {/if}
      </span>
    </div>
  {/if}
</section>

<div class="danger-zone">
  <h4>{t("危险区域")}</h4>
  <p>
    {t("删除实例会同时删除该实例的 mods、存档、配置、日志与备份。共享游戏本体不会被删除，其他实例也不受影响。")}
  </p>
  <button
    class="btn btn-danger btn-sm"
    onclick={() => (deleteOpen = true)}
    disabled={locked}
    title={locked ? t("游戏运行中，退出后可修改") : undefined}
  >
    <Icon name="trash" size={14} />{t("删除这个实例")}
  </button>
</div>

<Modal
  open={deleteOpen}
  title={t("删除实例")}
  width="470px"
  onClose={() => {
    if (!deleting) deleteOpen = false;
  }}
>
  <div class="modal-icon-badge danger"><Icon name="alert" size={20} /></div>
  <div class="modal-copy">
    {t("确定要永久删除 ")}<strong>{detail.summary.name}</strong>{t(" 吗？")}<br />
    {t("该实例的 Mod、存档、INI、配置与备份都会被删除，且无法撤销。")}
  </div>
  <div class="form-actions" style="margin-top:20px;">
    <button class="btn" onclick={() => (deleteOpen = false)} disabled={deleting}>
      {t("取消")}
    </button>
    <button class="btn btn-danger" onclick={deleteInstance} disabled={deleting || locked}>
      {#if deleting}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
      {t("确认删除")}
    </button>
  </div>
</Modal>

<Modal
  open={cloneOpen}
  title={t("复制实例")}
  width="470px"
  onClose={() => {
    if (!cloning) cloneOpen = false;
  }}
>
  <div class="modal-icon-badge"><Icon name="copy" size={20} /></div>
  <div class="modal-copy">
    {t("确定要复制实例「{0}」吗？", [detail.summary.name])}<br />
    {t("会复制它的 Mod、存档、配置、排序快照、预设与工具，新实例名称带「（复制）」后缀。复制大型实例可能需要一些时间，并占用额外的磁盘空间；共享游戏本体不会被复制。")}
  </div>
  <div class="form-actions" style="margin-top:20px;">
    <button class="btn" onclick={() => (cloneOpen = false)} disabled={cloning}>
      {t("取消")}
    </button>
    <button class="btn btn-primary" onclick={cloneInstance} disabled={cloning || locked}>
      {#if cloning}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
      {t("确认复制")}
    </button>
  </div>
</Modal>

<Modal
  open={importPick !== null}
  title={t("导入实例配置")}
  width="620px"
  onClose={() => {
    if (!importing) importPick = null;
  }}
>
  {#if importPick && importPreview}
    <div class="modal-icon-badge"><Icon name="upload" size={20} /></div>
    <p class="modal-copy">
      {t("将把「{0}」的配置导入到当前实例「{1}」。", [
        importPreview.sourceName || t("未知来源"),
        importPreview.targetName
      ])}
    </p>
    <p class="import-meta">
      {importPreview.appVersion ? `v${importPreview.appVersion} · ` : ""}{formatDateTime(importPreview.exportedAt)}
    </p>
    <div class="import-stats">
      <div class="import-stat"><span>{t("配置中的 Mod")}</span><strong>{importPreview.totalMods}</strong></div>
      <div class="import-stat"><span>{t("匹配的 Mod")}</span><strong>{importPreview.matchedMods}</strong></div>
      <div class="import-stat"><span>{t("未安装的 Mod")}</span><strong>{importPreview.missingMods.length}</strong></div>
      <div class="import-stat"><span>{t("当前实例额外的 Mod")}</span><strong>{importPreview.extraMods}</strong></div>
      <div class="import-stat"><span>{t("启用状态变化")}</span><strong>{importPreview.enabledChanges}</strong></div>
      <div class="import-stat"><span>{t("预设")}</span><strong>{importPreview.presetCount}</strong></div>
    </div>
    {#if importPreview.missingMods.length > 0}
      <div class="import-missing">
        <span class="field-label">{t("以下 Mod 在当前实例中未安装，导入时会跳过：")}</span>
        <div class="import-missing-list" title={importPreview.missingMods.join("\n")}>
          {#each importPreview.missingMods.slice(0, 8) as name}
            <span class="tag">{name}</span>
          {/each}
          {#if importPreview.missingMods.length > 8}
            <span class="tag">{t("等 {0} 个", [importPreview.missingMods.length])}</span>
          {/if}
        </div>
      </div>
    {/if}
    {#each importPreview.warnings as warning}
      <div class="notice-strip warning" style="margin-top:10px;">
        <Icon name="info" size={15} />
        <span>{warning}</span>
      </div>
    {/each}
    {#if importPreview.hasIni}
      <label class="import-ini">
        <input type="checkbox" bind:checked={importIni} disabled={importing} />
        <span>
          <strong>{t("同时导入 INI 设置（{0}）", [importPreview.iniFiles.join("、")])}</strong>
          <small>{t("导入前会把当前 INI 备份到实例的 config/ini-backups/，Skyrim.ini 里的存档路径会自动改回当前实例。")}</small>
        </span>
      </label>
    {:else}
      <p class="muted import-no-ini">{t("这份配置不包含 INI 设置。")}</p>
    {/if}
    <p class="modal-copy" style="margin-top:12px;">
      {t("导入前会自动保存一份排序快照，可在「排序快照」页签里还原。未安装的 Mod 会被跳过，当前实例独有的 Mod 会保留并排在列表末尾。")}
    </p>
    <div class="form-actions" style="margin-top:20px;">
      <button class="btn" onclick={() => (importPick = null)} disabled={importing}>{t("取消")}</button>
      <button class="btn btn-primary" onclick={() => void confirmImport()} disabled={importing || locked}>
        {#if importing}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
        {importing ? t("正在导入…") : t("确认导入")}
      </button>
    </div>
  {/if}
</Modal>

<Modal
  open={packagePick !== null && packagePreview !== null}
  title={t("导入全部内容")}
  width="620px"
  onClose={() => {
    if (!importingAll) packagePick = null;
  }}
>
  {#if packagePick && packagePreview}
    <div class="modal-icon-badge"><Icon name="package" size={20} /></div>
    <p class="modal-copy">
      {t("将把「{0}」的全部内容导入当前实例「{1}」。", [
        packagePreview.sourceName || t("未知来源"),
        packagePreview.targetName
      ])}
    </p>
    <p class="import-meta">
      {packagePreview.appVersion ? `v${packagePreview.appVersion} · ` : ""}{formatDateTime(packagePreview.exportedAt)}
    </p>
    <div class="import-stats">
      <div class="import-stat"><span>{t("Mod 数量")}</span><strong>{packagePreview.modCount}</strong></div>
      <div class="import-stat"><span>{t("文件数量")}</span><strong>{packagePreview.fileCount}</strong></div>
      <div class="import-stat"><span>{t("解压后大小")}</span><strong>{formatBytes(packagePreview.totalBytes)}</strong></div>
    </div>
    {#if packagePreview.folders.length > 0}
      <div class="package-folders">
        <span class="field-label">{t("包含的内容")}</span>
        <div class="package-folder-list">
          {#each packagePreview.folders as folder (folder)}
            <span class="tag">{folder}</span>
          {/each}
        </div>
      </div>
    {/if}
    {#each packagePreview.warnings as warning}
      <div class="notice-strip warning" style="margin-top:10px;">
        <Icon name="info" size={15} />
        <span>{warning}</span>
      </div>
    {/each}
    <div class="notice-strip warning" style="margin-top:12px;">
      <Icon name="info" size={15} />
      <span>{t("导入会替换当前实例的 Mod、配置、覆盖层、工具、预设、排序快照与日志；当前实例的存档、存档备份与游玩统计会保留，且不会影响共享游戏本体。")}</span>
    </div>
    {#if importingAll}
      <div class="export-progress" aria-label={t("导入进度")}>
        <div class="export-progress-track">
          <span
            class={`export-progress-fill${importProgress && importProgress.totalBytes > 0 ? "" : " indeterminate"}`}
            style={importProgress && importProgress.totalBytes > 0 ? `width: ${importPercent}%;` : ""}
          ></span>
        </div>
        <span class="export-progress-copy">
          {#if importProgress}
            {t("正在解压 {0} / {1} 个文件 · {2} / {3}", [
              importProgress.doneFiles,
              importProgress.totalFiles,
              formatBytes(importProgress.doneBytes),
              formatBytes(importProgress.totalBytes)
            ])}
          {:else}
            {t("正在准备导入…")}
          {/if}
        </span>
      </div>
    {/if}
    <div class="form-actions" style="margin-top:20px;">
      <button class="btn" onclick={() => (packagePick = null)} disabled={importingAll}>{t("取消")}</button>
      <button
        class="btn btn-primary"
        onclick={() => void confirmPackageImport()}
        disabled={importingAll || locked}
      >
        {#if importingAll}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
        {importingAll ? t("正在导入…") : t("开始导入")}
      </button>
    </div>
  {/if}
</Modal>

<style>
  .config-actions {
    justify-content: flex-start;
    margin-top: 12px;
  }

  .package-folders {
    margin-top: 12px;
  }

  .package-folder-list {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .export-progress {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: 14px;
  }

  .export-progress-track {
    height: 6px;
    overflow: hidden;
    border-radius: 99px;
    background: rgba(var(--gold-rgb), 0.14);
  }

  .export-progress-fill {
    display: block;
    height: 100%;
    width: 0;
    border-radius: inherit;
    background: linear-gradient(90deg, var(--gold-strong), var(--gold));
    transition: width 0.25s ease;
  }

  .export-progress-fill.indeterminate {
    width: 36% !important;
    animation: export-indeterminate 1.2s ease-in-out infinite;
  }

  @keyframes export-indeterminate {
    0% {
      transform: translateX(-110%);
    }
    100% {
      transform: translateX(310%);
    }
  }

  .export-progress-copy {
    color: var(--muted-2);
    font-size: 10.5px;
    font-variant-numeric: tabular-nums;
  }

  .import-meta {
    margin-top: 4px;
    color: var(--muted-2);
    font-size: 11.5px;
  }

  .import-stats {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(120px, 1fr));
    gap: 8px;
    margin-top: 14px;
  }

  .import-stat {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding: 9px 11px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.025);
  }

  .import-stat span {
    color: var(--muted);
    font-size: 11px;
  }

  .import-stat strong {
    font-size: 17px;
    font-weight: 650;
  }

  .import-missing {
    margin-top: 12px;
  }

  .import-missing-list {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    max-height: 76px;
    overflow: hidden;
  }

  .import-ini {
    display: flex;
    align-items: flex-start;
    gap: 9px;
    margin-top: 12px;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.025);
    cursor: pointer;
  }

  .import-ini input {
    margin-top: 2px;
    accent-color: var(--gold);
  }

  .import-ini strong {
    display: block;
    font-size: 12.5px;
    font-weight: 600;
  }

  .import-ini small {
    display: block;
    margin-top: 3px;
    color: var(--muted);
    font-size: 11.5px;
    line-height: 1.6;
  }

  .import-no-ini {
    margin-top: 12px;
    font-size: 12px;
  }
</style>
