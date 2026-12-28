<script lang="ts">
  import type { InstanceDetail, InstanceSummary, SaveEntry } from "../types";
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
    running: boolean;
  };
  let { detail, instances, onUpdate, running }: Props = $props();
  let backingUp = $state(false);
  let importOpen = $state(false);
  let importing = $state(false);
  let importSourceId = $state<string | null>(null);
  let importError = $state("");
  let deleteTarget = $state<SaveEntry | null>(null);
  let deleting = $state(false);
  let deleteError = $state("");

  const otherInstances = $derived(instances.filter((item) => item.id !== detail.summary.id));
  const accentColor = (accent: string) =>
    ACCENTS.find((item) => item.id === accent)?.color ?? "#2f7ff0";
  const deleteHint = $derived(
    running
      ? t(
          "游戏运行中，停止后才能删除存档。",
          "The game is running. Stop it before deleting saves."
        )
      : t("删除这个存档", "Delete this save")
  );

  async function backup() {
    backingUp = true;
    try {
      const updated = await api.backupSaves(detail.summary.id);
      onUpdate(updated);
      toast.success(t("已备份当前实例的存档", "Saves in this instance have been backed up"));
    } catch (error) {
      toast.error(errorText(error), t("备份失败", "Backup failed"));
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

  function openImport() {
    importSourceId = null;
    importError = "";
    importOpen = true;
  }

  async function confirmImport() {
    if (!importSourceId || importing) return;
    importing = true;
    importError = "";
    try {
      const result = await api.importSaves(detail.summary.id, importSourceId);
      onUpdate(result.detail);
      importOpen = false;
      if (result.imported > 0) {
        toast.success(
          t(
            `已导入 ${result.imported} 个存档${result.skipped > 0 ? `，跳过 ${result.skipped} 个同名文件` : ""}`,
            `Imported ${result.imported} save(s)${result.skipped > 0 ? `, skipped ${result.skipped} file(s) with the same name` : ""}`
          ),
          t("导入完成", "Import complete")
        );
      } else if (result.skipped > 0) {
        toast.info(
          t(
            `没有可导入的新存档，已跳过 ${result.skipped} 个同名文件`,
            `No new saves to import; skipped ${result.skipped} file(s) with the same name`
          ),
          t("导入完成", "Import complete")
        );
      } else {
        toast.info(
          t("来源实例没有可导入的存档", "The source instance has no saves to import"),
          t("导入完成", "Import complete")
        );
      }
    } catch (error) {
      importError = errorText(error);
      toast.error(importError, t("导入存档失败", "Failed to import saves"));
    } finally {
      importing = false;
    }
  }

  function openDelete(save: SaveEntry) {
    if (running) return;
    deleteTarget = save;
    deleteError = "";
  }

  function closeDelete() {
    if (deleting) return;
    deleteTarget = null;
    deleteError = "";
  }

  async function confirmDelete() {
    if (!deleteTarget || deleting) return;
    deleting = true;
    deleteError = "";
    try {
      const updated = await api.deleteSave(detail.summary.id, deleteTarget.fileName);
      onUpdate(updated);
      toast.success(t("存档已删除", "Save deleted"));
      deleteTarget = null;
    } catch (error) {
      deleteError = errorText(error);
      toast.error(deleteError, t("删除存档失败", "Failed to delete save"));
    } finally {
      deleting = false;
    }
  }
</script>

<div class="mods-toolbar">
  <div class="toolbar-copy">
    <h3>{t("存档", "Saves")}</h3>
    <p>{t("存档与 INI 一样按实例隔离；每次启动前会自动备份已有存档。", "Saves are isolated per instance just like INI files; existing saves are backed up automatically before each launch.")}</p>
  </div>
  <div class="toolbar-actions">
    <button class="btn" onclick={openSaves}>
      <Icon name="folder" size={15} />{t("打开存档目录", "Open saves folder")}
    </button>
    <button class="btn" onclick={openImport}>
      <Icon name="copy" size={15} />{t("从其他实例导入", "Import from another instance")}
    </button>
    <button class="btn btn-primary" onclick={backup} disabled={backingUp || detail.saves.length === 0}>
      {#if backingUp}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
      <Icon name="upload" size={15} />{t("立即备份", "Back up now")}
    </button>
  </div>
</div>

{#if detail.saves.length === 0}
  <div class="empty-state">
    <div class="empty-icon"><Icon name="save" size={23} /></div>
    <h3>{t("这个实例还没有存档", "This instance has no saves yet")}</h3>
    <p>
      {detail.summary.steamSaves
        ? t(
            "创建时选择了沿用 Steam 云存档，但本机没有找到可复制的 Steam 存档。第一次通过 SKSE 启动并保存游戏后，存档会出现在这里；之后每次启动前我们都会自动备份。",
            "This instance was created with Steam cloud saves, but no Steam saves were found on this PC. After you launch the game through SKSE and save once, saves will appear here; from then on they are backed up automatically before each launch."
          )
        : t(
            "第一次通过 SKSE 启动并保存游戏后，存档会出现在这里；之后每次启动前我们都会自动备份。",
            "After you launch the game through SKSE and save once, saves will appear here; from then on they are backed up automatically before each launch."
          )}
    </p>
  </div>
{:else}
  <div class="save-grid">
    {#each detail.saves as save (save.fileName)}
      <div class="save-card">
        <div class="save-icon"><Icon name="save" size={17} /></div>
        <div class="save-copy">
          <div class="save-name" title={save.fileName}>{save.fileName}</div>
          <div class="save-meta">
            <span>{formatDateTime(save.modifiedAt)}</span>
            <span>·</span>
            <span>{formatBytes(save.sizeBytes)}</span>
            {#if save.hasCoSave}<span class="tag success">.skse</span>{/if}
          </div>
        </div>
        <button
          class="btn-icon save-delete"
          title={deleteHint}
          aria-label={deleteHint}
          onclick={() => openDelete(save)}
          disabled={running}
        >
          <Icon name="trash" size={15} />
        </button>
      </div>
    {/each}
  </div>
{/if}

<div class="panel panel-pad" style="margin-top:16px;">
  <div class="section-title">
    <h3>{t("备份", "Backups")}</h3>
    <span class="muted">{t(`${detail.backups.length} 个备份`, `${detail.backups.length} backup(s)`)}</span>
  </div>
  {#if detail.backups.length === 0}
    <p class="modal-copy">{t("还没有备份。点“立即备份”或启动一次游戏即可生成。", "No backups yet. Choose “Back up now” or launch the game once to create one.")}</p>
  {:else}
    <div class="backup-list">
      {#each detail.backups.slice(0, 8) as backup (backup.id)}
        <div class="backup-row">
          <span class="recent-icon" style="width:30px;height:30px;display:grid;place-items:center;border-radius:9px;background:var(--surface-soft);color:var(--muted);">
            <Icon name="upload" size={14} />
          </span>
          <div class="backup-copy">
            <strong>{formatDateTime(backup.createdAt)}</strong>
            <span>
              {t(
                `${backup.kind === "auto" ? "自动备份" : "手动备份"} · ${backup.fileCount} 个文件 · ${formatBytes(backup.sizeBytes)}`,
                `${backup.kind === "auto" ? "Automatic backup" : "Manual backup"} · ${backup.fileCount} files · ${formatBytes(backup.sizeBytes)}`
              )}
            </span>
          </div>
          <span class={`tag${backup.kind === "manual" ? " gold" : ""}`}>{backup.kind === "auto" ? "AUTO" : "MANUAL"}</span>
        </div>
      {/each}
    </div>
  {/if}
</div>

<Modal
  open={importOpen}
  title={t("从其他实例导入存档", "Import saves from another instance")}
  subtitle={t("把另一个实例的存档复制到当前实例；同名文件不会覆盖。", "Copy saves from another instance into this one; files with the same name are not overwritten.")}
  width="540px"
  onClose={() => {
    if (!importing) importOpen = false;
  }}
>
  <div class="notice-strip" style="margin-bottom:14px;">
    <Icon name="info" size={16} />
    <span>{t("导入前会自动备份当前实例已有的存档；同名的 .ess 文件会被跳过，不会覆盖。", "Existing saves in this instance are backed up before importing; .ess files with the same name are skipped and never overwritten.")}</span>
  </div>

  {#if otherInstances.length === 0}
    <div class="import-empty">
      <div class="import-empty-icon"><Icon name="save" size={22} /></div>
      <strong>{t("暂无可导入的其他实例", "No other instances to import from")}</strong>
      <span>{t("先在主页创建另一个实例并产生存档，再回到这里导入。", "Create another instance on the home page and save a game there, then come back here to import.")}</span>
    </div>
  {:else}
    <div class="import-list" role="radiogroup" aria-label={t("选择来源实例", "Choose a source instance")}>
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
              {t(
                `${item.modCount} Mod · ${item.saveCount} 存档 · ${item.steamSaves ? "Steam 存档" : "新存档"}`,
                `${item.modCount} mods · ${item.saveCount} saves · ${item.steamSaves ? "Steam saves" : "New saves"}`
              )}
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
    <button class="btn" onclick={() => (importOpen = false)} disabled={importing}>{t("取消", "Cancel")}</button>
    {#if otherInstances.length > 0}
      <button class="btn btn-primary" onclick={confirmImport} disabled={importing || !importSourceId}>
        {#if importing}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
        {t("导入存档", "Import saves")}
      </button>
    {/if}
  </div>
</Modal>

<Modal
  open={deleteTarget !== null}
  title={t("删除存档", "Delete Save")}
  subtitle={deleteTarget?.fileName ?? ""}
  width="480px"
  onClose={closeDelete}
>
  <div class="modal-icon-badge danger"><Icon name="trash" size={19} /></div>
  <div class="modal-copy">
    {t("将删除存档 ", "This will delete the save ")}<strong>{deleteTarget?.fileName ?? ""}</strong>{t("（同时删除同名 .skse 共存档）。", " (and its matching .skse co-save).")}
  </div>
  <ul class="delete-notes">
    <li>{t("删除前会自动备份当前实例的全部存档，备份会保留在“备份”列表。", "All saves in this instance are backed up automatically before deleting; the backup stays in the “Backups” list.")}</li>
    <li>{t("删除后该存档会立即从列表中消失。", "The save disappears from the list right after deletion.")}</li>
  </ul>
  {#if deleteError}
    <div class="notice-strip danger" style="margin-top:12px;">
      <Icon name="alert" size={16} />
      <span>{deleteError}</span>
    </div>
  {/if}
  <div class="form-actions" style="margin-top:20px;">
    <button class="btn" onclick={closeDelete} disabled={deleting}>{t("取消", "Cancel")}</button>
    <button class="btn btn-danger" onclick={confirmDelete} disabled={deleting}>
      {#if deleting}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
      {t("删除存档", "Delete Save")}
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
