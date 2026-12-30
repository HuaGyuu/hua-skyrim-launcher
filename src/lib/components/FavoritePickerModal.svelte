<script lang="ts">
  import type { FavoriteCollection, NexusModSummary } from "../types";
  import { api, errorText } from "../api";
  import { t } from "../i18n.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  type Props = {
    open: boolean;
    mod: NexusModSummary | null;
    collections: FavoriteCollection[];
    onClose: () => void;
    onCollections: (collections: FavoriteCollection[]) => void;
    onSaved: (collections: FavoriteCollection[]) => void;
  };
  let { open, mod, collections, onClose, onCollections, onSaved }: Props = $props();

  let list = $state<FavoriteCollection[]>([]);
  let selected = $state<string[]>([]);
  let newName = $state("");
  let creating = $state(false);
  let saving = $state(false);
  let error = $state("");
  let lastKey = "";
  const canSave = $derived(Boolean(mod) && selected.length > 0 && !saving);

  $effect(() => {
    const key = open && mod ? mod.gameScopedId : "";
    if (key === lastKey) return;
    lastKey = key;
    if (!key || !mod) return;
    list = collections;
    selected = collections
      .filter((collection) =>
        collection.mods.some((item) => item.gameScopedId === mod.gameScopedId)
      )
      .map((collection) => collection.id);
    newName = "";
    error = "";
  });

  function toggle(id: string) {
    selected = selected.includes(id)
      ? selected.filter((item) => item !== id)
      : [...selected, id];
  }

  async function createCollection() {
    if (!newName.trim() || creating) return;
    creating = true;
    error = "";
    try {
      const next = await api.createModFavoriteCollection(newName.trim());
      list = next;
      onCollections(next);
      const created = next.find((collection) => collection.name === newName.trim());
      if (created && !selected.includes(created.id)) selected = [...selected, created.id];
      newName = "";
    } catch (cause) {
      error = errorText(cause);
    } finally {
      creating = false;
    }
  }

  async function save() {
    if (!mod || saving || selected.length === 0) return;
    saving = true;
    error = "";
    try {
      const next = await api.setModFavoriteCollections(mod, selected);
      onSaved(next);
      onClose();
    } catch (cause) {
      error = errorText(cause);
    } finally {
      saving = false;
    }
  }
</script>

<Modal {open} title={t("收藏 Mod")} subtitle={mod?.name ?? ""} onClose={onClose} width="440px">
  <div class="favorite-modal">
    {#if list.length === 0}
      <div class="favorite-empty">
        <Icon name="heart" size={22} />
        <span>{t("还没有收藏夹，先在下面新建一个吧。")}</span>
      </div>
    {:else}
      <div class="collection-list">
        {#each list as collection (collection.id)}
          <label class="collection-row">
            <input
              type="checkbox"
              checked={selected.includes(collection.id)}
              onchange={() => toggle(collection.id)}
            />
            <span class="collection-icon"><Icon name="folder" size={15} /></span>
            <span class="collection-name">{collection.name}</span>
            <span class="collection-count">{collection.mods.length}</span>
          </label>
        {/each}
      </div>
    {/if}

    <div class="new-collection">
      <input
        class="input"
        type="text"
        placeholder={t("新收藏夹名称…")}
        bind:value={newName}
        onkeydown={(event) => {
          if (event.key === "Enter") {
            event.preventDefault();
            void createCollection();
          }
        }}
      />
      <button class="btn" type="button" onclick={() => void createCollection()} disabled={creating || !newName.trim()}>
        {#if creating}<span class="spinner" style="width:12px;height:12px;"></span>{/if}
        <Icon name="plus" size={14} />{t("新建收藏夹")}
      </button>
    </div>

    {#if error}
      <div class="favorite-error">{error}</div>
    {/if}
    {#if selected.length === 0}
      <div class="favorite-hint">
        {list.length === 0 ? t("请先新建收藏夹") : t("请至少选择一个收藏夹")}
      </div>
    {/if}
  </div>

  {#snippet footer()}
    <button class="btn" type="button" onclick={onClose} disabled={saving}>{t("取消")}</button>
    <button class="btn btn-primary" type="button" onclick={() => void save()} disabled={!canSave}>
      {#if saving}<span class="spinner" style="width:12px;height:12px;"></span>{/if}
      {t("保存收藏")}
    </button>
  {/snippet}
</Modal>

<style>
  .favorite-modal {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .favorite-empty {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 14px 12px;
    border: 1px dashed var(--border-strong);
    border-radius: 10px;
    color: var(--muted);
    font-size: 12px;
  }

  .collection-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-height: 240px;
    overflow-y: auto;
  }

  .collection-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 10px;
    border: 1px solid var(--border);
    border-radius: 9px;
    background: var(--surface-soft);
    cursor: pointer;
  }

  .collection-row:has(input:checked) {
    border-color: rgba(var(--accent-rgb), 0.46);
    background: rgba(var(--accent-rgb), 0.09);
  }

  .collection-icon {
    display: inline-flex;
    color: var(--accent);
  }

  .collection-name {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    color: var(--text);
    font-size: 12.5px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .collection-count {
    color: var(--muted-2);
    font-size: 10.5px;
  }

  .new-collection {
    display: flex;
    gap: 8px;
  }

  .new-collection .input {
    flex: 1 1 auto;
  }

  .favorite-error {
    color: var(--danger, #e37c7c);
    font-size: 11.5px;
  }

  .favorite-hint {
    color: var(--muted-2);
    font-size: 11px;
  }

  .btn-primary:disabled {
    opacity: 0.5;
    box-shadow: none;
  }
</style>
