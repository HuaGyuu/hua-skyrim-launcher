<script lang="ts">
  import Icon from "./Icon.svelte";
  import { t } from "../i18n.svelte";

  export type MultiOption = { value: string; label: string; count?: number };

  type Props = {
    label: string;
    options: MultiOption[];
    selected: string[];
    onChange: (values: string[]) => void;
    allLabel?: string;
    searchPlaceholder?: string;
  };

  let {
    label,
    options,
    selected,
    onChange,
    allLabel = t("全部"),
    searchPlaceholder = t("搜索…")
  }: Props = $props();

  let open = $state(false);
  let search = $state("");
  let root: HTMLDivElement | undefined = $state();

  const filtered = $derived(
    search.trim()
      ? options.filter((option) =>
          option.label.toLowerCase().includes(search.trim().toLowerCase())
        )
      : options
  );
  const selectedLabels = $derived(
    options.filter((option) => selected.includes(option.value)).map((option) => option.label)
  );
  const buttonText = $derived(
    selectedLabels.length === 0
      ? allLabel
      : selectedLabels.length === 1
        ? selectedLabels[0]
        : t("已选 {0} 项", [selectedLabels.length])
  );

  function toggleOpen() {
    open = !open;
    if (!open) search = "";
  }

  function toggleValue(value: string) {
    const next = selected.includes(value)
      ? selected.filter((item) => item !== value)
      : [...selected, value];
    onChange(next);
  }

  function clearAll() {
    onChange([]);
  }

  function onPointerDown(event: PointerEvent) {
    if (!root || !open) return;
    if (!root.contains(event.target as Node)) open = false;
  }

  $effect(() => {
    if (!open) return;
    window.addEventListener("pointerdown", onPointerDown, true);
    return () => window.removeEventListener("pointerdown", onPointerDown, true);
  });
</script>

<div class="multi-filter" bind:this={root}>
  <button
    type="button"
    class={`multi-trigger${selected.length > 0 ? " has-value" : ""}`}
    aria-haspopup="listbox"
    aria-expanded={open}
    aria-label={label}
    onclick={toggleOpen}
  >
    <span class="multi-trigger-text">{buttonText}</span>
    {#if selected.length > 0}
      <span class="multi-count">{selected.length}</span>
    {/if}
    <span class="multi-caret"><Icon name="chevronDown" size={13} /></span>
  </button>

  {#if open}
    <div class="multi-panel" role="listbox" aria-label={label} aria-multiselectable="true">
      {#if options.length > 8}
        <div class="multi-search">
          <Icon name="search" size={13} />
          <input
            class="multi-search-input"
            type="search"
            placeholder={searchPlaceholder}
            bind:value={search}
            onkeydown={(event) => event.stopPropagation()}
          />
        </div>
      {/if}
      <div class="multi-list">
        {#if filtered.length === 0}
          <div class="multi-empty">{t("没有匹配项")}</div>
        {:else}
          {#each filtered as option (option.value)}
            <button
              type="button"
              role="option"
              aria-selected={selected.includes(option.value)}
              class={`multi-option${selected.includes(option.value) ? " selected" : ""}`}
              onclick={() => toggleValue(option.value)}
            >
              <span class="multi-check" aria-hidden="true">
                {#if selected.includes(option.value)}<Icon name="check" size={12} />{/if}
              </span>
              <span class="multi-option-label">{option.label}</span>
              {#if option.count !== undefined}
                <span class="multi-option-count">{option.count.toLocaleString()}</span>
              {/if}
            </button>
          {/each}
        {/if}
      </div>
      <div class="multi-footer">
        <span>{t("已选 {0} 项", [selected.length])}</span>
        <button type="button" class="link-btn" onclick={clearAll}>{t("清除")}</button>
      </div>
    </div>
  {/if}
</div>

<style>
  .multi-filter {
    position: relative;
    display: inline-block;
    min-width: 0;
  }

  .multi-trigger {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    min-width: 132px;
    min-height: 30px;
    padding: 0 9px;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface-soft);
    color: var(--text);
    font-size: 11.5px;
    text-align: left;
    cursor: pointer;
  }

  .multi-trigger:hover {
    border-color: var(--border-strong);
  }

  .multi-trigger.has-value {
    border-color: rgba(var(--accent-rgb), 0.42);
    background: rgba(var(--accent-rgb), 0.1);
  }

  .multi-trigger-text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .multi-count {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 16px;
    height: 16px;
    padding: 0 4px;
    border-radius: 99px;
    background: rgba(var(--accent-rgb), 0.22);
    color: var(--text);
    font-size: 9.5px;
    font-weight: 650;
  }

  .multi-caret {
    display: inline-flex;
    flex: 0 0 auto;
    color: var(--muted);
  }

  .multi-panel {
    position: absolute;
    top: calc(100% + 4px);
    left: 0;
    z-index: 90;
    display: flex;
    flex-direction: column;
    width: 272px;
    max-height: 340px;
    padding: 6px;
    border: 1px solid var(--border-strong);
    border-radius: 10px;
    background: var(--surface-solid);
    box-shadow: 0 16px 38px rgba(0, 0, 0, 0.26);
  }

  .multi-search {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-bottom: 4px;
    padding: 5px 8px;
    border: 1px solid var(--border);
    border-radius: 7px;
    color: var(--muted-2);
  }

  .multi-search-input {
    flex: 1 1 auto;
    min-width: 0;
    border: none;
    background: transparent;
    color: var(--text);
    font-size: 12px;
    outline: none;
  }

  .multi-list {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-height: 0;
    overflow-y: auto;
  }

  .multi-option {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 6px 8px;
    border-radius: 6px;
    color: var(--text);
    font-size: 12px;
    text-align: left;
  }

  .multi-option:hover {
    background: var(--surface-soft);
  }

  .multi-option.selected {
    background: rgba(var(--accent-rgb), 0.12);
  }

  .multi-check {
    display: grid;
    place-items: center;
    width: 15px;
    height: 15px;
    flex: 0 0 auto;
    border: 1px solid var(--border-strong);
    border-radius: 4px;
    color: var(--accent);
  }

  .multi-option.selected .multi-check {
    border-color: rgba(var(--accent-rgb), 0.55);
    background: rgba(var(--accent-rgb), 0.18);
  }

  .multi-option-label {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .multi-option-count {
    flex: 0 0 auto;
    color: var(--muted-2);
    font-size: 10px;
    font-variant-numeric: tabular-nums;
  }

  .multi-empty {
    padding: 16px 8px;
    color: var(--muted);
    font-size: 12px;
    text-align: center;
  }

  .multi-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-top: 5px;
    padding: 6px 4px 2px;
    border-top: 1px solid var(--border);
    color: var(--muted-2);
    font-size: 10.5px;
  }
</style>
