<script lang="ts">
  import { fade, fly } from "svelte/transition";
  import Icon from "./Icon.svelte";
  import { toast } from "../toast.svelte";
  import { t } from "../i18n.svelte";

  const iconFor = (kind: string) =>
    kind === "success" ? "check" : kind === "error" ? "alert" : "info";
</script>

<div class="toast-stack" aria-live="polite">
  {#each toast.items as item (item.id)}
    <div
      class={`toast toast-${item.kind}`}
      in:fly={{ y: 18, duration: 240 }}
      out:fade={{ duration: 160 }}
    >
      <div class="toast-icon">
        <Icon name={iconFor(item.kind)} size={18} />
      </div>
      <div class="toast-copy">
        {#if item.title}<strong>{item.title}</strong>{/if}
        <span>{item.message}</span>
      </div>
      <button
        class="toast-close"
        onclick={() => toast.dismiss(item.id)}
        aria-label={t("关闭提示", "Dismiss notification")}
      >
        <Icon name="x" size={14} />
      </button>
    </div>
  {/each}
</div>
