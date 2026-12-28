<script lang="ts">
  import type { Accent, InstanceDetail } from "../types";
  import { ACCENTS } from "../types";
  import { api, errorText } from "../api";
  import { accentLabel, t } from "../i18n.svelte";
  import { toast } from "../toast.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  type Props = {
    detail: InstanceDetail;
    onUpdate: (detail: InstanceDetail) => void;
    onDeleted: () => void;
    onOpenLog: () => void;
  };
  let { detail, onUpdate, onDeleted, onOpenLog }: Props = $props();

  let name = $state(detail.summary.name);
  let accent = $state<Accent>((detail.summary.accent as Accent) || "frost");
  let savedId = $state(detail.summary.id);
  let saving = $state(false);
  let deleteOpen = $state(false);
  let deleting = $state(false);

  $effect(() => {
    if (detail.summary.id !== savedId) {
      savedId = detail.summary.id;
      name = detail.summary.name;
      accent = (detail.summary.accent as Accent) || "frost";
    }
  });

  async function save() {
    if (!name.trim()) {
      toast.error(t("实例名称不能为空"));
      return;
    }
    saving = true;
    try {
      const updated = await api.updateInstance(detail.summary.id, name.trim(), accent);
      onUpdate(updated);
      toast.success(t("实例设置已保存"));
    } catch (error) {
      toast.error(errorText(error), t("保存失败"));
    } finally {
      saving = false;
    }
  }

  async function openRoot() {
    try {
      await api.openInstanceFolder(detail.summary.id);
    } catch (error) {
      toast.error(errorText(error));
    }
  }

  async function openSaves() {
    try {
      await api.openSavesFolder(detail.summary.id);
    } catch (error) {
      toast.error(errorText(error));
    }
  }

  async function deleteInstance() {
    deleting = true;
    try {
      await api.deleteInstance(detail.summary.id);
      deleteOpen = false;
      toast.success(t("已删除实例 {0}", [detail.summary.name]));
      onDeleted();
    } catch (error) {
      toast.error(errorText(error), t("删除失败"));
    } finally {
      deleting = false;
    }
  }
</script>

<div class="settings-grid">
  <section class="panel panel-pad">
    <div class="section-title"><h3>{t("实例外观")}</h3></div>
    <div class="form-row">
      <label class="field-label" for="edit-instance-name">{t("实例名称")}</label>
      <input id="edit-instance-name" class="input" bind:value={name} maxlength="48" />
    </div>
    <div class="form-row">
      <span class="field-label">{t("主题色")}</span>
      <div class="accent-picker">
        {#each ACCENTS as item}
          <button
            class={`accent-swatch${accent === item.id ? " selected" : ""}`}
            style={`--swatch:${item.color};`}
            title={accentLabel(item.id)}
            aria-label={accentLabel(item.id)}
            onclick={() => (accent = item.id)}
          ></button>
        {/each}
      </div>
    </div>
    <div class="form-actions">
      <button class="btn btn-primary" onclick={save} disabled={saving}>
        {#if saving}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
        {t("保存设置")}
      </button>
    </div>
  </section>

  <section class="panel panel-pad">
    <div class="section-title"><h3>{t("路径")}</h3></div>
    <div class="path-list">
      <div class="path-row">
        <span class="path-label">{t("实例")}</span>
        <span class="path-value" title={detail.paths.root}>{detail.paths.root}</span>
        <button
          class="btn-icon"
          onclick={openRoot}
          title={t("打开实例目录")}
          aria-label={t("打开实例目录")}
        >
          <Icon name="folder" size={15} />
        </button>
      </div>
      <div class="path-row">
        <span class="path-label">{t("存档")}</span>
        <span class="path-value" title={detail.paths.saves}>{detail.paths.saves}</span>
        <button
          class="btn-icon"
          onclick={openSaves}
          title={t("打开存档目录")}
          aria-label={t("打开存档目录")}
        >
          <Icon name="folder" size={15} />
        </button>
      </div>
      <div class="path-row">
        <span class="path-label">{t("日志")}</span>
        <span class="path-value" title={detail.paths.logs}>{detail.paths.logs}</span>
        <button
          class="btn-icon"
          onclick={onOpenLog}
          title={t("查看日志")}
          aria-label={t("查看日志")}
        >
          <Icon name="eye" size={15} />
        </button>
      </div>
    </div>
    <button class="btn btn-sm" style="margin-top:12px;" onclick={onOpenLog}>
      <Icon name="file" size={14} />{t("查看最近启动日志")}
    </button>
  </section>
</div>

<div class="danger-zone">
  <h4>{t("危险区域")}</h4>
  <p>
    {t("删除实例会同时删除该实例的 mods、存档、配置、日志与备份。共享游戏本体不会被删除，其他实例也不受影响。")}
  </p>
  <button class="btn btn-danger btn-sm" onclick={() => (deleteOpen = true)}>
    <Icon name="trash" size={14} />{t("删除这个实例")}
  </button>
</div>

<Modal
  open={deleteOpen}
  title={t("删除实例")}
  width="470px"
  onClose={() => {
    if (!deleting) deleteOpen = false;
  }}
>
  <div class="modal-icon-badge danger"><Icon name="alert" size={20} /></div>
  <div class="modal-copy">
    {t("确定要永久删除 ")}<strong>{detail.summary.name}</strong>{t(" 吗？")}<br />
    {t("该实例的 Mod、存档、INI、配置与备份都会被删除，且无法撤销。")}
  </div>
  <div class="form-actions" style="margin-top:20px;">
    <button class="btn" onclick={() => (deleteOpen = false)} disabled={deleting}>
      {t("取消")}
    </button>
    <button class="btn btn-danger" onclick={deleteInstance} disabled={deleting}>
      {#if deleting}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
      {t("确认删除")}
    </button>
  </div>
</Modal>
