<script lang="ts">
  import type { BaseInfo } from "../types";
  import { api, errorText } from "../api";
  import { t } from "../i18n.svelte";
  import { toast } from "../toast.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  type Props = {
    onregistered: (info: BaseInfo) => void;
    label?: string;
    size?: "lg" | "sm";
    variant?: "primary" | "soft";
  };
  let {
    onregistered,
    label = "",
    size = "lg",
    variant = "primary"
  }: Props = $props();

  let scanning = $state(false);
  let error = $state("");
  let modalOpen = $state(false);
  let candidates = $state<BaseInfo[]>([]);
  let choosing = $state<string | null>(null);

  const buttonLabel = $derived(label || t("自动扫描游戏本体", "Scan for game base"));

  async function scan() {
    if (scanning) return;
    scanning = true;
    error = "";
    try {
      const found = await api.scanBases();
      if (!found || found.length === 0) {
        error = t(
          "未找到可用的游戏本体，请手动指定游戏目录。",
          "No usable game base was found. Please choose the game folder manually."
        );
        toast.error(error, t("扫描完成", "Scan complete"));
        return;
      }
      if (found.length === 1) {
        await register(found[0], false);
        return;
      }
      candidates = found;
      modalOpen = true;
    } catch (cause) {
      error = errorText(cause);
      toast.error(error, t("扫描游戏本体失败", "Failed to scan for game bases"));
    } finally {
      scanning = false;
    }
  }

  async function register(base: BaseInfo, fromModal: boolean) {
    choosing = base.path;
    try {
      const info = await api.registerBase(base.path);
      if (fromModal) {
        modalOpen = false;
        candidates = [];
      }
      onregistered(info);
    } catch (cause) {
      toast.error(errorText(cause), t("登记游戏本体失败", "Failed to register game base"));
    } finally {
      choosing = null;
    }
  }
</script>

<div class={`scan-wrap${size === "sm" ? " align-end" : ""}`}>
  <button
    type="button"
    class={`btn ${variant === "primary" ? "btn-primary" : ""} ${size === "lg" ? "btn-lg" : "btn-sm"}`}
    onclick={scan}
    disabled={scanning}
  >
    {#if scanning}
      <span class="spinner" style="width:14px;height:14px;"></span>
      {t("正在扫描…", "Scanning…")}
    {:else}
      <Icon name="search" size={size === "lg" ? 17 : 14} />
      {buttonLabel}
    {/if}
  </button>
  {#if error}
    <p class="scan-error">{error}</p>
  {/if}
</div>

<Modal
  open={modalOpen}
  title={t("选择游戏本体", "Choose game base")}
  subtitle={t(
    "找到多个有效的游戏本体，请选择要使用的一份。",
    "Multiple valid game bases were found. Choose the one to use."
  )}
  width="560px"
  onClose={() => {
    if (!choosing) modalOpen = false;
  }}
>
  <div class="scan-bases">
    {#each candidates as base (base.path)}
      <button
        type="button"
        class="scan-base"
        onclick={() => register(base, true)}
        disabled={choosing !== null}
      >
        <span class="scan-orb"><Icon name="shield" size={18} /></span>
        <span class="scan-base-copy">
          <strong>{base.path}</strong>
          <small>
            {t(`版本 ${base.gameVersion ?? "未知"}`, `Version ${base.gameVersion ?? "unknown"}`)} · {base.sksePresent
              ? t("SKSE 已就绪", "SKSE ready")
              : t("缺少 SKSE", "SKSE missing")} ·
            {t(`${base.pluginCount} 个插件`, `${base.pluginCount} plugins`)}
          </small>
        </span>
        {#if choosing === base.path}
          <span class="spinner" style="width:15px;height:15px;"></span>
        {:else}
          <span class="scan-choose">{t("使用", "Use")}</span>
        {/if}
      </button>
    {/each}
  </div>
  <div class="form-actions" style="margin-top:16px;">
    <button class="btn" onclick={() => (modalOpen = false)} disabled={choosing !== null}>
      {t("取消", "Cancel")}
    </button>
  </div>
</Modal>

<style>
  .scan-wrap {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
  }

  .scan-wrap.align-end {
    align-items: flex-end;
  }

  .scan-error {
    max-width: 340px;
    margin: 0;
    color: var(--danger);
    font-size: 11.5px;
    line-height: 1.55;
  }

  .scan-wrap.align-end .scan-error {
    text-align: right;
  }

  .scan-bases {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .scan-base {
    display: flex;
    align-items: center;
    gap: 11px;
    width: 100%;
    padding: 11px 12px;
    border: 1px solid var(--border);
    border-radius: 12px;
    background: var(--surface-soft);
    color: var(--text);
    text-align: left;
    transition:
      border-color 0.18s ease,
      background 0.18s ease,
      transform 0.18s var(--ease-out);
  }

  .scan-base:hover {
    border-color: rgba(var(--gold-rgb), 0.42);
    background: rgba(var(--gold-rgb), 0.07);
    transform: translateY(-1px);
  }

  .scan-base:disabled {
    opacity: 0.7;
  }

  .scan-orb {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    flex: 0 0 auto;
    border: 1px solid rgba(var(--gold-rgb), 0.18);
    border-radius: 11px;
    background: rgba(var(--gold-rgb), 0.09);
    color: var(--gold);
  }

  .scan-base-copy {
    flex: 1;
    min-width: 0;
  }

  .scan-base-copy strong {
    display: block;
    overflow: hidden;
    font-size: 12px;
    font-weight: 550;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .scan-base-copy small {
    display: block;
    margin-top: 3px;
    color: var(--muted-2);
    font-size: 10.5px;
  }

  .scan-choose {
    flex: 0 0 auto;
    color: var(--gold-strong);
    font-size: 11.5px;
    font-weight: 600;
  }
</style>
