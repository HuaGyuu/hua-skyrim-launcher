<script lang="ts">
  import { onMount } from "svelte";
  import type { StorageCleanupResult, StorageInstanceUsage, StorageUsage } from "../types";
  import { api, errorText } from "../api";
  import { formatBytes } from "../format";
  import { t } from "../i18n.svelte";
  import { toast } from "../toast.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  type Props = {
    onOpenInstance: (id: string) => void;
  };
  let { onOpenInstance }: Props = $props();

  type PendingKind = "translation" | "temp" | "logs" | "backups" | "conflict";
  type Pending = {
    kind: PendingKind;
    instanceId?: string;
    name?: string;
    bytes?: number;
    count?: number;
  };

  let usage = $state<StorageUsage | null>(null);
  let loading = $state(true);
  let error = $state("");
  let busy = $state("");
  let pending = $state<Pending | null>(null);
  let confirming = $state(false);
  let expanded = $state<Record<string, boolean>>({});

  async function load(initial = false) {
    if (initial) loading = true;
    try {
      usage = await api.getStorageUsage();
      error = "";
    } catch (err) {
      if (initial) error = errorText(err);
      else toast.error(errorText(err), t("读取空间占用失败"));
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    void load(true);
  });

  async function openDataFolder() {
    try {
      await api.openDataFolder();
    } catch (err) {
      toast.error(errorText(err));
    }
  }

  type Breakdown = {
    key: string;
    label: string;
    bytes: number;
    cls: string;
    pct: number;
  };

  function parts(item: StorageInstanceUsage): Breakdown[] {
    const total = item.totalBytes;
    const rows: [string, string, number, string][] = [
      ["mods", t("Mod"), item.modsBytes, "mods"],
      ["saves", t("存档"), item.savesBytes, "saves"],
      ["backups", t("存档备份"), item.backupsBytes, "backups"],
      ["logs", t("日志"), item.logsBytes, "logs"],
      ["overwrite", t("覆盖层"), item.overwriteBytes, "overwrite"],
      ["config", t("配置"), item.configBytes, "config"],
      ["other", t("其他"), item.otherBytes + item.conflictCacheBytes, "other"]
    ];
    return rows.map(([key, label, bytes, cls]) => ({
      key,
      label,
      bytes,
      cls,
      pct: total > 0 ? (bytes / total) * 100 : 0
    }));
  }

  function actionKey(p: Pending): string {
    return `${p.kind}:${p.instanceId ?? ""}`;
  }

  function pendingTitle(p: Pending): string {
    switch (p.kind) {
      case "translation":
        return t("清除翻译缓存");
      case "temp":
        return t("清理临时文件");
      case "logs":
        return t("清理日志");
      case "backups":
        return t("清理自动备份");
      default:
        return t("清理冲突缓存");
    }
  }

  function pendingMessage(p: Pending): string {
    switch (p.kind) {
      case "translation":
        return t("将删除本地翻译缓存（{0}），之后翻译会重新请求引擎；不会影响已安装的 Mod 与设置。", [
          formatBytes(p.bytes ?? 0)
        ]);
      case "temp":
        return t("将删除数据目录 downloads-tmp 中的残留临时文件（{0}）。", [
          formatBytes(p.bytes ?? 0)
        ]);
      case "logs":
        return t("将删除实例「{0}」的全部日志与 SKSE 日志快照（{1}），不会影响 Mod、存档与备份。", [
          p.name ?? "",
          formatBytes(p.bytes ?? 0)
        ]);
      case "backups":
        return t("将删除实例「{0}」的 {1} 份自动存档备份（{2}）。手动备份会保留。", [
          p.name ?? "",
          p.count ?? 0,
          formatBytes(p.bytes ?? 0)
        ]);
      default:
        return t("将删除实例「{0}」的冲突扫描缓存（{1}），下次打开 Mod 页时会重新扫描。", [
          p.name ?? "",
          formatBytes(p.bytes ?? 0)
        ]);
    }
  }

  async function runCleanup() {
    const action = pending;
    if (!action || confirming) return;
    confirming = true;
    busy = actionKey(action);
    try {
      let result: StorageCleanupResult;
      switch (action.kind) {
        case "translation":
          result = await api.clearStorageTranslationCache();
          break;
        case "temp":
          result = await api.clearTempFiles();
          break;
        case "logs":
          result = await api.clearInstanceLogs(action.instanceId!);
          break;
        case "backups":
          result = await api.clearAutoBackups(action.instanceId!);
          break;
        default:
          result = await api.clearConflictCache(action.instanceId!);
      }
      usage = result.usage;
      pending = null;
      if (result.freedBytes > 0) {
        toast.success(t("已释放 {0}", [formatBytes(result.freedBytes)]), t("清理完成"));
      } else {
        toast.info(t("没有可清理的内容"), t("清理完成"));
      }
    } catch (err) {
      toast.error(errorText(err), t("清理失败"));
    } finally {
      confirming = false;
      busy = "";
    }
  }
