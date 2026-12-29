<script lang="ts">
  import { onMount, tick } from "svelte";

  let visible = $state(false);
  let text = $state("");
  let left = $state(0);
  let top = $state(0);
  let above = $state(false);
  let tooltipEl: HTMLDivElement | undefined = $state();
  let current: HTMLElement | null = null;

  function restore(target: HTMLElement | null) {
    if (!target) return;
    const original = target.dataset.hslTooltip;
    if (original !== undefined) {
      target.setAttribute("title", original);
      delete target.dataset.hslTooltip;
    }
  }

  function hide() {
    restore(current);
    current = null;
    visible = false;
  }

  function onPointerOver(event: PointerEvent) {
    const origin = event.target as Element | null;
    if (!origin || typeof origin.closest !== "function") return;
    const target = origin.closest("[title]") as HTMLElement | null;
    if (!target) return;
    if (target === current) return;
    const value = target.getAttribute("title");
    if (!value || !value.trim()) return;

    if (current) hide();
    // 把 title 临时搬到 data- 属性里，避免 WebView 弹出原生白框提示。
    target.dataset.hslTooltip = value;
    target.removeAttribute("title");
    current = target;
    text = value;

    const rect = target.getBoundingClientRect();
    above = rect.bottom + 64 > window.innerHeight && rect.top > 64;
    left = rect.left + rect.width / 2;
    top = above ? rect.top - 8 : rect.bottom + 8;
    visible = true;
    void (async () => {
      await tick();
      if (!tooltipEl) return;
      const width = tooltipEl.offsetWidth;
      const margin = 8;
      left = Math.min(
        Math.max(left, width / 2 + margin),
        window.innerWidth - width / 2 - margin
      );
    })();
  }

  function onPointerOut(event: PointerEvent) {
    if (!current) return;
    const related = event.relatedTarget as Node | null;
    if (related && current.contains(related)) return;
    hide();
  }

  function onScroll() {
    if (visible) hide();
  }

  onMount(() => {
    const capture = { capture: true };
    document.addEventListener("scroll", onScroll, capture);
    return () => {
      document.removeEventListener("scroll", onScroll, capture);
      restore(current);
    };
  });
</script>

<svelte:window onpointerover={onPointerOver} onpointerout={onPointerOut} />

{#if visible}
  <div
    class="hsl-tooltip"
    class:above
    bind:this={tooltipEl}
    style={`left:${left}px; top:${top}px;`}
    role="tooltip"
  >
    {text}
  </div>
{/if}

<style>
  .hsl-tooltip {
    position: fixed;
    z-index: 300;
    max-width: 340px;
    padding: 6px 9px;
    border: 1px solid var(--border-strong);
    border-radius: 8px;
    background: var(--surface-solid);
    box-shadow: 0 10px 26px rgba(0, 0, 0, 0.28);
    color: var(--text);
    font-size: 11.5px;
    line-height: 1.55;
    white-space: pre-line;
    overflow-wrap: anywhere;
    pointer-events: none;
    transform: translate(-50%, 0);
  }

  .hsl-tooltip.above {
    transform: translate(-50%, -100%);
  }
</style>
