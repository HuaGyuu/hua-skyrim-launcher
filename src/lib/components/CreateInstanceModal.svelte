<script lang="ts">
  import { ACCENTS, type Accent, type InstanceDetail } from "../types";
  import { api, errorText } from "../api";
  import Modal from "./Modal.svelte";
  import Icon from "./Icon.svelte";
  import RuneArt from "./RuneArt.svelte";

  type Props = {
    open: boolean;
    onClose: () => void;
    onCreated: (detail: InstanceDetail) => void;
  };
  let { open, onClose, onCreated }: Props = $props();

  let name = $state("");
  let accent = $state<Accent>("frost");
  let busy = $state(false);
  let error = $state("");

  $effect(() => {
    if (open) {
      name = "";
      accent = "frost";
      busy = false;
      error = "";
    }
  });

  async function submit(event?: SubmitEvent) {
    event?.preventDefault();
    if (!name.trim()) {
      error = "给这个实例起个名字吧";
      return;
    }
    busy = true;
    error = "";
    try {
      const detail = await api.createInstance(name.trim(), accent);
      onCreated(detail);
    } catch (cause) {
      error = errorText(cause);
    } finally {
      busy = false;
    }
  }
</script>

<Modal
  {open}
  title="新建实例"
  subtitle="每个实例都会拥有独立的 mods、存档、INI 与根目录层。"
  width="500px"
  {onClose}
>
  <form onsubmit={submit}>
    <div class={`create-preview accent-${accent}`}>
      <div class="preview-emblem"><Icon name="spark" size={21} /></div>
      <div>
        <strong>{name.trim() || "未命名实例"}</strong>
        <span>独立存档 · 独立 Mod · 独立配置</span>
      </div>
      <div class="preview-art"><RuneArt size={140} /></div>
    </div>

    <div class="form-row">
      <label class="field-label" for="instance-name">实例名称</label>
      <input
        id="instance-name"
        class="input"
        bind:value={name}
        maxlength="48"
        placeholder="例如：纯净档、整合包、测试环境"
        autofocus
      />
    </div>

    <div class="form-row">
      <span class="field-label">主题色</span>
      <div class="accent-picker">
        {#each ACCENTS as item}
          <button
            type="button"
            class="accent-swatch"
            class:selected={accent === item.id}
            style={`--swatch:${item.color};`}
            title={item.label}
            aria-label={item.label}
            onclick={() => (accent = item.id)}
          ></button>
        {/each}
      </div>
    </div>

    {#if error}
      <div class="notice-strip danger" style="margin-bottom:16px;">
        <Icon name="alert" size={16} /><span>{error}</span>
      </div>
    {/if}

    <div class="form-actions">
      <button type="button" class="btn" onclick={onClose} disabled={busy}>取消</button>
      <button type="submit" class="btn btn-primary" disabled={busy}>
        {#if busy}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
        创建实例
      </button>
    </div>
  </form>
</Modal>
