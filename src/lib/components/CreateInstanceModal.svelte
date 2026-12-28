<script lang="ts">
  import { ACCENTS, type Accent, type InstanceDetail } from "../types";
  import { api, errorText } from "../api";
  import { accentLabel, t } from "../i18n.svelte";
  import Modal from "./Modal.svelte";
  import Icon from "./Icon.svelte";
  import RuneArt from "./RuneArt.svelte";

  type Props = {
    open: boolean;
    onClose: () => void;
    onCreated: (detail: InstanceDetail, saveMode: string) => void;
  };
  let { open, onClose, onCreated }: Props = $props();

  let name = $state("");
  let accent = $state<Accent>("frost");
  let saveMode = $state<"new" | "copy" | "mirror">("new");
  let busy = $state(false);
  let error = $state("");

  $effect(() => {
    if (open) {
      name = "";
      accent = "frost";
      saveMode = "new";
      busy = false;
      error = "";
    }
  });

  async function submit(event?: SubmitEvent) {
    event?.preventDefault();
    if (!name.trim()) {
      error = t("给这个实例起个名字吧");
      return;
    }
    busy = true;
    error = "";
    try {
      const detail = await api.createInstance(name.trim(), accent, saveMode);
      onCreated(detail, saveMode);
    } catch (cause) {
      error = errorText(cause);
    } finally {
      busy = false;
    }
  }
</script>

<Modal
  {open}
  title={t("新建实例")}
  subtitle={t("每个实例都会拥有独立的 mods、存档、INI 与根目录层。")}
  width="540px"
  {onClose}