</script>

<div class="page storage-page">
  <div class="page-head">
    <div>
      <div class="eyebrow">STORAGE</div>
      <h1 class="page-title">{t("空间占用")}</h1>
      <p class="page-subtitle">
        {t("统计数据目录、各实例与 Mod 的磁盘占用，并清理日志、自动备份与缓存。")}
      </p>
    </div>
    <div class="head-actions">
      {#if usage}
        <button class="btn btn-sm" onclick={() => void openDataFolder()}>
          <Icon name="folder" size={14} />{t("打开数据目录")}
        </button>
      {/if}
      <button class="btn btn-sm" onclick={() => void load(false)} disabled={loading}>
        {#if loading}
          <span class="spinner" style="width:13px;height:13px;"></span>
        {:else}
          <Icon name="refresh" size={14} />
        {/if}
        {t("刷新")}
      </button>
    </div>
  </div>

  {#if loading && !usage}
    <section class="panel panel-pad storage-state">
      <span class="spinner" style="width:22px;height:22px;"></span>
      <p>{t("正在统计磁盘占用…")}</p>
    </section>
  {:else if error && !usage}
    <section class="panel panel-pad storage-state">
      <div class="state-icon danger"><Icon name="alert" size={22} /></div>
      <strong>{t("无法读取空间占用")}</strong>
      <p>{error}</p>
      <button class="btn" onclick={() => void load(true)}><Icon name="refresh" size={14} />{t("重试")}</button>
    </section>
  {:else if usage}
    <div class="summary-grid">
      <section class="panel panel-pad total-card">
        <div class="eyebrow">TOTAL USAGE</div>
        <div class="total-value">{formatBytes(usage.totalBytes)}</div>
        <div class="total-label">{t("数据目录总占用")}</div>
        <div class="total-path" title={usage.root}>{usage.root}</div>
      </section>
      <div class="stat-grid">
        <div class="panel stat-tile">
          <span>{t("实例数据")}</span>
          <strong>{formatBytes(usage.instancesBytes)}</strong>
          <small>{t("{0} 个实例", [usage.instances.length])}</small>
        </div>
        <div class="panel stat-tile">
          <span>{t("运行时")}</span>
          <strong>{formatBytes(usage.runtimeBytes)}</strong>
          <small>{t("USVFS 助手与运行库")}</small>
        </div>
        <div class="panel stat-tile">
          <span>{t("翻译缓存")}</span>
          <strong>{formatBytes(usage.cacheBytes)}</strong>
          <small>{t("可随时清除")}</small>
        </div>
        <div class="panel stat-tile">
          <span>{t("临时文件")}</span>
          <strong>{formatBytes(usage.tempBytes)}</strong>
          <small>{t("downloads-tmp 残留")}</small>
        </div>
        <div class="panel stat-tile">
          <span>{t("其他文件")}</span>
          <strong>{formatBytes(usage.otherBytes)}</strong>
          <small>{t("配置、收藏夹等")}</small>
        </div>
      </div>
    </div>

    <section class="panel panel-pad section-panel">
      <div class="section-title">
        <h3>{t("全局清理")}</h3>
      </div>
      <div class="cleanup-row">
        <div class="cleanup-icon"><Icon name="globe" size={18} /></div>
        <div class="cleanup-copy">
          <strong>{t("翻译缓存")}</strong>
          <p>{t("翻译缓存用于已翻译的 Mod 名称与简介，清除后下次翻译会重新请求引擎。")}</p>
        </div>
        <span class="cleanup-size">{formatBytes(usage.cacheBytes)}</span>
        <button
          class="btn btn-sm"
          onclick={() => (pending = { kind: "translation", bytes: usage!.cacheBytes })}
          disabled={busy !== "" || usage.cacheBytes === 0}
        >
          {t("清除翻译缓存")}
        </button>
      </div>
      <div class="cleanup-row">
        <div class="cleanup-icon"><Icon name="trash" size={18} /></div>
        <div class="cleanup-copy">
          <strong>{t("临时文件")}</strong>
          <p>{t("下载中断留下的残留文件，可以安全清理。")}</p>
        </div>
        <span class="cleanup-size">{formatBytes(usage.tempBytes)}</span>
        <button
          class="btn btn-sm"
          onclick={() => (pending = { kind: "temp", bytes: usage!.tempBytes })}
          disabled={busy !== "" || usage.tempBytes === 0}
        >
          {t("清理临时文件")}
        </button>
      </div>
    </section>

    <div class="section-head">
      <h3>{t("实例占用")}</h3>
      <span class="tag">{t("{0} 个实例", [usage.instances.length])}</span>
    </div>

    {#if usage.instances.length === 0}
      <section class="panel panel-pad empty-panel">
        <Icon name="package" size={26} />
        <p>{t("还没有实例。创建实例后可以在这里查看它的磁盘占用。")}</p>
      </section>
    {/if}

    {#each usage.instances as item (item.id)}
      <section class="panel panel-pad instance-card">
        <div class="inst-head">
          <div class="inst-title">
            <button class="inst-name" onclick={() => onOpenInstance(item.id)} title={t("打开实例")}>
              {item.name}
            </button>
            {#if item.running}
              <span class="tag gold">{t("运行中")}</span>
            {/if}
            <span class="tag">{t("{0} 个 Mod", [item.modCount])}</span>
            <span class="tag">{t("{0} 个存档", [item.saveCount])}</span>
            {#if item.backupCount > 0}
              <span class="tag">{t("备份 {0} 份", [item.backupCount])}</span>
            {/if}
          </div>
          <div class="inst-total">{formatBytes(item.totalBytes)}</div>
        </div>

        <div class="usage-bar" aria-hidden="true">
          {#each parts(item) as part (part.key)}
            {#if part.bytes > 0}
              <span
                class={`seg seg-${part.cls}`}
                style={`width:${part.pct}%`}
                title={`${part.label} · ${formatBytes(part.bytes)}`}
              ></span>
            {/if}
          {/each}
        </div>
        <div class="usage-legend">
          {#each parts(item) as part (part.key)}
            <div class={`legend-item${part.bytes === 0 ? " zero" : ""}`}>
              <span class={`dot dot-${part.cls}`}></span>
              <span class="legend-label">{part.label}</span>
              <span class="legend-value">{formatBytes(part.bytes)}</span>
            </div>
          {/each}
        </div>

        <div class="inst-actions">
          <button
            class="btn btn-sm"
            onclick={() => (pending = { kind: "logs", instanceId: item.id, name: item.name, bytes: item.logsBytes })}
            disabled={busy !== "" || item.running || item.logsBytes === 0}
            title={item.running ? t("游戏运行中，退出后可清理") : undefined}
          >
            <Icon name="trash" size={13} />{t("清理日志")}
          </button>
          <button
            class="btn btn-sm"
            onclick={() => (pending = { kind: "backups", instanceId: item.id, name: item.name, bytes: item.backupsBytes, count: item.autoBackupCount })}
            disabled={busy !== "" || item.running || item.autoBackupCount === 0}
            title={item.running ? t("游戏运行中，退出后可清理") : undefined}
          >
            <Icon name="trash" size={13} />{t("清理自动备份")}
          </button>
          <button
            class="btn btn-sm"
            onclick={() => (pending = { kind: "conflict", instanceId: item.id, name: item.name, bytes: item.conflictCacheBytes })}
            disabled={busy !== "" || item.conflictCacheBytes === 0}
          >
            <Icon name="refresh" size={13} />{t("清理冲突缓存")}
          </button>
        </div>

        {#if item.modSizes.length > 0}
          <div class="mod-usage">
            <div class="mod-usage-head">
              <span>{t("占用最大的 Mod")}</span>
              <span class="muted">{t("共 {0} 个 Mod", [item.modCount])}</span>
            </div>
            {#each (expanded[item.id] ? item.modSizes : item.modSizes.slice(0, 5)) as mod (mod.id)}
              <div class="mod-usage-row">
                <span class="mod-usage-name" title={mod.name}>{mod.name}</span>
                {#if !mod.enabled}<span class="tag">{t("已禁用")}</span>{/if}
                <span class="mod-usage-size">{formatBytes(mod.bytes)}</span>
              </div>
            {/each}
            {#if item.modSizes.length > 5}
              <button
                class="link-button"
                onclick={() => (expanded = { ...expanded, [item.id]: !expanded[item.id] })}
              >
                {expanded[item.id] ? t("收起") : t("显示全部 {0} 个 Mod", [item.modSizes.length])}
              </button>
            {/if}
          </div>
        {/if}
      </section>
    {/each}
  {/if}
</div>

<Modal
  open={pending !== null}
  title={pending ? pendingTitle(pending) : ""}
  width="480px"
  onClose={() => {
    if (!confirming) pending = null;
  }}
>
  {#if pending}
    <div class={`modal-icon-badge${pending.kind === "logs" || pending.kind === "backups" ? " danger" : ""}`}>
      <Icon name={pending.kind === "backups" || pending.kind === "logs" ? "alert" : "trash"} size={20} />
    </div>
    <p class="modal-copy">{pendingMessage(pending)}</p>
    <div class="form-actions" style="margin-top:20px;">
      <button class="btn" onclick={() => (pending = null)} disabled={confirming}>{t("取消")}</button>
      <button
        class={`btn ${pending.kind === "logs" || pending.kind === "backups" ? "btn-danger" : "btn-primary"}`}
        onclick={() => void runCleanup()}
        disabled={confirming}
      >
        {#if confirming}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
        {confirming ? t("正在清理…") : t("确认清理")}
      </button>
    </div>
  {/if}
</Modal>

<style>
  .head-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }

  .storage-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    min-height: 280px;
    text-align: center;
  }

  .storage-state p {
    max-width: 520px;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.6;
    overflow-wrap: anywhere;
  }

  .storage-state strong {
    font-size: 15px;
    font-weight: 600;
  }

  .state-icon {
    display: grid;
    place-items: center;
    width: 46px;
    height: 46px;
    border-radius: 50%;
    background: rgba(var(--gold-rgb), 0.1);
    color: var(--gold-strong);
  }

  .summary-grid {
    display: grid;
    grid-template-columns: minmax(240px, 0.9fr) minmax(0, 1.6fr);
    gap: 14px;
    margin-bottom: 16px;
  }

  .total-card {
    display: flex;
    flex-direction: column;
    justify-content: center;
    min-height: 150px;
  }

  .total-value {
    margin-top: 8px;
    font-size: 34px;
    font-weight: 680;
    letter-spacing: -0.03em;
    line-height: 1.1;
  }

  .total-label {
    margin-top: 6px;
    color: var(--muted);
    font-size: 12px;
  }

  .total-path {
    margin-top: 10px;
    color: var(--muted-2);
    font-size: 11px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .stat-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(140px, 1fr));
    gap: 12px;
  }

  .stat-tile {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 14px 16px;
  }

  .stat-tile span {
    color: var(--muted);
    font-size: 11.5px;
  }

  .stat-tile strong {
    font-size: 19px;
    font-weight: 650;
    letter-spacing: -0.02em;
  }

  .stat-tile small {
    color: var(--muted-2);
    font-size: 10.5px;
  }

  .section-panel {
    margin-bottom: 22px;
  }

  .cleanup-row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 0;
    border-top: 1px solid var(--border);
  }

  .cleanup-row:first-of-type {
    border-top: none;
    padding-top: 2px;
  }

  .cleanup-icon {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    flex: 0 0 36px;
    border-radius: 10px;
    background: rgba(var(--gold-rgb), 0.09);
    color: var(--gold-strong);
  }

  .cleanup-copy {
    flex: 1;
    min-width: 0;
  }

  .cleanup-copy strong {
    display: block;
    font-size: 13px;
    font-weight: 600;
  }

  .cleanup-copy p {
    margin-top: 3px;
    color: var(--muted);
    font-size: 11.5px;
    line-height: 1.55;
  }

  .cleanup-size {
    flex: 0 0 auto;
    color: var(--muted-2);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }

  .section-head {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 0 0 12px;
  }

  .section-head h3 {
    font-size: 15px;
    font-weight: 620;
  }

  .empty-panel {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    min-height: 180px;
    color: var(--muted);
    text-align: center;
    font-size: 12.5px;
  }

  .instance-card {
    margin-bottom: 14px;
  }

  .inst-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    flex-wrap: wrap;
  }

  .inst-title {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    min-width: 0;
  }

  .inst-name {
    padding: 0;
    border: none;
    background: none;
    color: var(--text);
    font-size: 16px;
    font-weight: 620;
    text-align: left;
    cursor: pointer;
  }

  .inst-name:hover {
    color: var(--gold-strong);
  }

  .inst-total {
    font-size: 18px;
    font-weight: 650;
    letter-spacing: -0.02em;
    font-variant-numeric: tabular-nums;
  }

  .usage-bar {
    display: flex;
    width: 100%;
    height: 9px;
    margin-top: 14px;
    border-radius: 6px;
    overflow: hidden;
    background: rgba(255, 255, 255, 0.05);
  }

  .seg {
    height: 100%;
    min-width: 2px;
  }

  .seg-mods, .dot-mods { background: #e3ad55; }
  .seg-saves, .dot-saves { background: #5a9fe6; }
  .seg-backups, .dot-backups { background: #9a7ff0; }
  .seg-logs, .dot-logs { background: #8b97a8; }
  .seg-overwrite, .dot-overwrite { background: #4fb7a5; }
  .seg-config, .dot-config { background: #e07c8e; }
  .seg-other, .dot-other { background: #6d7788; }

  .usage-legend {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(118px, 1fr));
    gap: 7px 12px;
    margin-top: 11px;
  }

  .legend-item {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    font-size: 11.5px;
  }

  .legend-item.zero {
    opacity: 0.48;
  }

  .dot {
    width: 8px;
    height: 8px;
    flex: 0 0 8px;
    border-radius: 3px;
  }

  .legend-label {
    color: var(--muted);
    white-space: nowrap;
  }

  .legend-value {
    margin-left: auto;
    color: var(--text);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .inst-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 14px;
  }

  .mod-usage {
    margin-top: 14px;
    padding-top: 12px;
    border-top: 1px solid var(--border);
  }

  .mod-usage-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    margin-bottom: 8px;
    font-size: 12px;
    font-weight: 600;
  }

  .mod-usage-head .muted {
    font-size: 11px;
    font-weight: 400;
  }

  .mod-usage-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 0;
    min-width: 0;
  }

  .mod-usage-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12px;
  }

  .mod-usage-size {
    flex: 0 0 auto;
    color: var(--muted);
    font-size: 11.5px;
    font-variant-numeric: tabular-nums;
  }

  .link-button {
    margin-top: 6px;
    padding: 0;
    border: none;
    background: none;
    color: var(--gold-strong);
    font-size: 11.5px;
    cursor: pointer;
  }

  .link-button:hover {
    text-decoration: underline;
  }

  @media (max-width: 860px) {
    .summary-grid {
      grid-template-columns: 1fr;
    }

    .page-head {
      flex-direction: column;
      align-items: flex-start;
    }

    .cleanup-row {
      flex-wrap: wrap;
    }

    .cleanup-copy {
      flex-basis: calc(100% - 60px);
    }
  }
</style>
