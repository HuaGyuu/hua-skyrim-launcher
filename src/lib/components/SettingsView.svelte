<script lang="ts">
  import type { BaseInfo, Dashboard } from "../types";
  import { api, errorText } from "../api";
  import { toast } from "../toast.svelte";
  import { theme, THEME_MODES, THEME_ACCENTS } from "../theme.svelte";
  import Icon from "./Icon.svelte";
  import BaseScanButton from "./BaseScanButton.svelte";

  type Props = {
    dashboard: Dashboard;
    onBaseChanged: () => void;
    onBaseRegistered: (info: BaseInfo) => void;
  };
  let { dashboard, onBaseChanged, onBaseRegistered }: Props = $props();

  let busy = $state(false);
  const base = $derived(dashboard.base);
  const accentLabel = $derived(
    THEME_ACCENTS.find((item) => item.id === theme.accent)?.label ?? "天际蓝",
  );

  async function changeBase() {
    try {
      const path = await api.pickFolder();
      if (!path) return;
      busy = true;
      const info = await api.registerBase(path);
      toast.success(`已登记本体：${info.gameVersion ?? "未知版本"}`);
      onBaseChanged();
    } catch (error) {
      toast.error(errorText(error), "无法登记本体");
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
</script>

<div class="page">
  <div class="page-head">
    <div>
      <div class="eyebrow">PREFERENCES</div>
      <h1 class="page-title">设置</h1>
      <p class="page-subtitle">管理界面外观、共享游戏本体、数据目录与启动器信息。</p>
    </div>
  </div>

  <section class="panel panel-pad appearance-panel">
    <div class="section-title">
      <h3>外观主题</h3>
      <span class="tag gold">
        {theme.mode === "light" ? "晴空" : "夜幕"} · {accentLabel}
      </span>
    </div>
    <p class="appearance-hint">调整界面明暗与强调色，点击后立即生效并自动记住。</p>
    <div class="appearance-row">
      <div class="appearance-block">
        <span class="field-label">界面模式</span>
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
                <strong>{mode.label}</strong>
                <small>{mode.hint}</small>
              </span>
              {#if theme.mode === mode.id}
                <span class="theme-check"><Icon name="check" size={13} /></span>
              {/if}
            </button>
          {/each}
        </div>
      </div>
      <div class="appearance-block">
        <span class="field-label">强调色</span>
        <div class="accent-choices">
          {#each THEME_ACCENTS as accent (accent.id)}
            <button
              type="button"
              class="accent-choice"
              class:selected={theme.accent === accent.id}
              aria-pressed={theme.accent === accent.id}
              title={accent.label}
              onclick={() => theme.setAccent(accent.id)}
            >
              <span class="accent-choice-dot" style={`--swatch:${accent.color};`}></span>
              <span>{accent.label}</span>
            </button>
          {/each}
        </div>
      </div>
    </div>
  </section>

  <div class="settings-grid">
    <section class="panel panel-pad settings-base-card">
      <div class="section-title">
        <h3>共享游戏本体</h3>
        <span class="tag" class:success={base?.valid} class:danger={base && !base.valid}>
          {base ? (base.valid ? "可用" : "不可用") : "未登记"}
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
          {#if base.gameVersion}<span class="tag gold">版本 {base.gameVersion}</span>{/if}
          <span class="tag" class:success={base.sksePresent} class:danger={!base.sksePresent}>
            {base.sksePresent ? "SKSE 已就绪" : "缺少 SKSE"}
          </span>
          <span class="tag">{base.pluginCount} 个本体插件</span>
        </div>
        {#if base.errors.length}
          <div class="notice-strip danger">
            <Icon name="alert" size={17} />
            <span>{base.errors.join("；")}</span>
          </div>
        {/if}
        {#if base.warnings.length}
          <div class="notice-strip">
            <Icon name="info" size={17} />
            <span>{base.warnings.join("  ·  ")}</span>
          </div>
        {/if}
        <div class="form-actions">
          <button class="btn" onclick={openBase}><Icon name="folder" size={15} />打开本体目录</button>
          <BaseScanButton
            label="自动扫描"
            size="sm"
            variant="soft"
            onregistered={onBaseRegistered}
          />
          <button class="btn btn-primary" onclick={changeBase} disabled={busy}>
            {#if busy}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
            更换本体
          </button>
        </div>
      {:else}
        <p class="modal-copy">还没有登记游戏本体。请选择一份已经准备好的 Skyrim Special Edition 目录。</p>
        <div class="form-actions">
          <BaseScanButton
            label="自动扫描游戏本体"
            size="sm"
            variant="primary"
            onregistered={onBaseRegistered}
          />
          <button class="btn" onclick={changeBase} disabled={busy}>
            <Icon name="folder" size={16} />手动选择游戏本体
          </button>
        </div>
      {/if}
    </section>

    <div style="display:flex; flex-direction:column; gap:16px;">
      <section class="panel panel-pad">
        <div class="section-title"><h3>数据目录</h3></div>
        <p class="modal-copy" style="margin-bottom:12px; word-break:break-all;">{dashboard.dataRoot}</p>
        <button class="btn btn-sm" onclick={openData}><Icon name="database" size={14} />打开数据目录</button>
      </section>

      <section class="panel panel-pad">
        <div class="section-title"><h3>关于</h3><span class="tag">v{dashboard.version}</span></div>
        <div class="about-box">
          <p><strong>Hua Skyrim Launcher</strong> 是一个基于共享本体、按实例隔离 mod 与存档的 Skyrim Special Edition 启动器。</p>
          <p style="margin-top:8px;">本项目以 <strong>GPL-3.0-or-later</strong> 开源。</p>
          <p style="margin-top:8px;">
            <strong>usvfs - User-Space Virtual File System, Copyright (C) Sebastian Herbord</strong><br />
            USVFS 以 GPLv3 及第 7 条附加许可授权，源码：github.com/ModOrganizer2/usvfs
          </p>
          <p style="margin-top:8px;">界面使用 Svelte / Tauri；压缩包解压使用 zip-rs 与 sevenz-rust2。</p>
        </div>
      </section>
    </div>
  </div>
</div>

<style>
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
</style>
