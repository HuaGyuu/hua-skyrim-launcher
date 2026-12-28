<script lang="ts">
  import type { Snippet } from "svelte";
  import { fade, scale } from "svelte/transition";
  import { t } from "../i18n.svelte";
  import Icon from "./Icon.svelte";

  type Props = {
    open: boolean;
    title: string;
    subtitle?: string;
    width?: string;
    onClose: () => void;
    children: Snippet;
    footer?: Snippet;
  };
  let { open, title, subtitle = "", width = "520px", onClose, children, footer }: Props = $props();

  /**
   * 把弹窗挂到 body 下，避免被祖先元素的 transform（如页面入场动画）、
   * filter 或 overflow 影响 position: fixed 的包含块，保证始终相对视口居中。
   */
  function portal(node: HTMLElement) {
    document.body.appendChild(node);
    return () => node.remove();
  }

  function onKeydown(event: KeyboardEvent) {
    if (open && event.key === "Escape") {
      event.preventDefault();
      onClose();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

{#if open}
  <div class="modal-layer" role="presentation" {@attach portal} transition:fade={{ duration: 160 }}>
    <button class="modal-backdrop" aria-label={t("关闭", "Close")} onclick={onClose}></button>
    <section
      class="modal-panel"
      style={`width: ${width};`}
      role="dialog"
      aria-modal="true"
      aria-label={title}
      transition:scale={{ duration: 220, start: 0.96 }}
    >
      <header class="modal-header">
        <div>
          <h2>{title}</h2>
          {#if subtitle}<p>{subtitle}</p>{/if}
        </div>
        <button
          class="btn-icon modal-close"
          onclick={onClose}
          title={t("关闭", "Close")}
          aria-label={t("关闭", "Close")}
        >
          <Icon name="x" size={18} />
        </button>
      </header>
      <div class="modal-body">
        {@render children()}
      </div>
      {#if footer}
        <footer class="modal-footer">
          {@render footer()}
        </footer>
      {/if}
    </section>
  </div>
{/if}
