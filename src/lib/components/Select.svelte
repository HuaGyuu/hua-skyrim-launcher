<script lang="ts">
  import Icon from "./Icon.svelte";

  export type SelectOption = { value: string; label: string; disabled?: boolean };

  type Props = {
    value: string;
    options: SelectOption[];
    onValueChange?: (value: string) => void;
    id?: string;
    ariaLabel?: string;
    disabled?: boolean;
    variant?: "input" | "mini" | "compact";
    class?: string;
  };

  let {
    value = $bindable(),
    options,
    onValueChange,
    id,
    ariaLabel = "",
    disabled = false,
    variant = "input",
    class: extraClass = ""
  }: Props = $props();

  let open = $state(false);
  let activeIndex = $state(-1);
  let root: HTMLDivElement | undefined = $state();

  const selected = $derived(options.find((option) => option.value === value) ?? null);

  function setOpen(next: boolean) {
    if (disabled) return;
    open = next;
    if (next) {
      activeIndex = Math.max(
        0,
        options.findIndex((option) => option.value === value)
      );
    }
  }

  function choose(next: string) {
    open = false;
    if (next === value) return;
    value = next;
    onValueChange?.(next);
  }

  function move(delta: number) {
    if (options.length === 0) return;
    let index = activeIndex;
    for (let step = 0; step < options.length; step += 1) {
      index = (index + delta + options.length) % options.length;
      const option = options[index];
      if (option && !option.disabled) {
        activeIndex = index;
        return;
      }
    }
  }

  function onKeydown(event: KeyboardEvent) {
    if (disabled) return;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      if (!open) setOpen(true);
      else move(event.key === "ArrowDown" ? 1 : -1);
    } else if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      if (!open) setOpen(true);
      else if (options[activeIndex] && !options[activeIndex].disabled) {
        choose(options[activeIndex].value);
      }
    } else if (event.key === "Escape" && open) {
      event.preventDefault();
      event.stopPropagation();
      open = false;
    }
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

<div class={`hsl-select hsl-select-${variant} ${extraClass}`} bind:this={root}>
  <button
    type="button"
    {id}
    class="hsl-select-trigger"
    aria-haspopup="listbox"
    aria-expanded={open}
    aria-label={ariaLabel || undefined}
    {disabled}
    onclick={() => setOpen(!open)}
    onkeydown={onKeydown}
  >
    <span class="hsl-select-value">{selected?.label ?? ""}</span>
    <span class="hsl-select-caret"><Icon name="chevronDown" size={14} /></span>
  </button>
  {#if open}
    <div class="hsl-select-list" role="listbox" aria-label={ariaLabel || undefined}>
      {#each options as option, index (option.value)}
        <button
          type="button"
          role="option"
          aria-selected={option.value === value}
          class={`hsl-select-option${option.value === value ? " selected" : ""}${index === activeIndex ? " active" : ""}`}
          disabled={option.disabled}
          onmouseenter={() => (activeIndex = index)}
          onclick={() => choose(option.value)}
        >
          <span class="hsl-select-option-label">{option.label}</span>
          {#if option.value === value}<span class="hsl-select-check">✓</span>{/if}
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .hsl-select {
    position: relative;
    display: inline-block;
    min-width: 0;
  }

  .hsl-select-input {
    display: block;
    width: 100%;
  }

  .hsl-select-trigger {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    width: 100%;
    text-align: left;
    border: 1px solid var(--border);
    background: var(--surface-soft);
    color: var(--text);
    cursor: pointer;
    outline: none;
    transition:
      border-color 0.18s ease,
      box-shadow 0.18s ease,
      background 0.18s ease;
  }

  .hsl-select-trigger:hover {
    border-color: var(--border-strong);
  }

  .hsl-select-trigger:focus-visible {
    border-color: rgba(var(--gold-rgb), 0.5);
    box-shadow: 0 0 0 3px rgba(var(--gold-rgb), 0.12);
  }

  .hsl-select-trigger:disabled {
    opacity: 0.6;
    cursor: not-allowed;
  }

  .hsl-select-value {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .hsl-select-caret {
    display: inline-flex;
    flex: 0 0 auto;
    color: var(--muted);
    transition: transform 0.16s ease;
  }

  .hsl-select-trigger[aria-expanded="true"] .hsl-select-caret {
    transform: rotate(180deg);
  }

  .hsl-select-input .hsl-select-trigger {
    min-height: 42px;
    padding: 0 13px;
    border-radius: 11px;
    font-size: 13px;
  }

  .hsl-select-mini .hsl-select-trigger {
    min-height: 30px;
    padding: 0 9px;
    border-radius: 8px;
    font-size: 11.5px;
  }

  .hsl-select-compact .hsl-select-trigger {
    min-height: 34px;
    padding: 0 30px 0 11px;
    border-radius: 9px;
    font-size: 12px;
  }

  .hsl-select-list {
    position: absolute;
    top: calc(100% + 4px);
    left: 0;
    z-index: 80;
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 100%;
    max-height: 264px;
    overflow-y: auto;
    padding: 4px;
    border: 1px solid var(--border-strong);
    border-radius: 10px;
    background: var(--surface-solid);
    box-shadow: 0 14px 34px rgba(0, 0, 0, 0.24);
  }

  .hsl-select-option {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    width: 100%;
    padding: 7px 9px;
    border-radius: 7px;
    color: var(--text);
    font-size: 12px;
    text-align: left;
    white-space: nowrap;
  }

  .hsl-select-option:hover,
  .hsl-select-option.active {
    background: rgba(var(--accent-rgb), 0.12);
  }

  .hsl-select-option.selected {
    color: var(--accent-strong);
    font-weight: 600;
  }

  .hsl-select-option:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .hsl-select-option-label {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .hsl-select-check {
    flex: 0 0 auto;
    font-size: 11px;
  }
</style>
