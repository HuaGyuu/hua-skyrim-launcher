<script lang="ts">
  import { untrack } from "svelte";
  import type { SaveDetail } from "../types";
  import { api, errorText } from "../api";
  import { formatDateTime } from "../format";
  import { t } from "../i18n.svelte";
  import Icon from "./Icon.svelte";
  import SaveSnapshot from "./SaveSnapshot.svelte";

  type Props = {
    instanceId: string;
    instanceName: string;
    accent: string;
    fileName: string;
    onBack: () => void;
    onOpenInstance: () => void;
  };
  let { instanceId, instanceName, accent, fileName, onBack, onOpenInstance }: Props = $props();

  let saveDetail = $state<SaveDetail | null>(null);
  let loading = $state(true);
  let error = $state("");
  let request = 0;

  const accentClass = $derived(`accent-${accent || "frost"}`);
  const saveTime = $derived(saveDetail ? (saveDetail.writtenAt ?? saveDetail.modifiedAt) : 0);

  async function load(id: string, name: string, reset: boolean) {
    const token = ++request;
    if (reset) {
      saveDetail = null;
      error = "";
    }
    loading = true;
    try {
      const data = await api.getSaveDetail(id, name);
      if (token !== request) return;
      saveDetail = data;
      error = "";
    } catch (err) {
      if (token !== request) return;
      error = errorText(err);
    } finally {
      if (token === request) loading = false;
    }
  }

  $effect(() => {
    const id = instanceId;
    const name = fileName;
    untrack(() => void load(id, name, true));
  });
</script>

<div class={`page save-detail-page ${accentClass}`}>
  <div class="save-detail-top">
    <button class="back-button" onclick={onBack}>
      <Icon name="back" size={15} />
      {t("返回存档列表")}
    </button>
  </div>

  <div class="save-detail-head">
    <div class="save-detail-heading">
      <div class="eyebrow">SAVE DETAIL</div>
      <h1 class="page-title">{t("存档详情")}</h1>
      <p class="page-subtitle" title={fileName}>{instanceName} · {fileName}</p>
    </div>
    <button class="btn" onclick={onOpenInstance}>
      <Icon name="package" size={15} />
      {t("进入实例")}
    </button>
  </div>

  {#if loading && !saveDetail}
    <section class="save-panel save-detail-panel save-detail-state">
      <span class="spinner" style="width: 22px; height: 22px;"></span>
      <p>{t("正在读取存档详情…")}</p>
    </section>
  {:else if error}
    <section class="save-panel save-detail-panel save-detail-state">
      <div class="save-empty-icon danger"><Icon name="alert" size={24} /></div>
      <strong>{t("无法读取这个存档")}</strong>
      <p>{error}</p>
      <div class="save-detail-state-actions">
        <button class="btn" onclick={() => void load(instanceId, fileName, true)}>
          <Icon name="refresh" size={14} />{t("重试")}
        </button>
        <button class="btn" onclick={onBack}>{t("返回存档列表")}</button>
      </div>
    </section>
  {:else if saveDetail}
    <section class="save-panel save-detail-panel">
      <div class="save-panel-head">
        <div>
          <div class="eyebrow">SAVE SUMMARY</div>
          <h2 class="save-panel-title">{t("存档摘要")}</h2>
        </div>
        <div class="save-panel-tools">
          <span class="save-panel-time" title={formatDateTime(saveTime)}>
            <Icon name="clock" size={13} />{formatDateTime(saveTime)}
          </span>
          <button
            class="btn-icon"
            onclick={() => void load(instanceId, fileName, false)}
            title={t("刷新")}
            aria-label={t("刷新")}
            disabled={loading}
          >
            <span class={`save-refresh${loading ? " spinning" : ""}`}>
              <Icon name="refresh" size={14} />
            </span>
          </button>
        </div>
      </div>
      <SaveSnapshot {saveDetail} detailed />
    </section>
  {/if}
</div>

<style>
  .save-detail-top {
    display: flex;
  }

  .save-detail-head {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 20px;
    margin: 16px 0 22px;
  }

  .save-detail-heading {
    min-width: 0;
  }

  .save-detail-heading .page-subtitle {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .save-detail-panel {
    padding: clamp(22px, 2vw, 30px);
  }

  .save-detail-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    min-height: 300px;
    text-align: center;
  }

  .save-detail-state p {
    max-width: 520px;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.6;
    overflow-wrap: anywhere;
  }

  .save-detail-state strong {
    font-size: 15px;
    font-weight: 600;
  }

  .save-detail-state-actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 9px;
  }

  @media (max-width: 700px) {
    .save-detail-head {
      flex-direction: column;
      align-items: flex-start;
    }

    .save-detail-heading .page-subtitle {
      overflow-wrap: anywhere;
      white-space: normal;
    }
  }
</style>