>
  <form onsubmit={submit}>
    <div class={`create-preview accent-${accent}`}>
      <div class="preview-emblem"><Icon name="spark" size={21} /></div>
      <div>
        <strong>{name.trim() || t("未命名实例")}</strong>
        <span>
          {saveMode === "mirror"
            ? t("Steam 云同步 · 独立 Mod · 独立配置")
            : saveMode === "copy"
              ? t("沿用 Steam 云存档 · 独立 Mod · 独立配置")
              : t("从新存档开始 · 独立 Mod · 独立配置")}
        </span>
      </div>
      <div class="preview-art"><RuneArt size={140} /></div>
    </div>

    <div class="form-row">
      <label class="field-label" for="instance-name">{t("实例名称")}</label>
      <input
        id="instance-name"
        class="input"
        bind:value={name}
        maxlength="48"
        placeholder={t("例如：纯净档、整合包、测试环境")}
        autofocus
      />
    </div>

    <div class="form-row">
      <span class="field-label">{t("主题色")}</span>
      <div class="accent-picker">
        {#each ACCENTS as item}
          <button
            type="button"
            class={`accent-swatch${accent === item.id ? " selected" : ""}`}
            style={`--swatch:${item.color};`}
            title={accentLabel(item.id)}
            aria-label={accentLabel(item.id)}
            onclick={() => (accent = item.id)}
          ></button>
        {/each}
      </div>
    </div>

    <div class="form-row">
      <span class="field-label">{t("存档来源")}</span>
      <div class="save-choices" role="radiogroup" aria-label={t("存档来源")}>
        <button
          type="button"
          class={`save-choice${saveMode === "new" ? " selected" : ""}`}
          role="radio"
          aria-checked={saveMode === "new"}
          onclick={() => (saveMode = "new")}
        >
          <span class="save-choice-icon"><Icon name="file" size={17} /></span>
          <span class="save-choice-copy">
            <strong>{t("新存档")}</strong>
            <small>{t("从空存档开始，适合全新角色或纯净体验。")}</small>
          </span>
          <span class={`save-choice-radio${saveMode === "new" ? " on" : ""}`}></span>
        </button>
        <button
          type="button"
          class={`save-choice${saveMode === "copy" ? " selected" : ""}`}
          role="radio"
          aria-checked={saveMode === "copy"}
          onclick={() => (saveMode = "copy")}
        >
          <span class="save-choice-icon"><Icon name="database" size={17} /></span>
          <span class="save-choice-copy">
            <strong>{t("沿用 Steam 云存档")}</strong>
            <small>{t("在创建时复制本机已与 Steam 云同步的 Skyrim SE 存档到新实例，不修改原存档。")}</small>
          </span>
          <span class={`save-choice-radio${saveMode === "copy" ? " on" : ""}`}></span>
        </button>
        <button
          type="button"
          class={`save-choice${saveMode === "mirror" ? " selected" : ""}`}
          role="radio"
          aria-checked={saveMode === "mirror"}
          onclick={() => (saveMode = "mirror")}
        >
          <span class="save-choice-icon"><Icon name="globe" size={17} /></span>
          <span class="save-choice-copy">
            <strong>{t("使用 Steam 云同步")}</strong>
            <small>{t("实例存档与 Steam 云存档双向镜像，会改写 Steam 云存档：启动前拉取，退出后写回。")}</small>
          </span>
          <span class={`save-choice-radio${saveMode === "mirror" ? " on" : ""}`}></span>
        </button>
      </div>
      <p class="save-source-hint">
        {saveMode === "mirror"
          ? t("“使用 Steam 云同步”会实际改写 Steam 云存档：启动前用云端较新的存档覆盖实例同名存档，退出后用实例较新的存档覆盖云端同名存档。在实例中删除存档不会删除云存档，下次启动会重新拉回。")
          : saveMode === "copy"
            ? t("“沿用 Steam 云存档”只会在创建实例时把本机 Documents\\My Games\\Skyrim Special Edition\\Saves 中已同步的存档复制到该实例，原存档不会被修改；之后实例的存档独立保存在本地，不会自动回写 Steam 云。")
            : t("“新存档”从空存档开始；实例的存档独立保存在本地，不会读写 Steam 云存档目录。")}
      </p>
    </div>

    {#if error}
      <div class="notice-strip danger" style="margin-bottom:16px;">
        <Icon name="alert" size={16} /><span>{error}</span>
      </div>
    {/if}

    <div class="form-actions">
      <button type="button" class="btn" onclick={onClose} disabled={busy}>{t("取消")}</button>
      <button type="submit" class="btn btn-primary" disabled={busy}>
        {#if busy}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
        {t("创建实例")}
      </button>
    </div>
  </form>
</Modal>

<style>
  .save-choices {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .save-choice {
    display: flex;
    align-items: center;
    gap: 11px;
    width: 100%;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: 12px;
    background: var(--surface-soft);
    color: var(--muted);
    text-align: left;
    transition:
      border-color 0.18s ease,
      background 0.18s ease,
      color 0.18s ease,
      transform 0.18s var(--ease-out);
  }

  .save-choice:hover {
    border-color: var(--border-strong);
    color: var(--text);
    transform: translateY(-1px);
  }

  .save-choice.selected {
    border-color: rgba(var(--gold-rgb), 0.5);
    background: rgba(var(--gold-rgb), 0.08);
    color: var(--text);
    box-shadow: inset 0 0 0 1px rgba(var(--gold-rgb), 0.14);
  }

  .save-choice-icon {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    flex: 0 0 auto;
    border-radius: 10px;
    color: var(--gold);
    background: var(--surface-soft);
  }

  .save-choice.selected .save-choice-icon {
    background: rgba(var(--gold-rgb), 0.12);
  }

  .save-choice-copy {
    flex: 1;
    min-width: 0;
  }

  .save-choice-copy strong {
    display: block;
    font-size: 12.5px;
    font-weight: 600;
  }

  .save-choice-copy small {
    display: block;
    margin-top: 2px;
    color: var(--muted-2);
    font-size: 11px;
    line-height: 1.55;
  }

  .save-choice-radio {
    width: 16px;
    height: 16px;
    flex: 0 0 auto;
    border: 1.5px solid var(--border-strong);
    border-radius: 50%;
    transition: border-color 0.18s ease, box-shadow 0.18s ease;
  }

  .save-choice-radio.on {
    border-color: var(--gold);
    box-shadow: inset 0 0 0 3.5px var(--surface-solid);
    background: var(--gold);
  }

  .save-source-hint {
    margin: 8px 0 0;
    color: var(--muted-2);
    font-size: 10.5px;
    line-height: 1.65;
  }

  .save-source-hint code {
    padding: 1px 4px;
    border-radius: 4px;
    background: var(--surface-soft);
    color: var(--muted);
    font-family: "Cascadia Code", Consolas, monospace;
    font-size: 10px;
    word-break: break-all;
  }
</style>
