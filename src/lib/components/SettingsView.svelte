<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import type {
    BaseInfo,
    Dashboard,
    DataDirInfo,
    DownloadedUpdate,
    UpdateInfo,
    UpdateProgress
  } from "../types";
  import { api, errorText } from "../api";
  import { formatBytes, formatDateTime } from "../format";
  import { i18n, LOCALES, setLocale, t, type Locale } from "../i18n.svelte";
  import { runtime } from "../runtime.svelte";
  import { launchFx, LAUNCH_FX_STYLES } from "../launchFx.svelte";
  import { toast } from "../toast.svelte";
  import {
    theme,
    THEME_MODES,
    THEME_ACCENTS,
    themeModeLabel,
    themeModeHint,
    themeAccentLabel
  } from "../theme.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";
  import BaseScanButton from "./BaseScanButton.svelte";

  type Props = {
    dashboard: Dashboard;
    onBaseChanged: () => void;
    onBaseRegistered: (info: BaseInfo) => void;
    onDataDirChanged: (dashboard: Dashboard) => void;
  };
  let { dashboard, onBaseChanged, onBaseRegistered, onDataDirChanged }: Props = $props();

  let busy = $state(false);
  const base = $derived(dashboard.base);
  const accentLabel = $derived(themeAccentLabel(theme.accent));
  let changingLocale = $state(false);

  // ---------- 数据目录 ----------
  let dataDirInfo = $state<DataDirInfo | null>(null);
  let dataDirError = $state("");
  let pendingDataDir = $state("");
  let showDataDirConfirm = $state(false);
  let migrating = $state(false);
  let snapshotKeepInput = $state("");
  let savingSnapshotKeep = $state(false);

  $effect(() => {
    snapshotKeepInput = String(dashboard.autoSnapshotKeep ?? 30);
  });

  async function saveSnapshotKeep() {
    const parsed = Number(snapshotKeepInput);
    if (!Number.isInteger(parsed) || parsed < 1 || parsed > 500) {
      toast.error(t("自动快照保留份数应为 1–500 的整数"));
      return;
    }
    savingSnapshotKeep = true;
    try {
      const next = await api.setAutoSnapshotKeep(parsed);
      onDataDirChanged(next);
      toast.success(t("已保存自动快照保留份数"));
    } catch (error) {
      toast.error(errorText(error), t("保存失败"));
    } finally {
      savingSnapshotKeep = false;
    }
  }
  const currentDataDir = $derived(dataDirInfo?.root ?? dashboard.dataRoot);
  const dataDirIsCustom = $derived(dataDirInfo?.isCustom ?? false);
  const anyRunning = $derived(runtime.status.running.length > 0);

  // ---------- 软件更新 ----------
  let checking = $state(false);
  let updateInfo = $state<UpdateInfo | null>(null);
  let updateError = $state("");
  let downloading = $state(false);
  let downloadProgress = $state<UpdateProgress | null>(null);
  let downloaded = $state<DownloadedUpdate | null>(null);
  let installing = $state(false);
  let disposed = false;
  let unlistenProgress: UnlistenFn | null = null;

  const downloadPercent = $derived(
    downloadProgress && downloadProgress.total > 0
      ? Math.min(100, Math.round((downloadProgress.downloaded / downloadProgress.total) * 100))
      : null
  );

  type ReleaseNoteBlock = { kind: "heading" | "subheading" | "bullet" | "text"; html: string };

  function escapeReleaseHtml(text: string): string {
    return text
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function releaseNoteInline(text: string): string {
    return escapeReleaseHtml(text)
      .replace(/`([^`]+)`/g, "<code>$1</code>")
      .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>");
  }

  function parseReleaseNotes(text: string): ReleaseNoteBlock[] {
    const blocks: ReleaseNoteBlock[] = [];
    for (const raw of text.replace(/\r\n?/g, "\n").split("\n")) {
      const line = raw.trim();
      if (!line) continue;
      if (line.startsWith("### ")) {
        blocks.push({ kind: "subheading", html: releaseNoteInline(line.slice(4)) });
      } else if (line.startsWith("## ")) {
        blocks.push({ kind: "heading", html: releaseNoteInline(line.slice(3)) });
      } else if (line.startsWith("# ")) {
        blocks.push({ kind: "heading", html: releaseNoteInline(line.slice(2)) });
      } else if (/^[-*] /.test(line)) {
        blocks.push({ kind: "bullet", html: releaseNoteInline(line.slice(2)) });
      } else {
        blocks.push({ kind: "text", html: releaseNoteInline(line) });
      }
    }
    return blocks;
  }

  const releaseNoteBlocks = $derived(
    updateInfo?.releaseNotes?.trim() ? parseReleaseNotes(updateInfo.releaseNotes.trim()) : []
  );

  onMount(() => {
    void loadDataDirInfo();
    void listen<UpdateProgress>("update-download-progress", (event) => {
      downloadProgress = event.payload;
    })
      .then((unlisten) => {
        if (disposed) unlisten();
        else unlistenProgress = unlisten;
      })
      .catch(() => {
        // 进度事件监听失败不影响下载本身；界面仍会在下载完成后刷新。
      });
  });

  onDestroy(() => {
    disposed = true;
    unlistenProgress?.();
    unlistenProgress = null;
  });

  async function changeLocale(locale: Locale) {
    if (locale === i18n.locale || changingLocale) return;
    changingLocale = true;
    try {
      await setLocale(locale);
      toast.success(t("界面语言已切换"));
    } catch (error) {
      toast.error(errorText(error), t("切换语言失败"));
    } finally {
      changingLocale = false;
    }
  }

  async function changeBase() {
    try {
      const path = await api.pickFolder();
      if (!path) return;
      busy = true;
      const info = await api.registerBase(path);
      toast.success(
        t("已登记本体：{0}", [info.gameVersion ?? "未知版本"])
      );
      onBaseChanged();
    } catch (error) {
      toast.error(errorText(error), t("无法登记本体"));
    } finally {
      busy = false;
    }
  }

  async function openBase() {
    try {
      await api.openBaseFolder();
    } catch (error) {
      toast.error(errorText(error));
    }
  }

  async function openData() {
    try {
      await api.openDataFolder();
    } catch (error) {
      toast.error(errorText(error));
    }
  }

  async function loadDataDirInfo() {
    try {
      dataDirInfo = await api.getDataDirInfo();
      dataDirError = "";
    } catch (error) {
      dataDirError = errorText(error);
    }
  }

  async function chooseDataDir() {
    if (anyRunning) {
      toast.info(
        t("有游戏正在运行，请先停止后再更改数据目录。"),
        t("无法更改")
      );
      return;
    }
    try {
      const path = await api.pickDataDir();
      if (!path) return;
      if (path === currentDataDir) {
        toast.info(t("所选目录与当前数据目录相同。"), t("无需更改"));
        return;
      }
      dataDirError = "";
      pendingDataDir = path;
      showDataDirConfirm = true;
    } catch (error) {
      toast.error(errorText(error), t("无法选择目录"));
    }
  }

  function resetDataDir() {
    if (anyRunning) {
      toast.info(
        t("有游戏正在运行，请先停止后再更改数据目录。"),
        t("无法更改")
      );
      return;
    }
    const fallback = dataDirInfo?.defaultRoot ?? "";
    if (!fallback) {
      toast.error(t("暂时无法确定默认数据目录。"), t("无法恢复"));
      return;
    }
    if (fallback === currentDataDir) {
      toast.info(t("当前已经位于默认数据目录。"), t("无需更改"));
      return;
    }
    dataDirError = "";
    pendingDataDir = fallback;
    showDataDirConfirm = true;
  }

  async function confirmDataDirChange() {
    if (migrating || !pendingDataDir) return;
    migrating = true;
    dataDirError = "";
    try {
      const result = await api.changeDataDir(pendingDataDir);
      showDataDirConfirm = false;
      pendingDataDir = "";
      await loadDataDirInfo();
      onDataDirChanged(result.dashboard);
      const extra = result.copied
        ? t("已复制 {0}。旧目录仍保留在 {1}，确认无误后可手动删除。", [formatBytes(result.copiedBytes), result.previousRoot])
        : t("目标目录中已有启动器数据，已直接切换。原目录 {0} 未被修改。", [result.previousRoot]);
      toast.success(
        t("数据目录已切换到 {0}。{1}", [result.dashboard.dataRoot, extra]),
        t("数据目录已更改")
      );
    } catch (error) {
      dataDirError = errorText(error);
      toast.error(dataDirError, t("更改数据目录失败"));
    } finally {
      migrating = false;
    }
  }

  function closeDataDirConfirm() {
    if (migrating) return;
    showDataDirConfirm = false;
    pendingDataDir = "";
  }

  function formatPublished(value: string): string {
    const time = Date.parse(value);
    return Number.isFinite(time) ? formatDateTime(time) : value || t("未知时间");
  }

  async function checkUpdate() {
    if (checking || downloading) return;
    checking = true;
    updateError = "";
    downloaded = null;
    downloadProgress = null;
    try {
      updateInfo = await api.checkUpdate();
      if (!updateInfo.hasUpdate) {
        toast.success(
          t("当前已是最新版本 v{0}", [updateInfo.currentVersion]),
          t("检查更新")
        );
      }
    } catch (error) {
      updateError = errorText(error);
      updateInfo = null;
      toast.error(updateError, t("检查更新失败"));
    } finally {
      checking = false;
    }
  }

  async function startDownload() {
    if (!updateInfo?.hasUpdate || downloading || !updateInfo.downloadUrl) return;
    if (!downloaded) {
      downloading = true;
      updateError = "";
      downloadProgress = { downloaded: 0, total: updateInfo.assetSize ?? 0 };
      try {
        const result = await api.downloadUpdate(updateInfo.latestVersion);
        downloaded = result;
        downloadProgress = {
          downloaded: result.sizeBytes,
          total: result.sizeBytes || (updateInfo.assetSize ?? 0)
        };
        toast.success(
          t("更新安装包已下载完成（{0}）", [formatBytes(result.sizeBytes)]),
          t("下载完成")
        );
      } catch (error) {
        updateError = errorText(error);
        toast.error(updateError, t("下载更新失败"));
        downloadProgress = null;
      } finally {
        downloading = false;
      }
    }
  }

  async function installDownloaded() {
    if (!downloaded || installing) return;
    installing = true;
    updateError = "";
    try {
      await api.installUpdate(downloaded.path);
      toast.info(
        t("安装程序已启动，启动器即将退出，请按安装向导完成更新。"),
        t("正在安装更新")
      );
    } catch (error) {
      installing = false;
      updateError = errorText(error);
      toast.error(updateError, t("无法启动安装程序"));
    }
  }

  async function openReleasePage() {
    try {
      await api.openReleasePage();
    } catch (error) {
      toast.error(errorText(error), t("无法打开浏览器"));
    }
  }

  function previewLaunchFx() {
    const sample = dashboard.instances[0];
    launchFx.preview({
      name: sample?.name ?? t("天际"),
      accent: sample?.accent,
      color: sample
        ? undefined
        : THEME_ACCENTS.find((item) => item.id === theme.accent)?.color
    });
  }
</script>

<div class="page">
  <div class="page-head">
    <div>
      <div class="eyebrow">PREFERENCES</div>
      <h1 class="page-title">{t("设置")}</h1>
      <p class="page-subtitle">
        {t("管理界面外观、界面语言、共享游戏本体、数据目录与启动器信息。")}
      </p>
    </div>
  </div>

  <section class="panel panel-pad appearance-panel">
    <div class="section-title">
      <h3>{t("外观主题")}</h3>
      <span class="tag gold">
        {theme.mode === "light" ? t("晴空") : t("夜幕")} · {accentLabel}
      </span>
    </div>
    <p class="appearance-hint">
      {t("调整界面明暗、强调色与界面语言，点击后立即生效并自动记住。")}
    </p>
    <div class="appearance-row">
      <div class="appearance-block">
        <span class="field-label">{t("界面模式")}</span>
        <div class="theme-modes">
          {#each THEME_MODES as mode (mode.id)}
            <button
              type="button"
              class="theme-mode"
              class:selected={theme.mode === mode.id}
              aria-pressed={theme.mode === mode.id}
              onclick={() => theme.setMode(mode.id)}
            >
              <span class={`theme-preview ${mode.id}`} aria-hidden="true">
                <span class="tp-side"></span>
                <span class="tp-card"></span>
                <span class="tp-accent"></span>
              </span>
              <span class="theme-mode-copy">
                <strong>{themeModeLabel(mode.id)}</strong>
                <small>{themeModeHint(mode.id)}</small>
              </span>
              {#if theme.mode === mode.id}
                <span class="theme-check"><Icon name="check" size={13} /></span>
              {/if}
            </button>
          {/each}
        </div>
      </div>
      <div class="appearance-block">
        <span class="field-label">{t("强调色")}</span>
        <div class="accent-choices">
          {#each THEME_ACCENTS as accent (accent.id)}
            <button
              type="button"
              class="accent-choice"
              class:selected={theme.accent === accent.id}
              aria-pressed={theme.accent === accent.id}
              title={themeAccentLabel(accent.id)}
              onclick={() => theme.setAccent(accent.id)}
            >
              <span class="accent-choice-dot" style={`--swatch:${accent.color};`}></span>
              <span>{themeAccentLabel(accent.id)}</span>
            </button>
          {/each}
        </div>
      </div>
    </div>
    <div class="appearance-row" style="margin-top:16px; grid-template-columns: 1fr;">
      <div class="appearance-block">
        <span class="field-label">{t("界面语言")}</span>
        <div class="accent-choices">
          {#each LOCALES as language (language.code)}
            <button
              type="button"
              class="accent-choice language-choice"
              class:selected={i18n.locale === language.code}
              aria-pressed={i18n.locale === language.code}
              onclick={() => void changeLocale(language.code)}
              disabled={changingLocale}
            >
              {language.label}
            </button>
          {/each}
        </div>
      </div>
    </div>
    <div class="appearance-row" style="margin-top:16px; grid-template-columns: 1fr;">
      <div class="appearance-block">
        <div class="launch-fx-head">
          <span class="field-label">{t("启动动画")}</span>
          <button
            class="btn btn-sm"
            type="button"
            onclick={previewLaunchFx}
            disabled={launchFx.style === "none"}
            title={launchFx.style === "none" ? t("已关闭启动动画") : t("预览动画")}
          >
            <Icon name="play" size={13} />{t("预览动画")}
          </button>
        </div>
        <div class="launch-fx-modes">
          {#each LAUNCH_FX_STYLES as item (item.id)}
            <button
              type="button"
              class="theme-mode launch-fx-mode"
              class:selected={launchFx.style === item.id}
              aria-pressed={launchFx.style === item.id}
              onclick={() => launchFx.setStyle(item.id)}
            >
              <span class={`launch-fx-preview ${item.id}`} aria-hidden="true">
                {#if item.id === "none"}
                  <span class="lfp-ring muted"></span>
                  <span class="lfp-slash"></span>
                {:else if item.id === "system"}
                  <span class="lfp-monitor"><Icon name="monitor" size={24} /></span>
                {:else}
                  <span class="lfp-ring"></span>
                  <span class="lfp-star"></span>
                {/if}
              </span>
              <span class="launch-fx-name">{t(item.label)}</span>
              {#if launchFx.style === item.id}
                <span class="theme-check"><Icon name="check" size={13} /></span>
              {/if}
            </button>
          {/each}
        </div>
        <p class="launch-fx-hint">
          {t("点击启动游戏时播放；选择「无动画」则不播放。暗色与亮色固定幕布配色，跟随系统会跟随启动器的「晴空 / 夜幕」模式，没有音效。")}
        </p>
      </div>
    </div>
  </section>

  <div class="settings-grid">
    <section class="panel panel-pad settings-base-card">
      <div class="section-title">
        <h3>{t("共享游戏本体")}</h3>
        <span class="tag" class:success={base?.valid} class:danger={base && !base.valid}>
          {base ? (base.valid ? t("可用") : t("不可用")) : t("未登记")}
        </span>
      </div>

      {#if base}
        <div class="settings-base-top">
          <div class="base-orb"><Icon name="shield" size={21} /></div>
          <div>
            <strong>Skyrim Special Edition</strong>
            <span>{base.path}</span>
          </div>
        </div>
        <div class="tag-row" style="display:flex; gap:7px; flex-wrap:wrap;">
          {#if base.gameVersion}
            <span class="tag gold">{t("版本 {0}", [base.gameVersion])}</span>
          {/if}
          {#if base.sksePresent}
            <span class="tag success">{t("SKSE 已就绪")}</span>
          {/if}
          <span class="tag">{t("{0} 个本体插件", [base.pluginCount])}</span>
        </div>
        {#if base.errors.length}
          <div class="notice-strip danger">
            <Icon name="alert" size={17} />
            <span>{base.errors.join(t("；"))}</span>
          </div>
        {/if}
        {#if base.warnings.length}
          <div class="notice-strip">
            <Icon name="info" size={17} />
            <span>{base.warnings.join("  ·  ")}</span>
          </div>
        {/if}
        <div class="form-actions">
          <button class="btn" onclick={openBase}><Icon name="folder" size={15} />{t("打开本体目录")}</button>
          <BaseScanButton
            label={t("自动扫描")}
            size="md"
            variant="soft"
            onregistered={onBaseRegistered}
          />
          <button class="btn btn-primary" onclick={changeBase} disabled={busy}>
            {#if busy}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
            {t("更换本体")}
          </button>
        </div>
      {:else}
        <p class="modal-copy">
          {t("还没有登记游戏本体。请选择一份已经准备好的 Skyrim Special Edition 目录。")}
        </p>
        <div class="form-actions">
          <BaseScanButton
            label={t("自动扫描游戏本体")}
            size="md"
            variant="primary"
            onregistered={onBaseRegistered}
          />
          <button class="btn" onclick={changeBase} disabled={busy}>
            <Icon name="folder" size={16} />{t("手动选择游戏本体")}
          </button>
        </div>
      {/if}
    </section>

      <section class="panel panel-pad">
        <div class="section-title">
          <h3>{t("数据目录")}</h3>
          <span class={`tag${dataDirIsCustom ? " gold" : ""}`}>
            {dataDirIsCustom ? t("自定义") : t("默认位置")}
          </span>
        </div>
        <p class="modal-copy data-dir-path" title={currentDataDir}>{currentDataDir}</p>
        {#if anyRunning}
          <p class="inline-hint">
            <Icon name="info" size={13} />
            {t("有游戏正在运行，停止后才能更改数据目录。")}
          </p>
        {/if}
        {#if dataDirError}
          <p class="inline-error">{dataDirError}</p>
        {/if}
        <div class="data-dir-actions">
          <button class="btn btn-sm" onclick={openData}>
            <Icon name="database" size={14} />{t("打开数据目录")}
          </button>
          <button class="btn btn-sm" onclick={chooseDataDir} disabled={anyRunning || migrating}>
            <Icon name="folder" size={14} />{t("更改数据目录")}
          </button>
          {#if dataDirIsCustom}
            <button class="btn btn-sm" onclick={resetDataDir} disabled={anyRunning || migrating}>
              <Icon name="refresh" size={14} />{t("恢复默认")}
            </button>
          {/if}
        </div>
      </section>

      <section class="panel panel-pad">
        <div class="section-title">
          <h3>{t("排序快照")}</h3>
        </div>
        <div class="form-row">
          <label class="field-label" for="global-snapshot-keep">{t("自动快照保留份数")}</label>
          <div style="display:flex; align-items:center; gap:8px;">
            <input
              id="global-snapshot-keep"
              class="input"
              type="number"
              min="1"
              max="500"
              style="max-width:160px;"
              bind:value={snapshotKeepInput}
            />
            <button class="btn btn-sm" onclick={() => void saveSnapshotKeep()} disabled={savingSnapshotKeep}>
              {#if savingSnapshotKeep}<span class="spinner" style="width:12px;height:12px;"></span>{/if}
              {t("保存")}
            </button>
          </div>
          <p class="muted" style="font-size:11.5px; margin-top:6px; line-height:1.6;">
            {t("每次 Mod 顺序或启用状态变化后自动留下的排序快照数量（默认 30）。单个实例的设置会优先于这个全局值。")}
          </p>
        </div>
      </section>

      <section class="panel panel-pad update-card">
        <div class="section-title">
          <h3>{t("软件更新")}</h3>
          <span class="tag">v{updateInfo?.currentVersion ?? dashboard.version}</span>
        </div>
        <p class="update-hint">
          {t("从 GitHub 最新 Release 检查更新，并可在应用内直接下载安装。")}
        </p>
        <div class="update-actions">
          <button
            class="btn btn-sm btn-primary"
            onclick={checkUpdate}
            disabled={checking || downloading}
          >
            {#if checking}
              <span class="spinner" style="width:13px;height:13px;"></span>
              {t("正在检查…")}
            {:else}
              <Icon name="refresh" size={14} />{t("检查更新")}
            {/if}
          </button>
          <button class="btn btn-sm" onclick={openReleasePage}>
            <Icon name="globe" size={14} />{t("打开发布页面")}
          </button>
        </div>

        {#if updateInfo}
          {#if updateInfo.hasUpdate}
            <div class="update-result">
              <div class="update-headline">
                <span class="tag success">{t("发现新版本 v{0}", [updateInfo.latestVersion])}</span>
                {#if updateInfo.assetSize}
                  <span class="tag">{formatBytes(updateInfo.assetSize)}</span>
                {/if}
              </div>
              <strong class="update-name">{updateInfo.releaseName || `v${updateInfo.latestVersion}`}</strong>
              <span class="update-date">{t("发布于 ")}{formatPublished(updateInfo.publishedAt)}</span>
              {#if releaseNoteBlocks.length > 0}
                <div class="release-notes-wrap">
                  <span class="release-notes-label">{t("更新内容")}</span>
                  <div class="release-notes">
                    {#each releaseNoteBlocks as block}
                      {#if block.kind === "heading"}
                        <p class="release-note-heading">{@html block.html}</p>
                      {:else if block.kind === "subheading"}
                        <p class="release-note-subheading">{@html block.html}</p>
                      {:else if block.kind === "bullet"}
                        <p class="release-note-bullet">{@html block.html}</p>
                      {:else}
                        <p class="release-note-text">{@html block.html}</p>
                      {/if}
                    {/each}
                  </div>
                </div>
              {/if}

              {#if downloaded}
                <div class="update-done">
                  <Icon name="check" size={14} />
                  <span>
                    {t("下载完成：{0}（{1}）", [downloaded.fileName, formatBytes(downloaded.sizeBytes)])}
                  </span>
                </div>
                <button
                  class="btn btn-primary btn-sm"
                  onclick={installDownloaded}
                  disabled={installing}
                >
                  {#if installing}
                    <span class="spinner" style="width:13px;height:13px;"></span>
                    {t("正在启动安装程序…")}
                  {:else}
                    <Icon name="download" size={14} />{t("安装更新并退出启动器")}
                  {/if}
                </button>
              {:else if updateInfo.downloadUrl}
                <button
                  class="btn btn-primary btn-sm"
                  onclick={startDownload}
                  disabled={downloading}
                >
                  {#if downloading}
                    <span class="spinner" style="width:13px;height:13px;"></span>
                    {t("正在下载…")}
                  {:else}
                    <Icon name="download" size={14} />{t("下载更新")}
                  {/if}
                </button>
                {#if downloading}
                  <div class="update-progress" aria-label={t("下载进度")}>
                    <div class="update-progress-track">
                      <span
                        class={`update-progress-fill${downloadPercent === null ? " indeterminate" : ""}`}
                        style={downloadPercent === null ? "" : `width: ${downloadPercent}%;`}
                      ></span>
                    </div>
                    <span class="update-progress-copy">
                      {#if downloadProgress}
                        {formatBytes(downloadProgress.downloaded)}{#if downloadProgress.total > 0}
                          / {formatBytes(downloadProgress.total)}{/if}
                        {#if downloadPercent !== null} · {downloadPercent}%{/if}
                      {:else}
                        {t("等待下载开始…")}
                      {/if}
                    </span>
                  </div>
                {/if}
              {:else}
                <p class="update-note">
                  {t("该版本没有可下载的安装包，请前往发布页面手动下载。")}
                </p>
                <button class="btn btn-sm" onclick={openReleasePage}>
                  <Icon name="globe" size={14} />{t("前往发布页面")}
                </button>
              {/if}
              {#if downloading}
                <p class="update-note">
                  {t("下载完成后可在应用内直接启动安装程序，启动器会自动退出。")}
                </p>
              {/if}
            </div>
          {:else}
            <p class="update-latest">
              <Icon name="check" size={14} />
              {t("已是最新版本")}
            </p>
          {/if}
        {/if}

        {#if updateError}
          <div class="inline-error">{updateError}</div>
        {/if}
        <p class="update-repo">GitHub：github.com/HuaGyuu/hua-skyrim-launcher</p>
      </section>

      <section class="panel panel-pad settings-about">
        <div class="section-title"><h3>{t("关于")}</h3><span class="tag">v{dashboard.version}</span></div>
        <div class="about-box">
          <p>
            {t("花际启动器（Hua Skyrim Launcher）是一个基于共享本体、按实例隔离 mod 与存档的 Skyrim Special Edition 启动器。")}
          </p>
          <p style="margin-top:8px;">
            {t("本项目以 ")}<strong>GPL-3.0-or-later</strong>{t(" 开源，源码位于 github.com/HuaGyuu/hua-skyrim-launcher。")}
          </p>
          <p style="margin-top:8px;">
            <strong>usvfs - User-Space Virtual File System, Copyright (C) Sebastian Herbord</strong><br />
            {t("USVFS 以 GPLv3 及第 7 条附加许可授权，源码：github.com/ModOrganizer2/usvfs")}
          </p>
          <p style="margin-top:8px;">
            {t("界面使用 Svelte / Tauri；压缩包解压使用 zip-rs 与 sevenz-rust2。")}
          </p>
        </div>
      </section>
  </div>
</div>

<Modal
  open={showDataDirConfirm}
  title={t("更改数据目录")}
  subtitle={t("复制现有数据并切换到新位置")}
  width="580px"
  onClose={closeDataDirConfirm}
>
  <div class="data-dir-confirm">
    <div class="dir-compare">
      <span class="field-label">{t("当前目录")}</span>
      <code>{currentDataDir}</code>
      <span class="field-label">{t("新目录")}</span>
      <code>{pendingDataDir}</code>
    </div>
    <ul class="data-dir-notes">
      <li>{t("会把当前数据目录中的所有实例、Mod、存档、日志与设置复制到新目录并切换。")}</li>
      <li>{t("旧目录会")}<strong>{t("原样保留")}</strong>{t("，确认新目录的数据无误后再自行删除。")}</li>
      <li>{t("请选择空目录，或已有启动器数据的目录；不要在数据目录内部选择。")}</li>
      <li>{t("游戏正在运行时不能更改数据目录。")}</li>
    </ul>
    {#if dataDirError}
      <div class="notice-strip danger" style="margin:10px 0 0;">
        <Icon name="alert" size={16} />
        <span>{dataDirError}</span>
      </div>
    {/if}
  </div>
  <div class="form-actions" style="margin-top:16px;">
    <button class="btn" onclick={closeDataDirConfirm} disabled={migrating}>{t("取消")}</button>
    <button class="btn btn-primary" onclick={confirmDataDirChange} disabled={migrating}>
      {#if migrating}
        <span class="spinner" style="width:14px;height:14px;"></span>
        {t("正在迁移…")}
      {:else}
        {t("开始迁移")}
      {/if}
    </button>
  </div>
</Modal>

<style>
  .settings-grid {
    align-items: stretch;
  }

  .settings-about {
    grid-column: 1 / -1;
  }

  .about-box {
    max-width: 820px;
  }

  .appearance-panel {
    margin-bottom: 16px;
  }

  .appearance-hint {
    margin: -4px 0 14px;
    color: var(--muted);
    font-size: 12px;
  }

  .appearance-row {
    display: grid;
    grid-template-columns: minmax(0, 1.15fr) minmax(0, 0.85fr);
    gap: 18px;
  }

  .appearance-block {
    display: flex;
    flex-direction: column;
    gap: 9px;
  }

  .theme-modes {
    display: flex;
    gap: 10px;
  }

  .theme-mode {
    position: relative;
    display: flex;
    flex: 1;
    align-items: center;
    gap: 11px;
    min-width: 0;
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

  .theme-mode:hover {
    border-color: var(--border-strong);
    color: var(--text);
    transform: translateY(-1px);
  }

  .theme-mode.selected {
    border-color: rgba(var(--gold-rgb), 0.5);
    background: rgba(var(--gold-rgb), 0.09);
    color: var(--text);
    box-shadow: inset 0 0 0 1px rgba(var(--gold-rgb), 0.16);
  }

  .theme-preview {
    position: relative;
    width: 48px;
    height: 36px;
    flex: 0 0 auto;
    overflow: hidden;
    border: 1px solid rgba(20, 45, 90, 0.16);
    border-radius: 9px;
  }

  .theme-preview.light {
    background: #f1f6fd;
  }

  .theme-preview.dark {
    background: #0c1320;
    border-color: rgba(255, 255, 255, 0.12);
  }

  .tp-side {
    position: absolute;
    inset: 0 auto 0 0;
    width: 14px;
    background: #e2ebf8;
    border-right: 1px solid rgba(20, 45, 90, 0.12);
  }

  .theme-preview.dark .tp-side {
    background: #080d16;
    border-right-color: rgba(255, 255, 255, 0.07);
  }

  .tp-card {
    position: absolute;
    top: 9px;
    right: 6px;
    bottom: 7px;
    left: 19px;
    border-radius: 4px;
    background: #ffffff;
    box-shadow: 0 1px 3px rgba(20, 45, 90, 0.16);
  }

  .theme-preview.dark .tp-card {
    background: #17202f;
    box-shadow: none;
  }

  .tp-accent {
    position: absolute;
    bottom: 10px;
    left: 21px;
    width: 15px;
    height: 4px;
    border-radius: 3px;
    background: var(--gold);
  }

  .theme-mode-copy {
    min-width: 0;
  }

  .theme-mode-copy strong {
    display: block;
    font-size: 12.5px;
    font-weight: 600;
  }

  .theme-mode-copy small {
    display: block;
    overflow: hidden;
    margin-top: 1px;
    color: var(--muted-2);
    font-size: 10.5px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .theme-check {
    position: absolute;
    top: 8px;
    right: 8px;
    color: var(--gold);
  }

  .accent-choices {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .accent-choice {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    min-height: 33px;
    padding: 0 11px 0 8px;
    border: 1px solid var(--border);
    border-radius: 99px;
    background: var(--surface-soft);
    color: var(--muted);
    font-size: 12px;
    transition:
      border-color 0.18s ease,
      background 0.18s ease,
      color 0.18s ease,
      transform 0.18s var(--ease-out);
  }

  .accent-choice:hover {
    border-color: var(--border-strong);
    color: var(--text);
    transform: translateY(-1px);
  }

  .accent-choice.selected {
    border-color: rgba(var(--gold-rgb), 0.5);
    background: rgba(var(--gold-rgb), 0.1);
    color: var(--text);
    font-weight: 600;
  }

  .language-choice {
    padding: 0 14px;
  }

  .language-choice:disabled {
    opacity: 0.65;
    cursor: wait;
  }

  .accent-choice-dot {
    width: 14px;
    height: 14px;
    flex: 0 0 auto;
    border-radius: 50%;
    background: var(--swatch);
    box-shadow:
      inset 0 0 0 1px rgba(0, 0, 0, 0.18),
      0 0 0 2px rgba(255, 255, 255, 0.55);
  }

  @media (max-width: 1050px) {
    .appearance-row {
      grid-template-columns: 1fr;
    }
  }

  /* ---------- 数据目录 ---------- */
  .data-dir-path {
    margin-bottom: 10px;
    color: var(--muted);
    font-size: 11.5px;
    word-break: break-all;
  }

  .data-dir-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .inline-hint {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0 0 10px;
    color: var(--muted);
    font-size: 11px;
    line-height: 1.5;
  }

  .inline-error {
    margin: 8px 0 0;
    padding: 8px 10px;
    border: 1px solid rgba(240, 123, 123, 0.25);
    border-radius: 9px;
    background: rgba(240, 123, 123, 0.07);
    color: var(--danger);
    font-size: 11.5px;
    line-height: 1.55;
    word-break: break-word;
  }

  .data-dir-confirm {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .dir-compare {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .dir-compare code {
    display: block;
    margin-bottom: 6px;
    padding: 8px 10px;
    border: 1px solid var(--border);
    border-radius: 9px;
    background: var(--surface-soft);
    color: var(--text);
    font-family: "Cascadia Code", Consolas, monospace;
    font-size: 11px;
    word-break: break-all;
  }

  .data-dir-notes {
    display: flex;
    flex-direction: column;
    gap: 5px;
    margin: 0;
    padding-left: 18px;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.6;
  }

  .data-dir-notes strong {
    color: var(--text);
  }

  /* ---------- 软件更新 ---------- */
  .update-card {
    min-width: 0;
  }

  .update-hint {
    margin: -2px 0 11px;
    color: var(--muted);
    font-size: 11.5px;
    line-height: 1.55;
  }

  .update-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .update-result {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    margin-top: 12px;
    padding-top: 12px;
    border-top: 1px solid var(--border);
  }

  .update-headline {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .update-name {
    color: var(--text);
    font-size: 13px;
    font-weight: 620;
    word-break: break-word;
  }

  .update-date {
    color: var(--muted-2);
    font-size: 10.5px;
  }

  .release-notes-wrap {
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .release-notes-label {
    color: var(--muted-2);
    font-size: 10.5px;
    font-weight: 600;
    letter-spacing: 0.02em;
  }

  .release-notes {
    display: flex;
    flex-direction: column;
    gap: 4px;
    width: 100%;
    max-height: 320px;
    overflow-y: auto;
    padding: 10px 11px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface-soft);
    color: var(--muted);
    font-size: 11.5px;
    line-height: 1.65;
    word-break: break-word;
  }

  .release-notes p {
    margin: 0;
  }

  .release-note-heading {
    color: var(--text);
    font-size: 13px;
    font-weight: 650;
  }

  .release-note-subheading {
    margin-top: 2px !important;
    color: var(--text);
    font-size: 12px;
    font-weight: 600;
  }

  .release-note-bullet {
    position: relative;
    padding-left: 12px;
  }

  .release-note-bullet::before {
    content: "•";
    position: absolute;
    left: 0;
    color: var(--accent);
  }

  .release-notes :global(code) {
    padding: 1px 4px;
    border-radius: 4px;
    background: rgba(var(--accent-rgb), 0.1);
    font-size: 10.5px;
  }

  .release-notes :global(strong) {
    color: var(--text);
    font-weight: 600;
  }

  .update-done {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    color: var(--text);
    font-size: 11.5px;
    line-height: 1.5;
    word-break: break-word;
  }

  .update-done :global(svg) {
    flex: 0 0 auto;
    margin-top: 2px;
    color: var(--success);
  }

  .update-progress {
    display: flex;
    flex-direction: column;
    gap: 5px;
    width: 100%;
  }

  .update-progress-track {
    height: 6px;
    overflow: hidden;
    border-radius: 99px;
    background: rgba(var(--gold-rgb), 0.14);
  }

  .update-progress-fill {
    display: block;
    height: 100%;
    width: 0;
    border-radius: inherit;
    background: linear-gradient(90deg, var(--gold-strong), var(--gold));
    transition: width 0.25s ease;
  }

  .update-progress-fill.indeterminate {
    width: 36% !important;
    animation: update-indeterminate 1.2s ease-in-out infinite;
  }

  @keyframes update-indeterminate {
    0% {
      transform: translateX(-110%);
    }
    100% {
      transform: translateX(310%);
    }
  }

  .update-progress-copy {
    color: var(--muted-2);
    font-size: 10.5px;
    font-variant-numeric: tabular-nums;
  }

  .update-note {
    color: var(--muted);
    font-size: 11px;
    line-height: 1.55;
  }

  .update-latest {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 12px;
    color: var(--success);
    font-size: 11.5px;
    font-weight: 600;
  }

  .update-repo {
    margin-top: 12px;
    padding-top: 10px;
    border-top: 1px solid var(--border);
    color: var(--muted-2);
    font-size: 10.5px;
    word-break: break-all;
  }

  .launch-fx-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .launch-fx-modes {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 10px;
  }

  .launch-fx-mode {
    flex-direction: column;
    justify-content: center;
    gap: 8px;
    min-height: 88px;
    padding: 12px 8px;
    text-align: center;
  }

  .launch-fx-preview {
    position: relative;
    display: grid;
    place-items: center;
    width: 50px;
    height: 38px;
    flex: 0 0 auto;
    overflow: hidden;
    border-radius: 10px;
  }

  .launch-fx-preview.none {
    background: linear-gradient(155deg, rgba(148, 163, 184, 0.16), rgba(148, 163, 184, 0.07));
  }

  .launch-fx-preview.dark {
    background:
      radial-gradient(circle at 50% 50%, rgba(var(--gold-rgb), 0.4), transparent 62%),
      linear-gradient(155deg, #0a1324, #040812);
  }

  .launch-fx-preview.light {
    background:
      radial-gradient(circle at 50% 46%, rgba(var(--gold-rgb), 0.2), transparent 64%),
      linear-gradient(155deg, #fbfdff, #e2edfc);
  }

  .launch-fx-preview.system {
    background: rgba(var(--gold-rgb), 0.08);
  }

  .lfp-ring {
    position: absolute;
    top: 50%;
    left: 50%;
    width: 18px;
    height: 18px;
    border: 1.4px solid var(--gold);
    border-radius: 50%;
    box-shadow:
      0 0 9px rgba(var(--gold-rgb), 0.6),
      inset 0 0 6px rgba(var(--gold-rgb), 0.3);
    transform: translate(-50%, -50%);
  }

  .lfp-ring::after {
    position: absolute;
    inset: 3px;
    border: 1px dashed rgba(var(--gold-rgb), 0.72);
    border-radius: 50%;
    content: "";
  }

  .lfp-ring.muted {
    border-color: rgba(118, 134, 158, 0.62);
    box-shadow: none;
  }

  .lfp-ring.muted::after {
    border-color: rgba(118, 134, 158, 0.38);
  }

  .lfp-slash {
    position: absolute;
    top: 50%;
    left: 50%;
    width: 27px;
    height: 1.7px;
    border-radius: 2px;
    background: rgba(92, 108, 132, 0.82);
    transform: translate(-50%, -50%) rotate(-45deg);
  }

  .lfp-monitor {
    display: grid;
    place-items: center;
    color: var(--gold);
    filter: drop-shadow(0 0 7px rgba(var(--gold-rgb), 0.45));
  }

  .lfp-star {
    position: absolute;
    top: 7px;
    right: 9px;
    width: 3px;
    height: 3px;
    border-radius: 50%;
    background: var(--gold);
    box-shadow: 0 0 6px rgba(var(--gold-rgb), 0.9);
  }

  .launch-fx-name {
    color: var(--text);
    font-size: 12.5px;
    font-weight: 600;
  }

  .launch-fx-hint {
    margin: 0;
    color: var(--muted-2);
    font-size: 11px;
    line-height: 1.55;
  }
</style>
