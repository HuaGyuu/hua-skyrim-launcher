<script lang="ts">
  import type { InstanceDetail, InstanceSummary } from "../types";
  import { ACCENTS } from "../types";
  import { api, errorText } from "../api";
  import { formatBytes, formatDateTime } from "../format";
  import { toast } from "../toast.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  type Props = {
    detail: InstanceDetail;
    instances: InstanceSummary[];
    onUpdate: (detail: InstanceDetail) => void;
  };
  let { detail, instances, onUpdate }: Props = $props();
  let backingUp = $state(false);
  let importOpen = $state(false);
  let importing = $state(false);
  let importSourceId = $state<string | null>(null);
  let importError = $state("");

  const otherInstances = $derived(instances.filter((item) => item.id !== detail.summary.id));
  const accentColor = (accent: string) =>
    ACCENTS.find((item) => item.id === accent)?.color ?? "#2f7ff0";

  async function backup() {
    backingUp = true;
    try {
      const updated = await api.backupSaves(detail.summary.id);
      onUpdate(updated);
      toast.success("已备份当前实例的存档");
    } catch (error) {
      toast.error(errorText(error), "备份失败");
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
          `已导入 ${result.imported} 个存档${result.skipped > 0 ? `，跳过 ${result.skipped} 个同名文件` : ""}`,
          "导入完成"
        );
      } else if (result.skipped > 0) {
        toast.info(`没有可导入的新存档，已跳过 ${result.skipped} 个同名文件`, "导入完成");
      } else {
        toast.info("来源实例没有可导入的存档", "导入完成");
      }
    } catch (error) {
      importError = errorText(error);
      toast.error(importError, "导入存档失败");
    } finally {
      importing = false;
    }
  }
</script>

<div class="mods-toolbar">
  <div class="toolbar-copy">
    <h3>存档</h3>
    <p>存档与 INI 一样按实例隔离；每次启动前会自动备份已有存档。</p>
  </div>
  <div class="toolbar-actions">
    <button class="btn" onclick={openSaves}><Icon name="folder" size={15} />打开存档目录</button>
    <button class="btn" onclick={openImport}><Icon name="copy" size={15} />从其他实例导入</button>
    <button class="btn btn-primary" onclick={backup} disabled={backingUp || detail.saves.length === 0}>
      {#if backingUp}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
      <Icon name="upload" size={15} />立即备份
    </button>
  </div>
</div>

{#if detail.saves.length === 0}
  <div class="empty-state">
    <div class="empty-icon"><Icon name="save" size={23} /></div>
    <h3>这个实例还没有存档</h3>
    <p>
      {detail.summary.steamSaves
        ? "创建时选择了沿用 Steam 云存档，但本机没有找到可复制的 Steam 存档。第一次通过 SKSE 启动并保存游戏后，存档会出现在这里；之后每次启动前我们都会自动备份。"
        : "第一次通过 SKSE 启动并保存游戏后，存档会出现在这里；之后每次启动前我们都会自动备份。"}
    </p>
  </div>
{:else}
  <div class="save-grid">
    {#each detail.saves as save (save.fileName)}
      <div class="save-card">
        <div class="save-icon"><Icon name="save" size={17} /></div>
        <div class="save-copy">
          <div class="save-name">{save.fileName}</div>
          <div class="save-meta">
            <span>{formatDateTime(save.modifiedAt)}</span>
            <span>·</span>
            <span>{formatBytes(save.sizeBytes)}</span>
            {#if save.hasCoSave}<span class="tag success">.skse</span>{/if}
          </div>
        </div>
      </div>
    {/each}
  </div>
{/if}

<div class="panel panel-pad" style="margin-top:16px;">
  <div class="section-title">
    <h3>备份</h3>
    <span class="muted">{detail.backups.length} 个备份</span>
  </div>
  {#if detail.backups.length === 0}
    <p class="modal-copy">还没有备份。点“立即备份”或启动一次游戏即可生成。</p>
  {:else}
    <div class="backup-list">
      {#each detail.backups.slice(0, 8) as backup (backup.id)}
        <div class="backup-row">
          <span class="recent-icon" style="width:30px;height:30px;display:grid;place-items:center;border-radius:9px;background:var(--surface-soft);color:var(--muted);">
            <Icon name="upload" size={14} />
          </span>
          <div class="backup-copy">
            <strong>{formatDateTime(backup.createdAt)}</strong>
            <span>{backup.kind === "auto" ? "自动备份" : "手动备份"} · {backup.fileCount} 个文件 · {formatBytes(backup.sizeBytes)}</span>
          </div>
          <span class="tag" class:gold={backup.kind === "manual"}>{backup.kind === "auto" ? "AUTO" : "MANUAL"}</span>
        </div>
      {/each}
    </div>
  {/if}
</div>

<Modal
  open={importOpen}
  title="从其他实例导入存档"
  subtitle="把另一个实例的存档复制到当前实例；同名文件不会覆盖。"
  width="540px"
  onClose={() => {
    if (!importing) importOpen = false;
  }}
>
  <div class="notice-strip" style="margin-bottom:14px;">
    <Icon name="info" size={16} />
    <span>导入前会自动备份当前实例已有的存档；同名的 .ess 文件会被跳过，不会覆盖。</span>
  </div>

  {#if otherInstances.length === 0}
    <div class="import-empty">
      <div class="import-empty-icon"><Icon name="save" size={22} /></div>
      <strong>暂无可导入的其他实例</strong>
      <span>先在主页创建另一个实例并产生存档，再回到这里导入。</span>
    </div>
  {:else}
    <div class="import-list" role="radiogroup" aria-label="选择来源实例">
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
              {item.modCount} Mod · {item.saveCount} 存档 · {item.steamSaves ? "Steam 存档" : "新存档"}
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
    <button class="btn" onclick={() => (importOpen = false)} disabled={importing}>取消</button>
    {#if otherInstances.length > 0}
      <button class="btn btn-primary" onclick={confirmImport} disabled={importing || !importSourceId}>
        {#if importing}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
        导入存档
      </button>
    {/if}
  </div>
</Modal>

<style>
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
