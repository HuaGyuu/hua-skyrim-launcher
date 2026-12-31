<script lang="ts">
  import type {
    BackupEntry,
    InstanceDetail,
    InstanceSummary,
    SaveBackupSettings,
    SaveEntry
  } from "../types";
  import { ACCENTS } from "../types";
  import { api, errorText } from "../api";
  import { formatBytes, formatDateTime } from "../format";
  import { t } from "../i18n.svelte";
  import { toast } from "../toast.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  type Props = {
    detail: InstanceDetail;
    instances: InstanceSummary[];
    onUpdate: (detail: InstanceDetail) => void;
    onOpenSave: (save: SaveEntry) => void;
    locked: boolean;
  };
  let { detail, instances, onUpdate, onOpenSave, locked }: Props = $props();

  const DEFAULT_SETTINGS: SaveBackupSettings = {
    autoEnabled: false,
    beforeLaunch: true,
    duringGame: false,
    onExit: false,
    intervalMinutes: 30,
    keepAuto: 12
  };

  let backingUp = $state(false);
  let importOpen = $state(false);
  let importing = $state(false);
  let importSourceId = $state<string | null>(null);
  let importError = $state("");

  let deleteTarget = $state<SaveEntry | null>(null);
  let deleting = $state(false);
  let deleteError = $state("");

  let deleteAllOpen = $state(false);
  let deletingAll = $state(false);
  let deleteAllError = $state("");

  let renameTarget = $state<BackupEntry | null>(null);
  let renameDraft = $state("");
  let renaming = $state(false);
  let renameError = $state("");

  let restoreTarget = $state<BackupEntry | null>(null);
  let restoring = $state(false);
  let restoreError = $state("");

  let backupDeleteTarget = $state<BackupEntry | null>(null);
  let deletingBackup = $state(false);
  let backupDeleteError = $state("");

  let settings = $state<SaveBackupSettings>({ ...DEFAULT_SETTINGS });
  let settingsSaving = $state(false);
  let settingsInstanceId = "";

  let savesExpanded = $state(false);
  let saveGridEl = $state<HTMLDivElement | null>(null);
  let saveGridColumns = $state(4);
  let savesInstanceId = "";

  $effect(() => {
    const id = detail.summary.id;
    if (id !== settingsInstanceId) {
      settingsInstanceId = id;
      settings = { ...DEFAULT_SETTINGS, ...detail.saveBackup };
    }
  });

  // Collapse back to the first two rows whenever the visible instance changes.
  $effect(() => {
    const id = detail.summary.id;
    if (id !== savesInstanceId) {
      savesInstanceId = id;
      savesExpanded = false;
    }
  });

  // The grid uses `auto-fill`, so the column count depends on the window width;
  // observe it to know exactly how many cards make up two full rows.
  $effect(() => {
    const el = saveGridEl;
    if (!el) return;
    const measure = () => {
      const columns = getComputedStyle(el)
        .gridTemplateColumns.split(" ")
        .filter((track) => track && track !== "none").length;
      if (columns > 0) saveGridColumns = columns;
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  });

  const collapsedSaveCount = $derived(saveGridColumns * 2);
  const savesOverflow = $derived(detail.saves.length > collapsedSaveCount);
  const visibleSaves = $derived(
    savesExpanded ? detail.saves : detail.saves.slice(0, collapsedSaveCount)
  );

  // Covers are extracted from each .ess header on demand and cached per file
  // version, so a replaced or re-saved file gets a fresh cover.
  const coverRequests = new Set<string>();
  let saveCovers = $state<Record<string, string | null>>({});

  function coverKey(id: string, save: SaveEntry): string {
    return `${id}\u0000${save.fileName}:${save.modifiedAt}:${save.sizeBytes}`;
  }

  function coverFor(save: SaveEntry): string | null {
    return saveCovers[coverKey(detail.summary.id, save)] ?? null;
  }

  $effect(() => {
    const id = detail.summary.id;
    for (const save of detail.saves) {
      const key = coverKey(id, save);
      if (key in saveCovers || coverRequests.has(key)) continue;
      coverRequests.add(key);
      void api
        .readSaveCover(id, save.fileName)
        .then((url) => {
          saveCovers = { ...saveCovers, [key]: url };
        })
        .catch(() => {
          saveCovers = { ...saveCovers, [key]: null };
        })
        .finally(() => {
          coverRequests.delete(key);
        });
    }
  });

  const otherInstances = $derived(instances.filter((item) => item.id !== detail.summary.id));
  const accentColor = (accent: string) =>
    ACCENTS.find((item) => item.id === accent)?.color ?? "#2f7ff0";
  const deleteHint = $derived(
    locked ? t("游戏运行中，停止后才能删除存档。") : t("删除这个存档")
  );
  const restoreHint = $derived(
    locked ? t("游戏运行中，停止后才能恢复备份。") : t("恢复备份")
  );

  function clamp(value: number, min: number, max: number): number {
    if (!Number.isFinite(value)) return min;
    return Math.min(max, Math.max(min, Math.round(value)));
  }

  function backupName(backup: BackupEntry): string {
    if (backup.name) return backup.name;
    return backup.kind === "auto"
      ? t("自动备份 {0}", [formatDateTime(backup.createdAt)])
      : t("手动备份 {0}", [formatDateTime(backup.createdAt)]);
  }

  function backupKindLabel(backup: BackupEntry): string {
    return backup.kind === "auto" ? t("自动备份") : t("手动备份");
  }

  async function backup() {
    backingUp = true;
    try {
      const updated = await api.backupSaves(detail.summary.id);
      onUpdate(updated);
      toast.success(t("已备份当前实例的存档"));
    } catch (error) {
      toast.error(errorText(error), t("备份失败"));
    } finally {
      backingUp = false;
    }
  }

  async function openSaves() {
    try {
      await api.openSavesFolder(detail.summary.id);
    } catch (error) {
      toast.error(errorText(error));
    }
  }

  async function saveSettings() {
    if (locked || settingsSaving) return;
    settingsSaving = true;
    try {
      const updated = await api.updateSaveBackupSettings(detail.summary.id, {
        ...settings,
        intervalMinutes: clamp(settings.intervalMinutes, 5, 720),
        keepAuto: clamp(settings.keepAuto, 1, 100)
      });
      settings = { ...DEFAULT_SETTINGS, ...updated.saveBackup };
      onUpdate(updated);
      toast.success(t("自动备份设置已保存"));
    } catch (error) {
      toast.error(errorText(error), t("保存自动备份设置失败"));
    } finally {
      settingsSaving = false;
    }
  }

  function openImport() {
    if (locked) return;
    importSourceId = null;
    importError = "";
    importOpen = true;
  }

  async function confirmImport() {
    if (locked || !importSourceId || importing) return;
    importing = true;
    importError = "";
    try {
      const result = await api.importSaves(detail.summary.id, importSourceId);
      onUpdate(result.detail);
      importOpen = false;
      if (result.imported > 0) {
        toast.success(
          result.skipped > 0
            ? t("已导入 {0} 个存档，跳过 {1} 个同名文件", [result.imported, result.skipped])
            : t("已导入 {0} 个存档", [result.imported]),
          t("导入完成")
        );
      } else if (result.skipped > 0) {
        toast.info(
          t("没有可导入的新存档，已跳过 {0} 个同名文件", [result.skipped]),
          t("导入完成")
        );
      } else {
        toast.info(t("来源实例没有可导入的存档"), t("导入完成"));
      }
    } catch (error) {
      importError = errorText(error);
      toast.error(importError, t("导入存档失败"));
    } finally {
      importing = false;
    }
  }

  function openDelete(save: SaveEntry) {
    if (locked) return;
    deleteTarget = save;
    deleteError = "";
  }

  function closeDelete() {
    if (deleting) return;
    deleteTarget = null;
    deleteError = "";
  }

  async function confirmDelete() {
    if (locked || !deleteTarget || deleting) return;
    deleting = true;
    deleteError = "";
    try {
      const updated = await api.deleteSave(detail.summary.id, deleteTarget.fileName);
      onUpdate(updated);
      toast.success(t("存档已删除"));
      deleteTarget = null;
    } catch (error) {
      deleteError = errorText(error);
      toast.error(deleteError, t("删除存档失败"));
    } finally {
      deleting = false;
    }
  }

  function openDeleteAll() {
    if (locked || detail.saves.length === 0) return;
    deleteAllError = "";
    deleteAllOpen = true;
  }

  function closeDeleteAll() {
    if (deletingAll) return;
    deleteAllOpen = false;
    deleteAllError = "";
  }

  async function confirmDeleteAll() {
    if (locked || deletingAll || detail.saves.length === 0) return;
    deletingAll = true;
    deleteAllError = "";
    try {
      const updated = await api.deleteAllSaves(detail.summary.id);
      onUpdate(updated);
      deleteAllOpen = false;
      toast.success(t("全部存档已删除"));
    } catch (error) {
      deleteAllError = errorText(error);
      toast.error(deleteAllError, t("删除全部存档失败"));
    } finally {
      deletingAll = false;
    }
  }

  function openRename(backup: BackupEntry) {
    if (locked) return;
    renameTarget = backup;
    renameDraft = backup.name;
    renameError = "";
  }

  function closeRename() {
    if (renaming) return;
    renameTarget = null;
    renameError = "";
  }

  async function confirmRename() {
    if (locked || !renameTarget || renaming) return;
    renaming = true;
    renameError = "";
    try {
      const updated = await api.renameBackup(
        detail.summary.id,
        renameTarget.id,
        renameDraft.trim()
      );
      onUpdate(updated);
      renameTarget = null;
      toast.success(t("备份已重命名"));
    } catch (error) {
      renameError = errorText(error);
      toast.error(renameError, t("重命名失败"));
    } finally {
      renaming = false;
    }
  }

  function openRestore(backup: BackupEntry) {
    if (locked) return;
    restoreTarget = backup;
    restoreError = "";
  }

  function closeRestore() {
    if (restoring) return;
    restoreTarget = null;
    restoreError = "";
  }

  async function confirmRestore() {
    if (locked || !restoreTarget || restoring) return;
    restoring = true;
    restoreError = "";
    try {
      const updated = await api.restoreBackup(detail.summary.id, restoreTarget.id);
      onUpdate(updated);
      restoreTarget = null;
      toast.success(t("备份已恢复"));
    } catch (error) {
      restoreError = errorText(error);
      toast.error(restoreError, t("恢复备份失败"));
    } finally {
      restoring = false;
    }
  }

  function openBackupDelete(backup: BackupEntry) {
    if (locked) return;
    backupDeleteTarget = backup;
    backupDeleteError = "";
  }

  function closeBackupDelete() {
    if (deletingBackup) return;
    backupDeleteTarget = null;
    backupDeleteError = "";
  }

  async function confirmBackupDelete() {
    if (locked || !backupDeleteTarget || deletingBackup) return;
    deletingBackup = true;
    backupDeleteError = "";
    try {
      const updated = await api.deleteBackup(detail.summary.id, backupDeleteTarget.id);
      onUpdate(updated);
      backupDeleteTarget = null;
      toast.success(t("备份已删除"));
    } catch (error) {
      backupDeleteError = errorText(error);
      toast.error(backupDeleteError, t("删除备份失败"));
    } finally {
      deletingBackup = false;
    }
  }
</script>

<div class="mods-toolbar">
  <div class="toolbar-copy">
    <h3>{t("存档")}</h3>
    <p>{t("存档与 INI 一样按实例隔离；这里的备份只属于当前实例，可在下方开启自动备份。")}</p>
  </div>
  <div class="toolbar-actions">
    <button class="btn" onclick={openSaves}>
      <Icon name="folder" size={15} />{t("打开存档目录")}
    </button>
    <button
      class="btn"
      onclick={openImport}
      disabled={locked}
      title={locked ? t("游戏运行中，退出后可修改") : undefined}
    >
      <Icon name="copy" size={15} />{t("从其他实例导入")}
    </button>
    <button class="btn btn-primary" onclick={backup} disabled={backingUp || detail.saves.length === 0}>
      {#if backingUp}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
      <Icon name="upload" size={15} />{t("立即备份")}
    </button>
    <button
      class="btn btn-danger"
      onclick={openDeleteAll}
      disabled={locked || detail.saves.length === 0}
      title={locked ? t("游戏运行中，停止后才能删除存档。") : t("删除全部存档")}
    >
      <Icon name="trash" size={15} />{t("删除全部存档")}
    </button>
  </div>
</div>

{#if detail.summary.saveMode === "mirror"}
  <div class="notice-strip warning" style="margin-bottom:14px;">
    <Icon name="alert" size={16} />
    <span>{t("这是 Steam 云同步实例：启动前从 Steam 云存档拉取，退出后把新存档写回；在实例中删除存档不会删除云存档，下次启动会重新拉回。")}</span>
  </div>
{/if}

{#if detail.saves.length === 0}
  <div class="empty-state">
    <div class="empty-icon"><Icon name="save" size={23} /></div>
    <h3>{t("这个实例还没有存档")}</h3>
    <p>
      {detail.summary.saveMode === "mirror"
        ? t("已启用 Steam 云同步：启动前会拉取 Steam 云存档，退出后会把新存档写回 Steam 云存档目录。第一次通过 SKSE 启动并保存游戏后，存档会出现在这里。")
        : detail.summary.steamSaves
          ? t("创建时选择了沿用 Steam 云存档，但本机没有找到可复制的 Steam 存档。第一次通过 SKSE 启动并保存游戏后，存档会出现在这里；之后可以在下方开启自动备份。")
          : t("第一次通过 SKSE 启动并保存游戏后，存档会出现在这里；之后可以在下方开启自动备份。")}
    </p>
  </div>
{:else}
  <div class="save-grid" bind:this={saveGridEl}>
    {#each visibleSaves as save (save.fileName)}
      <div class="save-card">
        <button
          class="save-open"
          type="button"
          aria-label={`${t("存档详情")} · ${save.fileName}`}
          onclick={() => onOpenSave(save)}
        >
          <div class="save-icon">
            {#if coverFor(save)}
              <img class="save-cover" src={coverFor(save)} alt="" />
            {:else}
              <Icon name="save" size={20} />
            {/if}
          </div>
          <div class="save-copy">
            <div class="save-name" title={save.fileName}>{save.fileName}</div>
            <div class="save-meta">
              <span>{formatDateTime(save.modifiedAt)}</span>
              <span>·</span>
              <span>{formatBytes(save.sizeBytes)}</span>
              {#if save.hasCoSave}<span class="tag success">.skse</span>{/if}
            </div>
          </div>
        </button>
        <button
          class="btn-icon save-delete"
          title={deleteHint}
          aria-label={deleteHint}
          onclick={() => openDelete(save)}
          disabled={locked}
        >
          <Icon name="trash" size={15} />
        </button>
      </div>
    {/each}
  </div>
  {#if savesOverflow}
    <div class="save-grid-footer">
      <button
        class="btn"
        onclick={() => (savesExpanded = !savesExpanded)}
        aria-expanded={savesExpanded}
      >
        <Icon name={savesExpanded ? "chevronUp" : "chevronDown"} size={15} />
        {savesExpanded ? t("收起") : t("展开全部（{0}）", [detail.saves.length])}
      </button>
    </div>
  {/if}
{/if}

<div class="panel panel-pad backup-settings">
  <div class="section-title">
    <h3>{t("自动备份")}</h3>
    <label class="switch" title={t("自动备份")}>
      <input
        type="checkbox"
        checked={settings.autoEnabled}
        disabled={locked}
        onchange={(event) => (settings.autoEnabled = (event.currentTarget as HTMLInputElement).checked)}
      />
      <span class="switch-track"></span>
    </label>
  </div>
  <p class="modal-copy">{t("按你选择的时机自动备份当前实例的存档；开启后，删除或导入存档前也会先自动备份一次。关闭后仍可手动备份。")}</p>

  <div class={`backup-options${settings.autoEnabled ? "" : " disabled"}`}>
    <div class="backup-option">
      <label class="backup-check">
        <input type="checkbox" bind:checked={settings.beforeLaunch} disabled={locked || !settings.autoEnabled} />
        <span>{t("启动游戏前")}</span>
      </label>
    </div>
    <div class="backup-option">
      <label class="backup-check">
        <input type="checkbox" bind:checked={settings.duringGame} disabled={locked || !settings.autoEnabled} />
        <span>{t("游戏运行中定时备份")}</span>
      </label>
      <div class="backup-number">
        <span class="field-label">{t("间隔（分钟）")}</span>
        <input
          class="input backup-input"
          type="number"
          min="5"
          max="720"
          step="5"
          bind:value={settings.intervalMinutes}
          disabled={locked || !settings.autoEnabled || !settings.duringGame}
        />
      </div>
    </div>
    <div class="backup-option">
      <label class="backup-check">
        <input type="checkbox" bind:checked={settings.onExit} disabled={locked || !settings.autoEnabled} />
        <span>{t("退出游戏后")}</span>
      </label>
    </div>
    <div class="backup-option">
      <div class="backup-number">
        <span class="field-label">{t("保留最近的自动备份数量（1–100）")}</span>
        <input
          class="input backup-input"
          type="number"
          min="1"
          max="100"
          step="1"
          bind:value={settings.keepAuto}
          disabled={locked || !settings.autoEnabled}
        />
      </div>
    </div>
  </div>

  <div class="form-actions">
    <button class="btn btn-primary btn-sm" onclick={saveSettings} disabled={settingsSaving || locked}>
      {#if settingsSaving}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
      {t("保存设置")}
    </button>
  </div>
</div>

<div class="panel panel-pad" style="margin-top:16px;">
  <div class="section-title">
    <h3>{t("备份")}</h3>
    <span class="muted">{t("{0} 个备份", [detail.backups.length])}</span>
  </div>
  {#if detail.backups.length === 0}
    <p class="modal-copy">{t("还没有备份。点“立即备份”或开启自动备份即可生成。")}</p>
  {:else}
    <div class="backup-list backup-scroll">
      {#each detail.backups as backup (backup.id)}
        <div class="backup-row">
          <span class="backup-orb">
            <Icon name={backup.kind === "auto" ? "clock" : "upload"} size={14} />
          </span>
          <div class="backup-copy">
            <strong title={backupName(backup)}>{backupName(backup)}</strong>
            <span>
              {t("{0} · {1} · {2} 个文件 · {3}", [
                backupKindLabel(backup),
                formatDateTime(backup.createdAt),
                backup.fileCount,
                formatBytes(backup.sizeBytes)
              ])}
            </span>
          </div>
          <div class="backup-actions">
            <button
              class="btn-icon"
              title={t("重命名备份")}
              aria-label={t("重命名备份")}
              onclick={() => openRename(backup)}
              disabled={locked}
            >
              <Icon name="edit" size={15} />
            </button>
            <button
              class="btn-icon"
              title={restoreHint}
              aria-label={restoreHint}
              onclick={() => openRestore(backup)}
              disabled={locked}
            >
              <Icon name="refresh" size={15} />
            </button>
            <button
              class="btn-icon danger"
              title={t("删除备份")}
              aria-label={t("删除备份")}
              onclick={() => openBackupDelete(backup)}
              disabled={locked}
            >
              <Icon name="trash" size={15} />
            </button>
          </div>
        </div>
      {/each}
    </div>
  {/if}
</div>

<Modal
  open={importOpen}
  title={t("从其他实例导入存档")}
  subtitle={t("把另一个实例的存档复制到当前实例；同名文件不会覆盖。")}
  width="540px"
  onClose={() => {
    if (!importing) importOpen = false;
  }}
>
  <div class="notice-strip" style="margin-bottom:14px;">
    <Icon name="info" size={16} />
    <span>
      {detail.saveBackup.autoEnabled
        ? t("同名的 .ess 文件会被跳过，不会覆盖；已开启自动备份：导入前会先自动备份当前存档。")
        : t("同名的 .ess 文件会被跳过，不会覆盖；当前未开启自动备份：导入前不会自动备份当前存档。")}
    </span>
  </div>

  {#if otherInstances.length === 0}
    <div class="import-empty">
      <div class="import-empty-icon"><Icon name="save" size={22} /></div>
      <strong>{t("暂无可导入的其他实例")}</strong>
      <span>{t("先在主页创建另一个实例并产生存档，再回到这里导入。")}</span>
    </div>
  {:else}
    <div class="import-list" role="radiogroup" aria-label={t("选择来源实例")}>
      {#each otherInstances as item (item.id)}
        <button
          type="button"
          class={`import-item${importSourceId === item.id ? " selected" : ""}`}
          role="radio"
          aria-checked={importSourceId === item.id}
          onclick={() => {
            importSourceId = item.id;
            importError = "";
          }}
        >
          <span class="import-dot" style={`--dot:${accentColor(String(item.accent))};`}></span>
          <span class="import-copy">
            <strong>{item.name}</strong>
            <span>
              {t("{0} Mod · {1} 存档 · {2}", [
                item.modCount,
                item.saveCount,
                item.saveMode === "mirror" ? t("Steam 云同步") : item.steamSaves ? t("Steam 存档") : t("新存档")
              ])}
            </span>
          </span>
          <span class={`import-radio${importSourceId === item.id ? " on" : ""}`}></span>
        </button>
      {/each}
    </div>
  {/if}

  {#if importError}
    <div class="notice-strip danger" style="margin:12px 0 0;">
      <Icon name="alert" size={16} />
      <span>{importError}</span>
    </div>
  {/if}

  <div class="form-actions" style="margin-top:16px;">
    <button class="btn" onclick={() => (importOpen = false)} disabled={importing}>{t("取消")}</button>
    {#if otherInstances.length > 0}
<button class="btn btn-primary" onclick={confirmImport} disabled={importing || !importSourceId || locked}>
        {#if importing}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
        {t("导入存档")}
      </button>
    {/if}
  </div>
</Modal>

<Modal
  open={deleteTarget !== null}
  title={t("删除存档")}
  subtitle={deleteTarget?.fileName ?? ""}
  width="480px"
  onClose={closeDelete}
>
  <div class="modal-icon-badge danger"><Icon name="trash" size={19} /></div>
  <div class="modal-copy">
    {t("将删除存档 ")}<strong>{deleteTarget?.fileName ?? ""}</strong>{t("（同时删除同名 .skse 共存档）。")}
  </div>
  <ul class="delete-notes">
    <li>
      {detail.saveBackup.autoEnabled
        ? t("已开启自动备份：删除前会先自动备份一次当前存档。")
        : t("当前未开启自动备份：删除不会自动创建备份，请先手动备份需要保留的进度。")}
    </li>
    <li>{t("删除后该存档会立即从列表中消失，且无法撤销。")}</li>
  </ul>
  {#if detail.summary.saveMode === "mirror"}
    <div class="notice-strip warning" style="margin-top:12px;">
      <Icon name="alert" size={16} />
      <span>{t("这是 Steam 云同步实例：此操作只删除本实例的存档，不会删除 Steam 云存档；下次启动会从 Steam 云存档重新拉回。要彻底删除，请在 Steam 云端删除。")}</span>
    </div>
  {/if}
  {#if deleteError}
    <div class="notice-strip danger" style="margin-top:12px;">
      <Icon name="alert" size={16} />
      <span>{deleteError}</span>
    </div>
  {/if}
  <div class="form-actions" style="margin-top:20px;">
    <button class="btn" onclick={closeDelete} disabled={deleting}>{t("取消")}</button>
<button class="btn btn-danger" onclick={confirmDelete} disabled={deleting || locked}>
      {#if deleting}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
      {t("删除存档")}
    </button>
  </div>
</Modal>

<Modal
  open={deleteAllOpen}
  title={t("删除全部存档")}
  width="500px"
  onClose={closeDeleteAll}
>
  <div class="modal-icon-badge danger"><Icon name="trash" size={19} /></div>
  <div class="modal-copy">
    {t("将删除当前实例的 {0} 个存档（同时删除同名的 .skse 共存档）。", [detail.saves.length])}
  </div>
  <ul class="delete-notes">
    <li>{t("只删除当前存档，不会删除“备份”列表中的任何备份。")}</li>
    <li>
      {detail.saveBackup.autoEnabled
        ? t("已开启自动备份：删除前会先自动备份一次当前存档。")
        : t("当前未开启自动备份：删除不会自动创建备份，请先手动备份需要保留的进度。")}
    </li>
    <li>{t("删除后无法撤销。")}</li>
  </ul>
  {#if detail.summary.saveMode === "mirror"}
    <div class="notice-strip warning" style="margin-top:12px;">
      <Icon name="alert" size={16} />
      <span>{t("这是 Steam 云同步实例：此操作只删除本实例的存档，不会删除 Steam 云存档；下次启动会从 Steam 云存档重新拉回。要彻底删除，请在 Steam 云端删除。")}</span>
    </div>
  {/if}
  {#if deleteAllError}
    <div class="notice-strip danger" style="margin-top:12px;">
      <Icon name="alert" size={16} />
      <span>{deleteAllError}</span>
    </div>
  {/if}
  <div class="form-actions" style="margin-top:20px;">
    <button class="btn" onclick={closeDeleteAll} disabled={deletingAll}>{t("取消")}</button>
<button class="btn btn-danger" onclick={confirmDeleteAll} disabled={deletingAll || locked}>
      {#if deletingAll}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
      {t("删除全部存档")}
    </button>
  </div>
</Modal>

<Modal
  open={renameTarget !== null}
  title={t("重命名备份")}
  subtitle={renameTarget ? backupName(renameTarget) : ""}
  width="480px"
  onClose={closeRename}
>
  <div class="form-row">
    <label class="field-label" for="backup-name">{t("备份名称")}</label>
    <input id="backup-name" class="input" bind:value={renameDraft} maxlength="60" />
  </div>
  <p class="modal-copy" style="margin-top:10px;">{t("留空则使用默认名称。")}</p>
  {#if renameError}
    <div class="notice-strip danger" style="margin-top:12px;">
      <Icon name="alert" size={16} />
      <span>{renameError}</span>
    </div>
  {/if}
  <div class="form-actions" style="margin-top:20px;">
    <button class="btn" onclick={closeRename} disabled={renaming}>{t("取消")}</button>
<button class="btn btn-primary" onclick={confirmRename} disabled={renaming || locked}>
      {#if renaming}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
      {t("保存")}
    </button>
  </div>
</Modal>

<Modal
  open={restoreTarget !== null}
  title={t("恢复备份")}
  subtitle={restoreTarget ? backupName(restoreTarget) : ""}
  width="510px"
  onClose={closeRestore}
>
  <div class="modal-icon-badge danger"><Icon name="refresh" size={19} /></div>
  <div class="modal-copy">
    {t("将用该备份替换当前实例的全部存档；当前存档中不在该备份里的内容会被移除，且不可撤销。恢复前不会自动备份当前存档。")}
  </div>
  {#if restoreError}
    <div class="notice-strip danger" style="margin-top:12px;">
      <Icon name="alert" size={16} />
      <span>{restoreError}</span>
    </div>
  {/if}
  <div class="form-actions" style="margin-top:20px;">
    <button class="btn" onclick={closeRestore} disabled={restoring}>{t("取消")}</button>
<button class="btn btn-danger" onclick={confirmRestore} disabled={restoring || locked}>
      {#if restoring}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
      {t("恢复备份")}
    </button>
  </div>
</Modal>

<Modal
  open={backupDeleteTarget !== null}
  title={t("删除备份")}
  subtitle={backupDeleteTarget ? backupName(backupDeleteTarget) : ""}
  width="470px"
  onClose={closeBackupDelete}
>
  <div class="modal-icon-badge danger"><Icon name="trash" size={19} /></div>
  <div class="modal-copy">{t("只删除这个备份文件，不会影响当前存档，也无法撤销。")}</div>
  {#if backupDeleteError}
    <div class="notice-strip danger" style="margin-top:12px;">
      <Icon name="alert" size={16} />
      <span>{backupDeleteError}</span>
    </div>
  {/if}
  <div class="form-actions" style="margin-top:20px;">
    <button class="btn" onclick={closeBackupDelete} disabled={deletingBackup}>{t("取消")}</button>
<button class="btn btn-danger" onclick={confirmBackupDelete} disabled={deletingBackup || locked}>
      {#if deletingBackup}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
      {t("确认删除")}
    </button>
  </div>
</Modal>

<style>
  .save-delete {
    flex: 0 0 auto;
    margin-left: auto;
    color: var(--muted-2);
  }

  .save-delete:hover:not(:disabled) {
    color: var(--danger);
  }

  .save-delete:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }

  .backup-settings {
    margin-top: 16px;
  }

  .backup-options {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 12px 0 14px;
    transition: opacity 0.18s ease;
  }

  .backup-options.disabled {
    opacity: 0.55;
  }

  .backup-option {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 8px 11px;
    border: 1px solid var(--border);
    border-radius: 11px;
    background: var(--surface-soft);
  }

  .backup-check {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: var(--text);
    font-size: 12.5px;
    cursor: pointer;
  }

  .backup-check input[type="checkbox"] {
    width: 15px;
    height: 15px;
    accent-color: var(--gold);
    cursor: pointer;
  }

  .backup-number {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }

  .backup-number .field-label {
    margin-bottom: 0;
    white-space: nowrap;
  }

  .backup-input {
    width: 92px;
  }

  .backup-scroll {
    max-height: 320px;
    overflow-y: auto;
    padding-right: 4px;
  }

  .backup-orb {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    flex: 0 0 auto;
    border-radius: 9px;
    background: var(--surface-soft);
    color: var(--muted);
  }

  .backup-actions {
    display: flex;
    flex: 0 0 auto;
    align-items: center;
    gap: 2px;
  }

  .backup-actions .btn-icon {
    color: var(--muted-2);
  }

  .backup-actions .btn-icon:hover:not(:disabled) {
    color: var(--text);
  }

  .backup-actions .btn-icon.danger:hover:not(:disabled) {
    color: var(--danger);
  }

  .backup-actions .btn-icon:disabled {
    opacity: 0.35;
    cursor: not-allowed;
  }

  .delete-notes {
    margin: 10px 0 0;
    padding-left: 18px;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.65;
  }

  .import-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-height: 300px;
    overflow-y: auto;
  }

  .import-item {
    display: flex;
    align-items: center;
    gap: 11px;
    width: 100%;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: 12px;
    background: var(--surface-soft);
    color: var(--muted);
    text-align: left;
    transition:
      border-color 0.18s ease,
      background 0.18s ease,
      color 0.18s ease,
      transform 0.18s var(--ease-out);
  }

  .import-item:hover {
    border-color: var(--border-strong);
    color: var(--text);
    transform: translateY(-1px);
  }

  .import-item.selected {
    border-color: rgba(var(--gold-rgb), 0.5);
    background: rgba(var(--gold-rgb), 0.08);
    color: var(--text);
    box-shadow: inset 0 0 0 1px rgba(var(--gold-rgb), 0.14);
  }

  .import-dot {
    width: 30px;
    height: 30px;
    flex: 0 0 auto;
    border-radius: 50%;
    background:
      radial-gradient(circle at 35% 30%, rgba(255, 255, 255, 0.55), transparent 45%),
      var(--dot);
    box-shadow: 0 0 0 3px var(--surface-soft);
  }

  .import-copy {
    flex: 1;
    min-width: 0;
  }

  .import-copy strong {
    display: block;
    overflow: hidden;
    font-size: 12.5px;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .import-copy span {
    display: block;
    margin-top: 2px;
    color: var(--muted-2);
    font-size: 11px;
  }

  .import-radio {
    width: 16px;
    height: 16px;
    flex: 0 0 auto;
    border: 1.5px solid var(--border-strong);
    border-radius: 50%;
    transition: border-color 0.18s ease, box-shadow 0.18s ease, background 0.18s ease;
  }

  .import-radio.on {
    border-color: var(--gold);
    background: var(--gold);
    box-shadow: inset 0 0 0 3.5px var(--surface-solid);
  }

  .import-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 7px;
    padding: 26px 18px;
    border: 1px dashed var(--border-strong);
    border-radius: 13px;
    text-align: center;
  }

  .import-empty-icon {
    display: grid;
    place-items: center;
    width: 46px;
    height: 46px;
    border-radius: 14px;
    color: var(--gold);
    background: rgba(var(--gold-rgb), 0.09);
    border: 1px solid rgba(var(--gold-rgb), 0.16);
  }

  .import-empty strong {
    font-size: 13px;
    font-weight: 600;
  }

  .import-empty span {
    max-width: 340px;
    color: var(--muted);
    font-size: 11.5px;
    line-height: 1.6;
  }
</style>
