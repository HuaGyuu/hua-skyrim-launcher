<script lang="ts">
  import type { InstanceDetail } from "../types";
  import { api, errorText } from "../api";
  import { formatBytes, formatDateTime } from "../format";
  import { toast } from "../toast.svelte";
  import Icon from "./Icon.svelte";

  type Props = {
    detail: InstanceDetail;
    onUpdate: (detail: InstanceDetail) => void;
  };
  let { detail, onUpdate }: Props = $props();
  let backingUp = $state(false);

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
</script>

<div class="mods-toolbar">
  <div class="toolbar-copy">
    <h3>存档</h3>
    <p>存档与 INI 一样按实例隔离；每次启动前会自动备份已有存档。</p>
  </div>
  <div class="toolbar-actions">
    <button class="btn" onclick={openSaves}><Icon name="folder" size={15} />打开存档目录</button>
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
    <p>第一次通过 SKSE 启动并保存游戏后，存档会出现在这里；之后每次启动前我们都会自动备份。</p>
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
