<script lang="ts">
  import type { InstanceDetail, ModEntry } from "../types";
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

  let installing = $state<{ current: number; total: number; name: string } | null>(null);
  let removeTarget = $state<ModEntry | null>(null);
  let removing = $state(false);

  async function importMods() {
    try {
      const paths = await api.pickArchives();
      if (paths.length > 0) await installPaths(paths);
    } catch (error) {
      toast.error(errorText(error), "导入失败");
    }
  }

  async function installPaths(paths: string[]) {
    const archives = paths.filter((path) => /\.(zip|7z)$/i.test(path));
    if (archives.length === 0) {
      toast.error("请选择 .zip 或 .7z 格式的 Mod 压缩包");
      return;
    }
    const instanceId = detail.summary.id;
    let latest = detail;
    let succeeded = 0;
    for (let index = 0; index < archives.length; index += 1) {
      const label = fileName(archives[index]);
      installing = { current: index + 1, total: archives.length, name: label };
      try {
        latest = await api.installMod(instanceId, archives[index]);
        onUpdate(latest);
        succeeded += 1;
      } catch (error) {
        toast.error(`${label}：${errorText(error)}`, "安装失败");
      }
    }
    installing = null;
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

  const isBusy = $derived(installing !== null);
</script>

<div class="mods-toolbar">
  <div class="toolbar-copy">
    <h3>Mod</h3>
    <p>支持 .zip / .7z 本地导入；FOMOD 安装向导暂未支持。排在列表顶部的 Mod 文件优先级更高；新导入的 Mod 默认排在底部（最低优先级）。</p>
  </div>
  <div class="toolbar-actions">
    <button class="btn btn-primary" onclick={importMods} disabled={isBusy}>
      {#if installing}
        <span class="spinner" style="width: 14px; height: 14px;"></span>
      {:else}
        <Icon name="upload" size={15} />
      {/if}
      导入 Mod
    </button>
  </div>
</div>

{#if installing}
  <div class="install-panel">
    <span class="spinner" style="width: 15px; height: 15px;"></span>
    <span>正在安装 {installing.current} / {installing.total}：{installing.name}</span>
    <span class="muted">请不要关闭启动器</span>
    <div class="modal-progress"><span style={`width: ${(installing.current / installing.total) * 100}%`}></span></div>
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
