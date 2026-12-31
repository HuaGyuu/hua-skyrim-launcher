<script lang="ts">
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { tick, untrack } from "svelte";
  import type {
    ArchiveGroup,
    ArchiveGroupChoice,
    ArchiveGroupKind,
    ArchivePreview,
    FomodGroup,
    FomodPlugin,
    InstanceDetail,
    ModEntry,
    ModConflictReport,
    ModInstallProgress,
    OrderSnapshot,
    Preset,
    PresetList,
    PluginOrderReport
  } from "../types";
  import { api, errorText } from "../api";
  import { fileName, formatBytes, formatDateTime } from "../format";
  import { t } from "../i18n.svelte";
  import { toast } from "../toast.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";
  import Select from "./Select.svelte";

  type Props = {
    detail: InstanceDetail;
    onUpdate: (detail: InstanceDetail) => void;
    locked: boolean;
  };
  let { detail, onUpdate, locked }: Props = $props();

  type WizardChoice = ArchiveGroupChoice & { group: ArchiveGroup };

  type WizardState = {
    path: string;
    preview: ArchivePreview;
    choices: WizardChoice[];
    fomodSelected: string[];
    fomodStep: number;
  };

  type WizardResult =
    | { kind: "groups"; choices: ArchiveGroupChoice[] }
    | { kind: "fomod"; selected: string[] };

  const KIND_OPTIONS = $derived<{ value: ArchiveGroupKind; label: string }[]>([
    { value: "data", label: t("游戏 Data 目录") },
    { value: "root", label: t("游戏根目录") },
    { value: "config", label: t("实例配置（INI）") },
    { value: "skip", label: t("跳过不安装") }
  ]);

  const OFFICIAL_PLUGIN_NAMES = new Set([
    "skyrim.esm",
    "update.esm",
    "dawnguard.esm",
    "hearthfires.esm",
    "dragonborn.esm"
  ]);

  function isOfficialPlugin(name: string): boolean {
    return OFFICIAL_PLUGIN_NAMES.has(name.toLowerCase());
  }

  let installing = $state<{ current: number; total: number; name: string } | null>(null);
  let scanning = $state<{ current: number; total: number; name: string } | null>(null);
  let wizard = $state<WizardState | null>(null);
  let removeTarget = $state<ModEntry | null>(null);
  let removing = $state(false);
  let installProgress = $state<ModInstallProgress | null>(null);
  let modalTop = $state<HTMLElement | null>(null);
  const fomodImageCache = new Map<string, Promise<string | null>>();

  type ModDragState = {
    pointerId: number;
    id: string;
    fromIndex: number;
    targetIndex: number;
    startY: number;
    grabOffset: number;
    active: boolean;
  };

  type ModDragMetric = { id: string; top: number; height: number };

  let modDrag = $state<ModDragState | null>(null);
  let modListEl = $state<HTMLElement | null>(null);
  let committingModOrder = $state<string[] | null>(null);
  let reordering = $state(false);
  let modDragMetrics: ModDragMetric[] | null = null;
  let modDragRowMap: Map<string, HTMLElement> | null = null;
  let modDragPointerY = 0;
  let modDragFrame = 0;
  let modDragScrollEl: HTMLElement | null = null;
  let modDragScrollMax = 0;

  // 右侧「冲突检查」面板：文件冲突与插件顺序都按当前 Mod 列表实时重算。
  // 开合状态按实例记在本地存储里，离开再进入该实例的 Mod 页时沿用上次的选择。
  const MOD_SIDEBAR_STORAGE_PREFIX = "hsl:mod-sidebar-open:";
  const MOD_COMPACT_STORAGE_KEY = "hsl:mod-compact";

  function storedSidebarOpen(instanceId: string): boolean {
    try {
      return localStorage.getItem(MOD_SIDEBAR_STORAGE_PREFIX + instanceId) !== "0";
    } catch {
      return true;
    }
  }

  function rememberSidebarOpen(instanceId: string, open: boolean) {
    try {
      localStorage.setItem(MOD_SIDEBAR_STORAGE_PREFIX + instanceId, open ? "1" : "0");
    } catch {
      // 无法写入本地存储时只保留当前会话内的开合状态。
    }
  }

  function storedModCompact(): boolean {
    try {
      return localStorage.getItem(MOD_COMPACT_STORAGE_KEY) === "1";
    } catch {
      return false;
    }
  }

  const PLUGIN_COMPACT_STORAGE_KEY = "hsl:plugin-compact";
  const MOD_PLUGIN_COMPACT_STORAGE_KEY = "hsl:mod-plugin-compact";

  function storedCompactFlag(key: string): boolean {
    try {
      return localStorage.getItem(key) === "1";
    } catch {
      return false;
    }
  }

  function rememberCompactFlag(key: string, on: boolean) {
    try {
      localStorage.setItem(key, on ? "1" : "0");
    } catch {
      // 无法写入本地存储时只保留当前会话内的紧凑模式状态。
    }
  }

  const initialInstanceId = untrack(() => detail.summary.id);
  let conflictPanelOpen = $state(storedSidebarOpen(initialInstanceId));
  let modCompact = $state(storedModCompact());
  let pluginCompact = $state(storedCompactFlag(PLUGIN_COMPACT_STORAGE_KEY));
  let modPluginCompact = $state(storedCompactFlag(MOD_PLUGIN_COMPACT_STORAGE_KEY));
  let sidebarPrefInstance = initialInstanceId;
  let conflictTab = $state<"files" | "plugins" | "snapshots" | "presets">("files");
  let conflictReport = $state<ModConflictReport | null>(null);
  let conflictLoading = $state(false);
  let conflictError = $state("");
  let conflictQuery = $state("");
  let modSearchQuery = $state("");
  let flashModId = $state<string | null>(null);
  let flashTimer = 0;
  let selectedModId = $state<string | null>(null);
  let lastDragEndAt = 0;
  let conflictScope = $state<string | null>(null);
  let conflictLimit = $state(80);
  let pluginReport = $state<PluginOrderReport | null>(null);
  let pluginLoading = $state(false);
  let pluginError = $state("");
  let pluginQuery = $state("");
  let pluginDuplicateOnly = $state(false);
  let pluginLimit = $state(500);
  let pluginListEl = $state<HTMLElement | null>(null);
  let pluginDisabledListEl = $state<HTMLElement | null>(null);
  let pluginDisabledExpanded = $state(false);
  type PluginDisabledResizeState = {
    pointerId: number;
    startY: number;
    startHeight: number;
    minHeight: number;
    maxHeight: number;
  };
  let pluginDisabledHeight = $state<number | null>(null);
  let pluginDisabledResize = $state<PluginDisabledResizeState | null>(null);
  let modPluginListEl = $state<HTMLElement | null>(null);
  let modPluginDisabledListEl = $state<HTMLElement | null>(null);
  let flashPluginName = $state<string | null>(null);
  let flashPluginTimer = 0;
  let modPluginQuery = $state("");
  let flashDetailPluginName = $state<string | null>(null);
  let flashDetailPluginTimer = 0;
  let pluginSaving = $state(false);

  type PluginDragState = {
    pointerId: number;
    id: number;
    fromIndex: number;
    targetIndex: number;
    startY: number;
    grabOffset: number;
    active: boolean;
  };
  type PluginDragMetric = { id: number; top: number; height: number };
  let pluginDrag = $state<PluginDragState | null>(null);
  let pluginDragMetrics: PluginDragMetric[] | null = null;
  let pluginDragRowMap: Map<number, HTMLElement> | null = null;
  let pluginDragPointerY = 0;
  let pluginDragFrame = 0;
  let pluginDragScrollEl: HTMLElement | null = null;
  let pluginDragScrollMax = 0;

  type DetailPluginDragState = {
    pointerId: number;
    name: string;
    fromIndex: number;
    targetIndex: number;
    startY: number;
    grabOffset: number;
    active: boolean;
  };
  type DetailPluginDragMetric = { name: string; top: number; height: number };
  let detailPluginDrag = $state<DetailPluginDragState | null>(null);
  let detailPluginDragMetrics: DetailPluginDragMetric[] | null = null;
  let detailPluginDragRowMap: Map<string, HTMLElement> | null = null;
  let detailPluginDragPointerY = 0;
  let detailPluginDragFrame = 0;
  let detailPluginDragScrollEl: HTMLElement | null = null;
  let detailPluginDragScrollMax = 0;
  let snapshotList = $state<OrderSnapshot[]>([]);
  let snapshotLoading = $state(false);
  let snapshotError = $state("");
  let snapshotLabel = $state("");
  let snapshotSaving = $state(false);
  let snapshotTicket = 0;
  let conflictTicket = 0;
  let pluginTicket = 0;
  // ENB / Community Shaders 预设：一个预设 = 命名的 Mod 启用组合 + 排序 + 插件顺序。
  let presetList = $state<PresetList>({ presets: [], activeId: null });
  let presetLoading = $state(false);
  let presetError = $state("");
  let presetSaving = $state(false);
  let presetTicket = 0;
  let presetCreateOpen = $state(false);
  let presetName = $state("");
  let presetKind = $state("enb");
  let presetNote = $state("");
  let presetEditingId = $state<string | null>(null);
  let presetEditName = $state("");
  let presetEditNote = $state("");
  let presetQuery = $state("");
  let presetConfirm = $state<{ action: "apply" | "overwrite" | "delete"; preset: Preset } | null>(null);

  let queue: string[] = [];
  let resolveWizard: ((result: WizardResult | null) => void) | null = null;

  $effect(() => {
    const id = detail.summary.id;
    if (id === sidebarPrefInstance) return;
    sidebarPrefInstance = id;
    conflictPanelOpen = storedSidebarOpen(id);
  });

  $effect(() => {
    if ((pluginReport?.disabled.length ?? 0) === 0) pluginDisabledExpanded = false;
  });

  const busyProgress = $derived(installing ?? scanning);
  const isBusy = $derived(busyProgress !== null || wizard !== null);
  const installPercent = $derived(
    installing && installProgress && installProgress.totalBytes > 0
      ? Math.min(100, Math.round((installProgress.doneBytes / installProgress.totalBytes) * 100))
      : null
  );
  const fomodNeedsPick = $derived(
    (wizard?.preview.fomod?.steps.length ?? 0) > 0 && (wizard?.fomodSelected.length ?? 0) === 0
  );
  // 只要 Mod 集合、启用状态或顺序变了，就重新扫描冲突和插件顺序。
  const conflictSignature = $derived(
    [detail.summary.id, ...detail.mods.map((mod) => `${mod.id}:${mod.enabled ? 1 : 0}`)].join("|")
  );
  const pluginSignature = $derived([detail.summary.id, ...detail.activePlugins].join("|"));
  const conflictStats = $derived(
    new Map((conflictReport?.mods ?? []).map((summary) => [summary.modId, summary] as const))
  );
  const orderedMods = $derived.by(() => {
    const ids = committingModOrder;
    if (!ids || ids.length !== detail.mods.length) return detail.mods;
    const byId = new Map(detail.mods.map((mod) => [mod.id, mod] as const));
    const ordered: ModEntry[] = [];
    for (const id of ids) {
      const mod = byId.get(id);
      if (!mod) return detail.mods;
      ordered.push(mod);
    }
    return ordered;
  });
  const modRows = $derived(orderedMods.map((mod, index) => ({ mod, index })));
  const modSearchActive = $derived(modSearchQuery.trim().length > 0);
  const modSearchMatches = $derived.by(() => {
    const query = modSearchQuery.trim().toLowerCase();
    if (!query) return [];
    return orderedMods
      .map((mod, index) => ({ mod, index }))
      .filter(({ mod }) => mod.name.toLowerCase().includes(query));
  });
  const selectedMod = $derived(detail.mods.find((mod) => mod.id === selectedModId) ?? null);
  const selectedModIndex = $derived(
    selectedMod ? detail.mods.findIndex((mod) => mod.id === selectedMod.id) : -1
  );
  const selectedModConflict = $derived(
    selectedMod ? (conflictStats.get(selectedMod.id) ?? null) : null
  );
  const selectedModPlugins = $derived.by(() => {
    const mod = selectedMod;
    if (!mod) return [];
    const entries = new Map(
      (pluginReport?.entries ?? []).map((entry) => [entry.name.toLowerCase(), entry] as const)
    );
    const disabled = new Set(
      (pluginReport?.disabled ?? []).map((entry) => entry.name.toLowerCase())
    );
    return mod.plugins.map((name) => {
      const key = name.toLowerCase();
      const entry = entries.get(key);
      return {
        name,
        kind:
          entry?.isLight || key.endsWith(".esl")
            ? "ESL"
            : key.endsWith(".esm")
              ? "ESM"
              : "ESP",
        order: entry ? entry.index : null,
        status: entry
          ? "active"
          : disabled.has(key)
            ? "disabled"
            : pluginReport === null
              ? "unknown"
              : "inactive"
      };
    }).sort((a, b) => (a.order ?? Number.POSITIVE_INFINITY) - (b.order ?? Number.POSITIVE_INFINITY));
  });
  const selectedModActivePlugins = $derived(
    selectedModPlugins.filter((plugin) => plugin.status !== "disabled")
  );
  const selectedModDisabledPlugins = $derived(
    selectedModPlugins.filter((plugin) => plugin.status === "disabled")
  );
  const modPluginSearchTerm = $derived(modPluginQuery.trim().toLowerCase());
  const modPluginSearchActive = $derived(modPluginSearchTerm.length > 0);
  const modPluginSearchMatches = $derived.by(() => {
    const query = modPluginSearchTerm;
    if (!query) return [];
    return selectedModPlugins.filter((plugin) => plugin.name.toLowerCase().includes(query));
  });
  const conflictFiltered = $derived.by(() => {
    const all = conflictReport?.conflicts ?? [];
    const query = conflictQuery.trim().toLowerCase();
    return all.filter((conflict) => {
      if (conflictScope && !conflict.providers.some((provider) => provider.modId === conflictScope)) {
        return false;
      }
      if (!query) return true;
      return (
        conflict.path.toLowerCase().includes(query) ||
        conflict.providers.some((provider) => provider.modName.toLowerCase().includes(query))
      );
    });
  });
  const conflictVisible = $derived(conflictFiltered.slice(0, conflictLimit));
  const conflictScopeName = $derived(
    conflictScope ? (detail.mods.find((mod) => mod.id === conflictScope)?.name ?? "") : ""
  );
  const pluginFiltered = $derived.by(() => {
    const all = pluginReport?.entries ?? [];
    return all.filter((entry) => !pluginDuplicateOnly || entry.duplicate);
  });
  const pluginVisible = $derived(pluginFiltered.slice(0, pluginLimit));
  const pluginSearchTerm = $derived(pluginQuery.trim().toLowerCase());
  const pluginSearchActive = $derived(pluginSearchTerm.length > 0);
  const pluginSearchMatches = $derived.by(() => {
    const query = pluginSearchTerm;
    if (!query) return [];
    const active = (pluginReport?.entries ?? []).map((entry) => ({ entry, disabled: false }));
    const disabled = (pluginReport?.disabled ?? []).map((entry) => ({ entry, disabled: true }));
    return [...active, ...disabled].filter(
      ({ entry }) =>
        entry.name.toLowerCase().includes(query) ||
        (entry.sourceModName ?? "").toLowerCase().includes(query) ||
        entry.providerModNames.some((name) => name.toLowerCase().includes(query))
    );
  });
  const pluginSearchTotal = $derived(
    (pluginReport?.entries.length ?? 0) + (pluginReport?.disabled.length ?? 0)
  );
  const pluginCanDrag = $derived(!pluginDuplicateOnly && !pluginSaving && !locked);
  const presetSignature = $derived(
    [conflictSignature, pluginSignature, detail.mods.map((mod) => mod.id).join(",")].join("|")
  );
  const presetFiltered = $derived.by(() => {
    const query = presetQuery.trim().toLowerCase();
    if (!query) return presetList.presets;
    return presetList.presets.filter(
      (preset) =>
        preset.name.toLowerCase().includes(query) ||
        preset.note.toLowerCase().includes(query) ||
        presetKindLabel(preset.kind).toLowerCase().includes(query)
    );
  });
  const presetKindOptions = $derived([
    { value: "enb", label: "ENB" },
    { value: "cs", label: t("Community Shaders") },
    { value: "custom", label: t("自定义") }
  ]);

  function presetKindLabel(kind: string): string {
    if (kind === "enb") return "ENB";
    if (kind === "cs") return "Community Shaders";
    return t("自定义");
  }

  function loadFomodImage(archivePath: string, imagePath: string | null): Promise<string | null> {
    if (!imagePath) return Promise.resolve(null);
    const key = `${archivePath}\u0000${imagePath.toLowerCase()}`;
    let pending = fomodImageCache.get(key);
    if (!pending) {
      pending = api.getFomodImage(archivePath, imagePath).catch(() => null);
      fomodImageCache.set(key, pending);
    }
    return pending;
  }

  $effect(() => {
    let disposed = false;
    let unlisten: UnlistenFn | null = null;
    void listen<ModInstallProgress>("mod-install-progress", (event) => {
      if (!disposed) installProgress = event.payload;
    }).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  });

  async function refreshConflicts(showError = false, force = false) {
    const ticket = ++conflictTicket;
    conflictLoading = true;
    try {
      const report = await api.getModConflicts(detail.summary.id, force);
      if (ticket !== conflictTicket) return;
      conflictReport = report;
      conflictError = "";
    } catch (error) {
      if (ticket === conflictTicket) {
        conflictError = errorText(error);
        if (showError) toast.error(errorText(error), t("无法读取 Mod 冲突"));
      }
    } finally {
      if (ticket === conflictTicket) conflictLoading = false;
    }
  }

  async function refreshPluginOrder(showError = false) {
    const ticket = ++pluginTicket;
    pluginLoading = true;
    try {
      const report = await api.getPluginOrder(detail.summary.id);
      if (ticket !== pluginTicket) return;
      pluginReport = report;
      pluginError = "";
    } catch (error) {
      if (ticket === pluginTicket) {
        pluginError = errorText(error);
        if (showError) toast.error(errorText(error), t("无法读取插件顺序"));
      }
    } finally {
      if (ticket === pluginTicket) pluginLoading = false;
    }
  }

  async function refreshSnapshots(showError = false) {
    const ticket = ++snapshotTicket;
    snapshotLoading = true;
    try {
      const list = await api.listOrderSnapshots(detail.summary.id);
      if (ticket !== snapshotTicket) return;
      snapshotList = list;
      snapshotError = "";
    } catch (error) {
      if (ticket === snapshotTicket) {
        snapshotError = errorText(error);
        if (showError) toast.error(errorText(error), t("无法读取排序快照"));
      }
    } finally {
      if (ticket === snapshotTicket) snapshotLoading = false;
    }
  }

  async function refreshPresets(showError = false) {
    const ticket = ++presetTicket;
    presetLoading = true;
    try {
      const report = await api.listPresets(detail.summary.id);
      if (ticket !== presetTicket) return;
      presetList = report;
      presetError = "";
    } catch (error) {
      if (ticket === presetTicket) {
        presetError = errorText(error);
        if (showError) toast.error(errorText(error), t("无法读取预设"));
      }
    } finally {
      if (ticket === presetTicket) presetLoading = false;
    }
  }

  $effect(() => {
    conflictSignature;
    pluginSignature;
    presetSignature;
    void refreshConflicts();
    void refreshPluginOrder();
    void refreshSnapshots();
    void refreshPresets();
  });

  function focusConflictMod(modId: string) {
    conflictScope = conflictScope === modId ? null : modId;
    conflictTab = "files";
    setSidebarOpen(true);
    conflictLimit = 80;
  }

  function setSidebarOpen(open: boolean) {
    conflictPanelOpen = open;
    rememberSidebarOpen(detail.summary.id, open);
  }

  function toggleSidebar() {
    if (conflictPanelOpen) closeSidebar();
    else setSidebarOpen(true);
  }

  function toggleModCompact() {
    modCompact = !modCompact;
    try {
      localStorage.setItem(MOD_COMPACT_STORAGE_KEY, modCompact ? "1" : "0");
    } catch {
      // 无法写入本地存储时只保留当前会话内的紧凑模式状态。
    }
  }

  function togglePluginCompact() {
    pluginCompact = !pluginCompact;
    rememberCompactFlag(PLUGIN_COMPACT_STORAGE_KEY, pluginCompact);
  }

  function toggleModPluginCompact() {
    modPluginCompact = !modPluginCompact;
    rememberCompactFlag(MOD_PLUGIN_COMPACT_STORAGE_KEY, modPluginCompact);
  }

  function closeSidebar() {
    selectedModId = null;
    setSidebarOpen(false);
  }

  function selectMod(mod: ModEntry, event: MouseEvent | KeyboardEvent) {
    if (event.type === "keydown" && event.target !== event.currentTarget) return;
    const target = event.target as Element | null;
    if (
      event.type === "click" &&
      target?.closest("button, input, label, a, select, textarea, .mod-grip")
    ) {
      return;
    }
    if (Date.now() - lastDragEndAt < 250) return;
    selectedModId = selectedModId === mod.id ? null : mod.id;
    modPluginQuery = "";
    if (selectedModId) setSidebarOpen(true);
  }

  function selectModKeydown(mod: ModEntry, event: KeyboardEvent) {
    if (event.target !== event.currentTarget) return;
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      selectMod(mod, event);
    }
  }

  async function jumpToSearchResult(modId: string) {
    modSearchQuery = "";
    await tick();
    const element = modListEl?.querySelector<HTMLElement>(
      `.mod-row[data-mod-id="${CSS.escape(modId)}"]`
    );
    if (!element) return;
    element.scrollIntoView({ block: "center", behavior: "smooth" });
    flashModId = modId;
    if (flashTimer) clearTimeout(flashTimer);
    flashTimer = window.setTimeout(() => {
      flashModId = null;
      flashTimer = 0;
    }, 1500);
  }

  async function jumpToPluginSearchResult(name: string, disabled: boolean) {
    pluginQuery = "";
    const key = name.toLowerCase();
    if (disabled) {
      pluginDisabledExpanded = true;
      await tick();
      const row =
        pluginDisabledListEl?.querySelector<HTMLElement>(
          `[data-plugin-name="${CSS.escape(name)}"]`
        ) ?? null;
      row?.scrollIntoView({ block: "center", behavior: "smooth" });
    } else {
      const entry = pluginReport?.entries.find((item) => item.name.toLowerCase() === key);
      if (entry) {
        if (entry.index > pluginLimit) pluginLimit = entry.index;
        if (pluginDuplicateOnly && !entry.duplicate) pluginDuplicateOnly = false;
      }
      await tick();
      const row =
        pluginListEl?.querySelector<HTMLElement>(
          `[data-plugin-name="${CSS.escape(name)}"]`
        ) ?? null;
      row?.scrollIntoView({ block: "center", behavior: "smooth" });
    }
    flashPluginName = key;
    if (flashPluginTimer) clearTimeout(flashPluginTimer);
    flashPluginTimer = window.setTimeout(() => {
      flashPluginName = null;
      flashPluginTimer = 0;
    }, 1500);
  }

  async function jumpToDetailPluginResult(name: string) {
    modPluginQuery = "";
    await tick();
    const key = name.toLowerCase();
    const plugin = selectedModPlugins.find((item) => item.name.toLowerCase() === key);
    const disabled = plugin?.status === "disabled";
    const container = disabled ? modPluginDisabledListEl : modPluginListEl;
    const row =
      container?.querySelector<HTMLElement>(
        `[data-mod-plugin-name="${CSS.escape(name)}"]`
      ) ?? null;
    row?.scrollIntoView({ block: "center", behavior: "smooth" });
    flashDetailPluginName = key;
    if (flashDetailPluginTimer) clearTimeout(flashDetailPluginTimer);
    flashDetailPluginTimer = window.setTimeout(() => {
      flashDetailPluginName = null;
      flashDetailPluginTimer = 0;
    }, 1500);
  }

  function pluginDisabledLimit(): { minHeight: number; maxHeight: number } {
    const list = pluginDisabledListEl;
    const active = pluginListEl;
    if (!list || !active) return { minHeight: 88, maxHeight: 88 };
    const height = list.getBoundingClientRect().height;
    const activeHeight = active.getBoundingClientRect().height;
    return {
      minHeight: 88,
      maxHeight: Math.max(88, height + Math.max(0, activeHeight - 64))
    };
  }

  function beginPluginDisabledResize(event: PointerEvent) {
    if (event.button !== 0) return;
    const list = pluginDisabledListEl;
    const active = pluginListEl;
    if (!list || !active) return;
    const startHeight = list.getBoundingClientRect().height;
    const activeHeight = active.getBoundingClientRect().height;
    pluginDisabledResize = {
      pointerId: event.pointerId,
      startY: event.clientY,
      startHeight,
      minHeight: 88,
      maxHeight: Math.max(88, startHeight + Math.max(0, activeHeight - 64))
    };
    try {
      (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    } catch {
      // 指针捕获失败时仍可通过冒泡收到移动事件。
    }
    event.preventDefault();
  }

  function movePluginDisabledResize(event: PointerEvent) {
    const resize = pluginDisabledResize;
    if (!resize || event.pointerId !== resize.pointerId) return;
    const next = Math.min(
      resize.maxHeight,
      Math.max(resize.minHeight, resize.startHeight - (event.clientY - resize.startY))
    );
    pluginDisabledHeight = Math.round(next);
    event.preventDefault();
  }

  function endPluginDisabledResize(event: PointerEvent) {
    const resize = pluginDisabledResize;
    if (!resize || event.pointerId !== resize.pointerId) return;
    pluginDisabledResize = null;
    try {
      (event.currentTarget as HTMLElement).releasePointerCapture(event.pointerId);
    } catch {
      // 指针捕获已释放时忽略。
    }
  }

  function onPluginDisabledResizeKeydown(event: KeyboardEvent) {
    if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
    const list = pluginDisabledListEl;
    if (!list) return;
    event.preventDefault();
    const limits = pluginDisabledLimit();
    const current = list.getBoundingClientRect().height;
    const delta = event.key === "ArrowUp" ? 16 : -16;
    pluginDisabledHeight = Math.round(
      Math.min(limits.maxHeight, Math.max(limits.minHeight, current + delta))
    );
  }

  function showModConflicts(mod: ModEntry) {
    selectedModId = null;
    modPluginQuery = "";
    conflictScope = mod.id;
    conflictTab = "files";
    setSidebarOpen(true);
    conflictLimit = 80;
  }

  async function movePlugin(from: number, to: number) {
    if (locked || from === to || pluginSaving || !pluginReport) return;
    const names = pluginReport.entries.map((entry) => entry.name);
    const [moved] = names.splice(from, 1);
    if (!moved) return;
    names.splice(to, 0, moved);
    pluginSaving = true;
    try {
      const updated = await api.reorderPlugins(detail.summary.id, names);
      onUpdate(updated);
    } catch (error) {
      toast.error(errorText(error), t("无法调整插件顺序"));
    } finally {
      pluginSaving = false;
    }
  }

  function onPluginDragKeydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || !pluginDrag) return;
    event.preventDefault();
    event.stopPropagation();
    cancelPluginDrag();
  }

  function cancelPluginDrag() {
    if (!pluginDrag) return;
    clearPluginDragVisual();
    stopPluginDragFrame();
    pluginDragMetrics = null;
    pluginDragPointerY = 0;
    pluginDragScrollEl = null;
    pluginDragScrollMax = 0;
    pluginDrag = null;
    window.removeEventListener("keydown", onPluginDragKeydown, true);
  }

  function beginPluginDrag(event: PointerEvent, index: number) {
    if (event.button !== 0 || pluginDrag || pluginSaving) return;
    if (!pluginCanDrag) return;
    const target = event.target as Element | null;
    if (target?.closest("button, input, label, a, select, textarea")) return;
    const row = event.currentTarget as HTMLElement;
    const rect = row.getBoundingClientRect();
    pluginDrag = {
      pointerId: event.pointerId,
      id: index,
      fromIndex: index,
      targetIndex: index,
      startY: event.clientY,
      grabOffset: event.clientY - rect.top,
      active: false
    };
    try {
      row.setPointerCapture(event.pointerId);
    } catch {
      // 指针捕获失败时仍可通过冒泡收到移动事件。
    }
    window.addEventListener("keydown", onPluginDragKeydown, true);
  }

  function pluginDragRows(): HTMLElement[] {
    if (!pluginListEl) return [];
    return Array.from(pluginListEl.querySelectorAll<HTMLElement>(":scope > .plugin-row"));
  }

  function measurePluginDrag() {
    const rows = pluginDragRows();
    pluginDragMetrics = rows.map((row) => {
      const rect = row.getBoundingClientRect();
      return { id: Number(row.dataset.pluginKey ?? "-1"), top: rect.top, height: rect.height };
    });
    pluginDragRowMap = new Map(
      rows.map((row) => [Number(row.dataset.pluginKey ?? "-1"), row] as const)
    );
  }

  function setPluginIndexText(el: HTMLElement | null, index: number) {
    if (!el) return;
    const text = String(index + 1);
    const node = el.firstChild;
    if (node && node.nodeType === Node.TEXT_NODE) node.nodeValue = text;
    else el.textContent = text;
  }

  function applyPluginDragTransform(drag: PluginDragState) {
    const metric = pluginDragMetrics?.find((item) => item.id === drag.id);
    const row = pluginDragRowMap?.get(drag.id);
    if (!metric || !row) return;
    row.style.transform = `translateY(${pluginDragPointerY - drag.grabOffset - metric.top}px)`;
  }

  function applyPluginDragPreview(drag: PluginDragState, targetIndex: number) {
    const metrics = pluginDragMetrics;
    if (!metrics) return;
    const ids = metrics.map((item) => item.id);
    const next = ids.filter((id) => id !== drag.id);
    if (targetIndex < 0 || targetIndex > next.length) return;
    next.splice(targetIndex, 0, drag.id);
    // 行高会随来源名、同名重复说明的换行而变化，必须按每行真实高度累加新布局，
    // 否则把行平移到旧槽位顶部会让相邻行互相覆盖。
    const gap = metrics.length > 1
      ? Math.max(0, metrics[1].top - (metrics[0].top + metrics[0].height))
      : 0;
    let top = metrics[0].top;
    for (let index = 0; index < next.length; index += 1) {
      const id = next[index];
      const oldIndex = ids.indexOf(id);
      const row = pluginDragRowMap?.get(id);
      if (row) {
        setPluginIndexText(row.querySelector<HTMLElement>(".plugin-index"), index);
        if (id !== drag.id) {
          const delta = top - metrics[oldIndex].top;
          row.style.transform = Math.abs(delta) < 0.01 ? "" : `translateY(${delta}px)`;
        }
      }
      top += metrics[oldIndex].height + gap;
    }
  }

  function clearPluginDragVisual() {
    const rows = pluginDragRows();
    for (const row of rows) {
      row.style.transform = "";
      setPluginIndexText(
        row.querySelector<HTMLElement>(".plugin-index"),
        Number(row.dataset.pluginKey ?? "0")
      );
    }
    pluginDragRowMap = null;
  }

  const PLUGIN_DRAG_SCROLL_EDGE = 90;
  const PLUGIN_DRAG_SCROLL_MAX_STEP = 18;

  function findPluginDragScrollContainer(): HTMLElement | null {
    const node = pluginListEl;
    if (!node) return null;
    const overflowY = getComputedStyle(node).overflowY;
    if (
      (overflowY === "auto" || overflowY === "scroll") &&
      node.scrollHeight > node.clientHeight + 1
    ) {
      return node;
    }
    // 列表自身不可滚动时不要向祖先查找，否则会把整个 Mod 页面滚走。
    return null;
  }

  function pluginDragScrollStep(container: HTMLElement): number {
    const rect = container.getBoundingClientRect();
    const fromTop = pluginDragPointerY - rect.top;
    const fromBottom = rect.bottom - pluginDragPointerY;
    if (fromTop < PLUGIN_DRAG_SCROLL_EDGE && container.scrollTop > 0) {
      const intensity = Math.min(
        1,
        Math.max(0, PLUGIN_DRAG_SCROLL_EDGE - Math.max(fromTop, 0)) / PLUGIN_DRAG_SCROLL_EDGE
      );
      return -Math.max(4, Math.round(PLUGIN_DRAG_SCROLL_MAX_STEP * intensity));
    }
    if (fromBottom < PLUGIN_DRAG_SCROLL_EDGE && container.scrollTop < pluginDragScrollMax) {
      const intensity = Math.min(
        1,
        Math.max(0, PLUGIN_DRAG_SCROLL_EDGE - Math.max(fromBottom, 0)) / PLUGIN_DRAG_SCROLL_EDGE
      );
      return Math.max(4, Math.round(PLUGIN_DRAG_SCROLL_MAX_STEP * intensity));
    }
    return 0;
  }

  function autoScrollPluginDrag(): boolean {
    const drag = pluginDrag;
    const container = pluginDragScrollEl;
    if (!drag || !drag.active || !container || !pluginDragMetrics) return false;
    const step = pluginDragScrollStep(container);
    if (step === 0) return false;
    const before = container.scrollTop;
    const next = Math.min(pluginDragScrollMax, Math.max(0, before + step));
    container.scrollTop = next;
    const delta = next - before;
    if (delta === 0) return false;
    for (const metric of pluginDragMetrics) metric.top -= delta;
    applyPluginDragFrame();
    return true;
  }

  function stopPluginDragFrame() {
    if (!pluginDragFrame) return;
    cancelAnimationFrame(pluginDragFrame);
    pluginDragFrame = 0;
  }

  function schedulePluginDragFrame() {
    if (pluginDragFrame) return;
    pluginDragFrame = requestAnimationFrame(() => {
      pluginDragFrame = 0;
      applyPluginDragFrame();
      if (autoScrollPluginDrag()) schedulePluginDragFrame();
    });
  }

  function applyPluginDragFrame() {
    const drag = pluginDrag;
    if (!drag || !drag.active) return;
    const metrics = pluginDragMetrics;
    if (!metrics) return;
    const others = metrics.filter((item) => item.id !== drag.id);
    let insertAt = others.length;
    for (let index = 0; index < others.length; index += 1) {
      if (pluginDragPointerY < others[index].top + others[index].height / 2) {
        insertAt = index;
        break;
      }
    }
    if (insertAt !== drag.targetIndex) {
      drag.targetIndex = insertAt;
      applyPluginDragPreview(drag, insertAt);
    }
    applyPluginDragTransform(drag);
  }

  function movePluginDrag(event: PointerEvent) {
    const drag = pluginDrag;
    if (!drag || event.pointerId !== drag.pointerId) return;
    if (!drag.active) {
      if (Math.abs(event.clientY - drag.startY) < 4) return;
      drag.active = true;
      pluginDragPointerY = event.clientY;
      measurePluginDrag();
      pluginDragScrollEl = findPluginDragScrollContainer();
      pluginDragScrollMax = pluginDragScrollEl
        ? Math.max(0, pluginDragScrollEl.scrollHeight - pluginDragScrollEl.clientHeight)
        : 0;
    } else {
      pluginDragPointerY = event.clientY;
    }
    event.preventDefault();
    schedulePluginDragFrame();
  }

  function endPluginDrag(event: PointerEvent, cancelled = false) {
    const drag = pluginDrag;
    if (!drag || event.pointerId !== drag.pointerId) return;
    const wasActive = drag.active;
    clearPluginDragVisual();
    stopPluginDragFrame();
    pluginDragMetrics = null;
    pluginDragPointerY = 0;
    pluginDragScrollEl = null;
    pluginDragScrollMax = 0;
    pluginDrag = null;
    window.removeEventListener("keydown", onPluginDragKeydown, true);
    try {
      (event.currentTarget as HTMLElement).releasePointerCapture(event.pointerId);
    } catch {
      // 指针捕获已释放时忽略。
    }
    if (cancelled || !wasActive) return;
    if (drag.targetIndex !== drag.fromIndex) void movePlugin(drag.fromIndex, drag.targetIndex);
  }

  function detailPluginDragRows(): HTMLElement[] {
    if (!modPluginListEl) return [];
    return Array.from(modPluginListEl.querySelectorAll<HTMLElement>(":scope > .mod-plugin-row"));
  }

  function detailPluginDragActiveNames(): string[] {
    return selectedModPlugins
      .filter((plugin) => plugin.order !== null)
      .map((plugin) => plugin.name);
  }

  function detailPluginDragSlots(): number[] {
    return selectedModPlugins
      .filter((plugin) => plugin.order !== null)
      .map((plugin) => plugin.order as number)
      .sort((a, b) => a - b);
  }

  function measureDetailPluginDrag() {
    const rows = detailPluginDragRows();
    detailPluginDragMetrics = rows.map((row) => {
      const rect = row.getBoundingClientRect();
      return { name: row.dataset.modPluginName ?? "", top: rect.top, height: rect.height };
    });
    detailPluginDragRowMap = new Map(
      rows.map((row) => [row.dataset.modPluginName ?? "", row] as const)
    );
  }

  function setModPluginOrderText(el: HTMLElement | null, order: number) {
    if (!el) return;
    const text = t("加载顺序 #{0}", [order]);
    const node = el.firstChild;
    if (node && node.nodeType === Node.TEXT_NODE) node.nodeValue = text;
    else el.textContent = text;
  }

  function applyDetailPluginDragTransform(drag: DetailPluginDragState) {
    const metric = detailPluginDragMetrics?.find((item) => item.name === drag.name);
    const row = detailPluginDragRowMap?.get(drag.name);
    if (!metric || !row) return;
    row.style.transform = `translateY(${detailPluginDragPointerY - drag.grabOffset - metric.top}px)`;
  }

  function applyDetailPluginDragPreview(drag: DetailPluginDragState, targetIndex: number) {
    const metrics = detailPluginDragMetrics;
    if (!metrics) return;
    const names = metrics.map((item) => item.name);
    const next = names.filter((name) => name !== drag.name);
    if (targetIndex < 0 || targetIndex > next.length) return;
    next.splice(targetIndex, 0, drag.name);
    const slots = detailPluginDragSlots();
    const activeNames = detailPluginDragActiveNames();
    const activeNext = next.filter((name) => activeNames.includes(name));
    // 与插件顺序页一致：按每行真实高度累加新布局，兼容换行导致的变高行。
    const gap = metrics.length > 1
      ? Math.max(0, metrics[1].top - (metrics[0].top + metrics[0].height))
      : 0;
    let top = metrics[0].top;
    for (let index = 0; index < next.length; index += 1) {
      const name = next[index];
      const oldIndex = names.indexOf(name);
      const row = detailPluginDragRowMap?.get(name);
      if (row) {
        const activeIndex = activeNext.indexOf(name);
        if (activeIndex >= 0 && activeIndex < slots.length) {
          setModPluginOrderText(row.querySelector<HTMLElement>(".mod-plugin-order"), slots[activeIndex]);
        }
        if (name !== drag.name) {
          const delta = top - metrics[oldIndex].top;
          row.style.transform = Math.abs(delta) < 0.01 ? "" : `translateY(${delta}px)`;
        }
      }
      top += metrics[oldIndex].height + gap;
    }
  }

  function clearDetailPluginDragVisual() {
    const rows = detailPluginDragRows();
    for (const row of rows) {
      row.style.transform = "";
      const plugin = selectedModPlugins.find((item) => item.name === row.dataset.modPluginName);
      if (plugin && plugin.order !== null) {
        setModPluginOrderText(row.querySelector<HTMLElement>(".mod-plugin-order"), plugin.order);
      }
    }
    detailPluginDragRowMap = null;
  }

  function onDetailPluginDragKeydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || !detailPluginDrag) return;
    event.preventDefault();
    event.stopPropagation();
    cancelDetailPluginDrag();
  }

  function cancelDetailPluginDrag() {
    if (!detailPluginDrag) return;
    clearDetailPluginDragVisual();
    stopDetailPluginDragFrame();
    detailPluginDragMetrics = null;
    detailPluginDragPointerY = 0;
    detailPluginDragScrollEl = null;
    detailPluginDragScrollMax = 0;
    detailPluginDrag = null;
    window.removeEventListener("keydown", onDetailPluginDragKeydown, true);
  }

  function beginDetailPluginDrag(event: PointerEvent, name: string, order: number | null) {
    if (locked || event.button !== 0 || detailPluginDrag || pluginSaving || order === null) return;
    if (!pluginReport) return;
    const target = event.target as Element | null;
    if (target?.closest("button, input, label, a, select, textarea")) return;
    const rows = detailPluginDragRows();
    const fromIndex = rows.findIndex((row) => row.dataset.modPluginName === name);
    if (fromIndex < 0) return;
    const row = event.currentTarget as HTMLElement;
    const rect = row.getBoundingClientRect();
    detailPluginDrag = {
      pointerId: event.pointerId,
      name,
      fromIndex,
      targetIndex: fromIndex,
      startY: event.clientY,
      grabOffset: event.clientY - rect.top,
      active: false
    };
    try {
      row.setPointerCapture(event.pointerId);
    } catch {
      // 指针捕获失败时仍可通过冒泡收到移动事件。
    }
    window.addEventListener("keydown", onDetailPluginDragKeydown, true);
  }

  const DETAIL_PLUGIN_DRAG_SCROLL_EDGE = 90;
  const DETAIL_PLUGIN_DRAG_SCROLL_MAX_STEP = 18;

  function findDetailPluginDragScrollContainer(): HTMLElement | null {
    const node = modPluginListEl;
    if (!node) return null;
    const overflowY = getComputedStyle(node).overflowY;
    if (
      (overflowY === "auto" || overflowY === "scroll") &&
      node.scrollHeight > node.clientHeight + 1
    ) {
      return node;
    }
    // 详情插件列表不可滚动时同样只停止自动滚动，不把祖先页面卷进来。
    return null;
  }

  function detailPluginDragScrollStep(container: HTMLElement): number {
    const rect = container.getBoundingClientRect();
    const fromTop = detailPluginDragPointerY - rect.top;
    const fromBottom = rect.bottom - detailPluginDragPointerY;
    if (fromTop < DETAIL_PLUGIN_DRAG_SCROLL_EDGE && container.scrollTop > 0) {
      const intensity = Math.min(
        1,
        Math.max(0, DETAIL_PLUGIN_DRAG_SCROLL_EDGE - Math.max(fromTop, 0)) / DETAIL_PLUGIN_DRAG_SCROLL_EDGE
      );
      return -Math.max(4, Math.round(DETAIL_PLUGIN_DRAG_SCROLL_MAX_STEP * intensity));
    }
    if (fromBottom < DETAIL_PLUGIN_DRAG_SCROLL_EDGE && container.scrollTop < detailPluginDragScrollMax) {
      const intensity = Math.min(
        1,
        Math.max(0, DETAIL_PLUGIN_DRAG_SCROLL_EDGE - Math.max(fromBottom, 0)) / DETAIL_PLUGIN_DRAG_SCROLL_EDGE
      );
      return Math.max(4, Math.round(DETAIL_PLUGIN_DRAG_SCROLL_MAX_STEP * intensity));
    }
    return 0;
  }

  function autoScrollDetailPluginDrag(): boolean {
    const drag = detailPluginDrag;
    const container = detailPluginDragScrollEl;
    if (!drag || !drag.active || !container || !detailPluginDragMetrics) return false;
    const step = detailPluginDragScrollStep(container);
    if (step === 0) return false;
    const before = container.scrollTop;
    const next = Math.min(detailPluginDragScrollMax, Math.max(0, before + step));
    container.scrollTop = next;
    const delta = next - before;
    if (delta === 0) return false;
    for (const metric of detailPluginDragMetrics) metric.top -= delta;
    applyDetailPluginDragFrame();
    return true;
  }

  function stopDetailPluginDragFrame() {
    if (!detailPluginDragFrame) return;
    cancelAnimationFrame(detailPluginDragFrame);
    detailPluginDragFrame = 0;
  }

  function scheduleDetailPluginDragFrame() {
    if (detailPluginDragFrame) return;
    detailPluginDragFrame = requestAnimationFrame(() => {
      detailPluginDragFrame = 0;
      applyDetailPluginDragFrame();
      if (autoScrollDetailPluginDrag()) scheduleDetailPluginDragFrame();
    });
  }

  function applyDetailPluginDragFrame() {
    const drag = detailPluginDrag;
    if (!drag || !drag.active) return;
    const metrics = detailPluginDragMetrics;
    if (!metrics) return;
    const others = metrics.filter((item) => item.name !== drag.name);
    let insertAt = others.length;
    for (let index = 0; index < others.length; index += 1) {
      if (detailPluginDragPointerY < others[index].top + others[index].height / 2) {
        insertAt = index;
        break;
      }
    }
    if (insertAt !== drag.targetIndex) {
      drag.targetIndex = insertAt;
      applyDetailPluginDragPreview(drag, insertAt);
    }
    applyDetailPluginDragTransform(drag);
  }

  function moveDetailPluginDrag(event: PointerEvent) {
    const drag = detailPluginDrag;
    if (!drag || event.pointerId !== drag.pointerId) return;
    if (!drag.active) {
      if (Math.abs(event.clientY - drag.startY) < 4) return;
      drag.active = true;
      detailPluginDragPointerY = event.clientY;
      measureDetailPluginDrag();
      detailPluginDragScrollEl = findDetailPluginDragScrollContainer();
      detailPluginDragScrollMax = detailPluginDragScrollEl
        ? Math.max(0, detailPluginDragScrollEl.scrollHeight - detailPluginDragScrollEl.clientHeight)
        : 0;
    } else {
      detailPluginDragPointerY = event.clientY;
    }
    event.preventDefault();
    scheduleDetailPluginDragFrame();
  }

  async function commitDetailPluginDrag(namesBefore: string[], name: string, targetIndex: number) {
    if (locked || !pluginReport || pluginSaving) return;
    const after = namesBefore.filter((item) => item !== name);
    after.splice(targetIndex, 0, name);
    const slots = detailPluginDragSlots();
    const activeNames = detailPluginDragActiveNames();
    const activeAfter = after.filter((item) => activeNames.includes(item));
    if (activeAfter.length !== slots.length) return;
    const names = pluginReport.entries.map((entry) => entry.name);
    for (let index = 0; index < slots.length; index += 1) names[slots[index] - 1] = activeAfter[index];
    pluginSaving = true;
    try {
      const updated = await api.reorderPlugins(detail.summary.id, names);
      onUpdate(updated);
    } catch (error) {
      toast.error(errorText(error), t("无法调整插件顺序"));
    } finally {
      pluginSaving = false;
    }
  }

  function endDetailPluginDrag(event: PointerEvent, cancelled = false) {
    const drag = detailPluginDrag;
    if (!drag || event.pointerId !== drag.pointerId) return;
    const wasActive = drag.active;
    const metrics = detailPluginDragMetrics;
    clearDetailPluginDragVisual();
    stopDetailPluginDragFrame();
    detailPluginDragMetrics = null;
    detailPluginDragPointerY = 0;
    detailPluginDragScrollEl = null;
    detailPluginDragScrollMax = 0;
    detailPluginDrag = null;
    window.removeEventListener("keydown", onDetailPluginDragKeydown, true);
    try {
      (event.currentTarget as HTMLElement).releasePointerCapture(event.pointerId);
    } catch {
      // 指针捕获已释放时忽略。
    }
    if (cancelled || !wasActive || !metrics) return;
    if (drag.targetIndex !== drag.fromIndex) {
      void commitDetailPluginDrag(
        metrics.map((item) => item.name),
        drag.name,
        drag.targetIndex
      );
    }
  }

  async function togglePlugin(entry: { name: string }, enabled: boolean) {
    if (locked || pluginSaving) return;
    pluginSaving = true;
    try {
      const updated = await api.setPluginEnabled(detail.summary.id, entry.name, enabled);
      onUpdate(updated);
    } catch (error) {
      toast.error(errorText(error), enabled ? t("无法启用插件") : t("无法禁用插件"));
    } finally {
      pluginSaving = false;
    }
  }

  async function autoSortPlugins() {
    if (locked || pluginSaving) return;
    pluginSaving = true;
    try {
      const updated = await api.autoSortPlugins(detail.summary.id);
      onUpdate(updated);
      toast.success(t("已恢复自动插件排序"));
    } catch (error) {
      toast.error(errorText(error), t("无法恢复自动排序"));
    } finally {
      pluginSaving = false;
    }
  }

  async function createSnapshot() {
    if (locked || snapshotSaving) return;
    snapshotSaving = true;
    try {
      await api.createOrderSnapshot(detail.summary.id, snapshotLabel);
      snapshotLabel = "";
      await refreshSnapshots();
      toast.success(t("已保存排序快照"));
    } catch (error) {
      toast.error(errorText(error), t("保存排序快照失败"));
    } finally {
      snapshotSaving = false;
    }
  }

  async function restoreSnapshot(snapshot: OrderSnapshot) {
    if (locked || snapshotSaving) return;
    snapshotSaving = true;
    try {
      const updated = await api.restoreOrderSnapshot(detail.summary.id, snapshot.id);
      onUpdate(updated);
      await refreshSnapshots();
      toast.success(t("已恢复排序快照「{0}」", [snapshot.label || t("自动保存")]));
    } catch (error) {
      toast.error(errorText(error), t("恢复排序快照失败"));
    } finally {
      snapshotSaving = false;
    }
  }

  async function deleteSnapshot(snapshot: OrderSnapshot) {
    if (locked || snapshotSaving) return;
    snapshotSaving = true;
    try {
      snapshotList = await api.deleteOrderSnapshot(detail.summary.id, snapshot.id);
      toast.success(t("已删除排序快照"));
    } catch (error) {
      toast.error(errorText(error), t("删除排序快照失败"));
    } finally {
      snapshotSaving = false;
    }
  }

  function presetEnabledCount(preset: Preset): number {
    return preset.mods.filter((mod) => mod.enabled).length;
  }

  async function createPreset() {
    if (locked || presetSaving) return;
    const name = presetName.trim();
    if (!name) {
      toast.error(t("请填写预设名称"), t("无法保存预设"));
      return;
    }
    presetSaving = true;
    try {
      presetList = await api.createPreset(detail.summary.id, name, presetKind, presetNote);
      presetName = "";
      presetNote = "";
      presetCreateOpen = false;
      toast.success(t("已保存预设「{0}」", [name]));
    } catch (error) {
      toast.error(errorText(error), t("保存预设失败"));
    } finally {
      presetSaving = false;
    }
  }

  async function confirmPresetAction() {
    const pending = presetConfirm;
    if (locked || !pending || presetSaving) return;
    presetSaving = true;
    try {
      if (pending.action === "apply") {
        const updated = await api.applyPreset(detail.summary.id, pending.preset.id);
        onUpdate(updated);
        await refreshPresets();
        toast.success(t("已切换到预设「{0}」", [pending.preset.name]));
      } else if (pending.action === "overwrite") {
        presetList = await api.overwritePreset(detail.summary.id, pending.preset.id);
        toast.success(t("已用当前状态覆盖预设「{0}」", [pending.preset.name]));
      } else {
        presetList = await api.deletePreset(detail.summary.id, pending.preset.id);
        toast.success(t("已删除预设「{0}」", [pending.preset.name]));
      }
      presetConfirm = null;
    } catch (error) {
      toast.error(
        errorText(error),
        pending.action === "apply"
          ? t("切换预设失败")
          : pending.action === "overwrite"
            ? t("覆盖预设失败")
            : t("删除预设失败")
      );
    } finally {
      presetSaving = false;
    }
  }

  function beginEditPreset(preset: Preset) {
    if (locked) return;
    presetEditingId = preset.id;
    presetEditName = preset.name;
    presetEditNote = preset.note;
  }

  function cancelEditPreset() {
    presetEditingId = null;
    presetEditName = "";
    presetEditNote = "";
  }

  async function savePresetEdit(preset: Preset) {
    if (locked || presetSaving) return;
    presetSaving = true;
    try {
      presetList = await api.editPreset(detail.summary.id, preset.id, presetEditName, presetEditNote);
      presetEditingId = null;
      toast.success(t("已更新预设「{0}」", [preset.name]));
    } catch (error) {
      toast.error(errorText(error), t("更新预设失败"));
    } finally {
      presetSaving = false;
    }
  }

  async function promoteConflictProvider(modId: string) {
    if (locked) return;
    const from = detail.mods.findIndex((mod) => mod.id === modId);
    if (from <= 0) return;
    const ids = detail.mods.map((mod) => mod.id);
    const [moved] = ids.splice(from, 1);
    ids.unshift(moved);
    try {
      const updated = await api.reorderMods(detail.summary.id, ids);
      onUpdate(updated);
      toast.success(t("已把这个 Mod 提到最高优先级"));
    } catch (error) {
      toast.error(errorText(error), t("无法调整顺序"));
    }
  }

  async function importMods() {
    if (locked || isBusy) return;
    try {
      const paths = await api.pickArchives();
      if (paths.length > 0) await installPaths(paths);
    } catch (error) {
      toast.error(errorText(error), t("导入失败"));
    }
  }

  function openWizard(path: string, preview: ArchivePreview): Promise<WizardResult | null> {
    return new Promise((resolve) => {
      resolveWizard = resolve;
      fomodImageCache.clear();
      const fomodSelected: string[] = [];
      for (const step of preview.fomod?.steps ?? []) {
        for (const group of step.groups) {
          for (const plugin of group.plugins) {
            if (plugin.selected) fomodSelected.push(plugin.id);
          }
        }
      }
      wizard = {
        path,
        preview,
        fomodSelected,
        fomodStep: 0,
        choices: preview.groups.map((group) => ({
          prefix: group.prefix,
          kind: group.kind,
          group
        }))
      };
    });
  }

  function confirmWizard() {
    if (locked || !wizard || installing) return;
    const resolve = resolveWizard;
    resolveWizard = null;
    const hasFomod = (wizard.preview.fomod?.steps.length ?? 0) > 0;
    if (hasFomod) {
      resolve?.({ kind: "fomod", selected: [...wizard.fomodSelected] });
      return;
    }
    const choices: ArchiveGroupChoice[] = wizard.choices.map((choice) => ({
      prefix: choice.prefix,
      kind: choice.kind
    }));
    resolve?.({ kind: "groups", choices });
  }

  function toggleFomod(group: FomodGroup, plugin: FomodPlugin) {
    if (!wizard || plugin.locked) return;
    const kind = group.kind.toLowerCase();
    const ids = group.plugins.map((item) => item.id);
    const selected = wizard.fomodSelected;
    if (kind === "selectexactlyone" || kind === "selectatmostone") {
      if (kind === "selectatmostone" && selected.includes(plugin.id)) {
        wizard.fomodSelected = selected.filter((id) => id !== plugin.id);
      } else {
        wizard.fomodSelected = selected.filter((id) => !ids.includes(id)).concat(plugin.id);
      }
      return;
    }
    if (selected.includes(plugin.id)) {
      wizard.fomodSelected = selected.filter((id) => id !== plugin.id);
    } else {
      wizard.fomodSelected = [...selected, plugin.id];
    }
  }

  function fomodChosen(id: string) {
    return wizard?.fomodSelected.includes(id) ?? false;
  }

  async function moveFomodStep(delta: number) {
    if (!wizard?.preview.fomod) return;
    const last = wizard.preview.fomod.steps.length - 1;
    wizard.fomodStep = Math.max(0, Math.min(last, wizard.fomodStep + delta));
    await tick();
    const panel = modalTop?.closest(".modal-panel") as HTMLElement | null;
    panel?.scrollTo({ top: 0 });
  }

  function cancelWizard() {
    if (installing) return;
    queue = [];
    const resolve = resolveWizard;
    resolveWizard = null;
    wizard = null;
    resolve?.(null);
  }

  async function installPaths(paths: string[]) {
    if (locked) return;
    const archives = paths.filter((path) => /\.(zip|7z)$/i.test(path));
    if (archives.length === 0) {
      toast.error(t("请选择 .zip 或 .7z 格式的 Mod 压缩包"));
      return;
    }
    const instanceId = detail.summary.id;
    const total = archives.length;
    let latest = detail;
    let succeeded = 0;
    queue = [...archives];
    try {
      for (let index = 0; index < archives.length; index += 1) {
        const path = archives[index];
        const label = fileName(path);
        const position = { current: index + 1, total, name: label };
        try {
          scanning = position;
          const preview = await api.scanArchive(path);
          scanning = null;
          const decision = await openWizard(path, preview);
          if (decision === null) break;
          installing = position;
          installProgress = null;
          latest =
            decision.kind === "fomod"
              ? await api.installModFomod(instanceId, path, decision.selected)
              : await api.installModWith(instanceId, path, decision.choices);
          onUpdate(latest);
          succeeded += 1;
          installing = null;
          wizard = null;
          queue = queue.slice(1);
        } catch (error) {
          scanning = null;
          installing = null;
          resolveWizard = null;
          wizard = null;
          queue = queue.slice(1);
          toast.error(
            t("{0}：{1}", [label, errorText(error)]),
            t("安装失败")
          );
        }
      }
    } finally {
      scanning = null;
      installing = null;
    }
    if (succeeded > 0) {
      toast.success(t("已导入 {0} 个 Mod", [succeeded]));
    }
  }

  async function toggle(mod: ModEntry, enabled: boolean) {
    if (locked) return;
    try {
      const updated = await api.setModEnabled(detail.summary.id, mod.id, enabled);
      onUpdate(updated);
    } catch (error) {
      toast.error(errorText(error), t("无法切换 Mod"));
    }
  }

  async function move(mod: ModEntry, direction: 1 | -1) {
    if (locked) return;
    try {
      const updated = await api.moveMod(detail.summary.id, mod.id, direction);
      onUpdate(updated);
    } catch (error) {
      toast.error(errorText(error), t("无法调整顺序"));
    }
  }

  /** 拖动结束后一次性提交完整顺序，避免逐条调用导致的多次写盘。 */
  async function commitModOrder(order: string[]) {
    if (locked || reordering) return;
    reordering = true;
    committingModOrder = order;
    try {
      const updated = await api.reorderMods(detail.summary.id, order);
      onUpdate(updated);
    } catch (error) {
      toast.error(errorText(error), t("无法调整顺序"));
    } finally {
      committingModOrder = null;
      reordering = false;
    }
  }

  function onModDragKeydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || !modDrag) return;
    event.preventDefault();
    event.stopPropagation();
    cancelModDrag();
  }

  function cancelModDrag() {
    const drag = modDrag;
    if (!drag) return;
    clearModDragVisual();
    stopModDragFrame();
    modDragMetrics = null;
    modDragPointerY = 0;
    modDragScrollEl = null;
    modDragScrollMax = 0;
    modDrag = null;
    window.removeEventListener("keydown", onModDragKeydown, true);
    if (drag.active) lastDragEndAt = Date.now();
  }

  function beginModDrag(event: PointerEvent, mod: ModEntry, index: number) {
    if (locked || event.button !== 0 || isBusy || reordering || modSearchActive || modDrag) return;
    const target = event.target as Element | null;
    if (target?.closest("button, input, label, a, select, textarea")) return;
    const row = event.currentTarget as HTMLElement;
    const rect = row.getBoundingClientRect();
    modDrag = {
      pointerId: event.pointerId,
      id: mod.id,
      fromIndex: index,
      targetIndex: index,
      startY: event.clientY,
      grabOffset: event.clientY - rect.top,
      active: false
    };
    try {
      row.setPointerCapture(event.pointerId);
    } catch {
      // 指针捕获失败时仍可通过冒泡收到移动事件。
    }
    window.addEventListener("keydown", onModDragKeydown, true);
  }

  function modDragRows(): HTMLElement[] {
    if (!modListEl) return [];
    return Array.from(modListEl.querySelectorAll<HTMLElement>(":scope > .mod-row"));
  }

  /** 记录当前每一行的位置；拖动期间用缓存计算目标下标，不再读布局。 */
  function measureModDrag() {
    const rows = modDragRows();
    modDragMetrics = rows.map((row) => {
      const rect = row.getBoundingClientRect();
      return { id: row.dataset.modId ?? "", top: rect.top, height: rect.height };
    });
    modDragRowMap = new Map(rows.map((row) => [row.dataset.modId ?? "", row]));
  }

  function applyModDragTransform(drag: ModDragState) {
    const metric = modDragMetrics?.find((item) => item.id === drag.id);
    const row = modDragRowMap?.get(drag.id);
    if (!metric || !row) return;
    row.style.transform = `translateY(${modDragPointerY - drag.grabOffset - metric.top}px)`;
  }

  /**
   * 拖动期间不重排 Svelte 的列表数组，只用 CSS transform 让其他行“让位”，
   * 这样跨行时不会触发整页重渲染，也不会产生布局抖动。
   */
  function setModPriorityText(priority: HTMLElement | null, index: number) {
    if (!priority) return;
    const text = String(index + 1).padStart(2, "0");
    const node = priority.firstChild;
    if (node && node.nodeType === Node.TEXT_NODE) node.nodeValue = text;
    else priority.textContent = text;
  }

  function applyModDragPreview(drag: ModDragState, targetIndex: number) {
    const metrics = modDragMetrics;
    if (!metrics) return;
    const originalIds = metrics.map((item) => item.id);
    const next = originalIds.filter((id) => id !== drag.id);
    next.splice(targetIndex, 0, drag.id);
    for (let index = 0; index < next.length; index += 1) {
      const id = next[index];
      const row = modDragRowMap?.get(id);
      if (!row) continue;
      const priority = row.querySelector<HTMLElement>(".mod-priority");
      setModPriorityText(priority, index);
      if (id === drag.id) continue;
      const oldIndex = originalIds.indexOf(id);
      const delta = metrics[index].top - metrics[oldIndex].top;
      row.style.transform = delta === 0 ? "" : `translateY(${delta}px)`;
    }
  }

  function clearModDragVisual() {
    const rows = modDragRows();
    for (let index = 0; index < rows.length; index += 1) {
      const row = rows[index];
      row.style.transform = "";
      const priority = row.querySelector<HTMLElement>(".mod-priority");
      setModPriorityText(priority, index);
    }
    modDragRowMap = null;
  }

  const MOD_DRAG_SCROLL_EDGE = 90;
  const MOD_DRAG_SCROLL_MAX_STEP = 18;

  function findModDragScrollContainer(): HTMLElement | null {
    let node: HTMLElement | null = modListEl?.parentElement ?? null;
    while (node) {
      const overflowY = getComputedStyle(node).overflowY;
      if (
        (overflowY === "auto" || overflowY === "scroll") &&
        node.scrollHeight > node.clientHeight + 1
      ) {
        return node;
      }
      node = node.parentElement;
    }
    return null;
  }

  /** 指针贴近滚动容器上/下边缘时，返回这一帧要滚动的像素（负数向上）。 */
  function modDragScrollStep(container: HTMLElement): number {
    const rect = container.getBoundingClientRect();
    const fromTop = modDragPointerY - rect.top;
    const fromBottom = rect.bottom - modDragPointerY;
    if (fromTop < MOD_DRAG_SCROLL_EDGE && container.scrollTop > 0) {
      const intensity = Math.min(
        1,
        Math.max(0, MOD_DRAG_SCROLL_EDGE - Math.max(fromTop, 0)) / MOD_DRAG_SCROLL_EDGE
      );
      return -Math.max(4, Math.round(MOD_DRAG_SCROLL_MAX_STEP * intensity));
    }
    if (
      fromBottom < MOD_DRAG_SCROLL_EDGE &&
      container.scrollTop < modDragScrollMax
    ) {
      const intensity = Math.min(
        1,
        Math.max(0, MOD_DRAG_SCROLL_EDGE - Math.max(fromBottom, 0)) / MOD_DRAG_SCROLL_EDGE
      );
      return Math.max(4, Math.round(MOD_DRAG_SCROLL_MAX_STEP * intensity));
    }
    return 0;
  }

  function autoScrollModDrag(): boolean {
    const drag = modDrag;
    const container = modDragScrollEl;
    if (!drag || !drag.active || !container || !modDragMetrics) return false;
    const step = modDragScrollStep(container);
    if (step === 0) return false;
    const before = container.scrollTop;
    const next = Math.min(modDragScrollMax, Math.max(0, before + step));
    container.scrollTop = next;
    const delta = next - before;
    if (delta === 0) return false;
    // 行位置缓存是按视口坐标记录的，滚动后整体平移，落点判定才仍然准确。
    for (const metric of modDragMetrics) metric.top -= delta;
    applyModDragFrame();
    return true;
  }

  function stopModDragFrame() {
    if (!modDragFrame) return;
    cancelAnimationFrame(modDragFrame);
    modDragFrame = 0;
  }

  function scheduleModDragFrame() {
    if (modDragFrame) return;
    modDragFrame = requestAnimationFrame(() => {
      modDragFrame = 0;
      applyModDragFrame();
      if (autoScrollModDrag()) scheduleModDragFrame();
    });
  }

  function applyModDragFrame() {
    const drag = modDrag;
    if (!drag || !drag.active) return;
    const metrics = modDragMetrics;
    if (!metrics) return;
    const others = metrics.filter((item) => item.id !== drag.id);
    let insertAt = others.length;
    for (let index = 0; index < others.length; index += 1) {
      if (modDragPointerY < others[index].top + others[index].height / 2) {
        insertAt = index;
        break;
      }
    }
    if (insertAt !== drag.targetIndex) {
      drag.targetIndex = insertAt;
      applyModDragPreview(drag, insertAt);
    }
    applyModDragTransform(drag);
  }

  function moveModDrag(event: PointerEvent) {
    const drag = modDrag;
    if (!drag || event.pointerId !== drag.pointerId) return;
    if (!drag.active) {
      if (Math.abs(event.clientY - drag.startY) < 4) return;
      drag.active = true;
      modDragPointerY = event.clientY;
      measureModDrag();
      modDragScrollEl = findModDragScrollContainer();
      // 拖动行的 translateY 会撑大 scrollHeight，滚动上限要用拖动前的原始值。
      modDragScrollMax = modDragScrollEl
        ? Math.max(0, modDragScrollEl.scrollHeight - modDragScrollEl.clientHeight)
        : 0;
    } else {
      modDragPointerY = event.clientY;
    }
    event.preventDefault();
    scheduleModDragFrame();
  }

  function endModDrag(event: PointerEvent, cancelled = false) {
    const drag = modDrag;
    if (!drag || event.pointerId !== drag.pointerId) return;
    const wasActive = drag.active;
    const original = detail.mods.map((mod) => mod.id);
    const order = original.filter((id) => id !== drag.id);
    order.splice(drag.targetIndex, 0, drag.id);
    clearModDragVisual();
    stopModDragFrame();
    modDragMetrics = null;
    modDragPointerY = 0;
    modDragScrollEl = null;
    modDragScrollMax = 0;
    modDrag = null;
    window.removeEventListener("keydown", onModDragKeydown, true);
    try {
      (event.currentTarget as HTMLElement).releasePointerCapture(event.pointerId);
    } catch {
      // 指针捕获已释放时忽略。
    }
    if (wasActive) lastDragEndAt = Date.now();
    if (cancelled || !wasActive) return;
    if (drag.targetIndex !== drag.fromIndex) void commitModOrder(order);
  }

  async function confirmRemove() {
    if (locked || !removeTarget) return;
    removing = true;
    try {
      const updated = await api.removeMod(detail.summary.id, removeTarget.id);
      onUpdate(updated);
      if (selectedModId === removeTarget.id) selectedModId = null;
      toast.success(t("已移除 {0}", [removeTarget.name]));
      removeTarget = null;
    } catch (error) {
      toast.error(errorText(error), t("移除失败"));
    } finally {
      removing = false;
    }
  }
</script>

<div class={`mods-layout${conflictPanelOpen ? " conflict-open" : ""}${locked ? " locked" : ""}`}>
  <div class="mods-main">
  <div class="mods-toolbar">
  <div class="toolbar-copy">
    <h3>Mod</h3>
    <p>{t("支持 .zip / .7z 本地导入；导入前会预扫描压缩包并按文件类型归类，确认后再安装，只影响当前实例。排在列表顶部的 Mod 文件优先级更高；新导入的 Mod 默认排在底部（最低优先级）。")}</p>
  </div>
  <div class="toolbar-actions">
    <button
      class={`btn mod-compact-btn${modCompact ? " active" : ""}`}
      onclick={toggleModCompact}
      aria-pressed={modCompact}
      title={t("紧凑模式：只显示序号与 Mod 名称")}
    >
      <Icon name="minimize" size={15} />
      {t("紧凑模式")}
    </button>
    <button
      class="btn"
      onclick={toggleSidebar}
      aria-pressed={conflictPanelOpen}
      title={t("显示或收起右侧的 Mod 面板")}
    >
      {t("Mod 面板")}
    </button>
    <button
      class="btn btn-primary"
      onclick={importMods}
      disabled={isBusy || locked}
      title={locked ? t("游戏运行中，退出后可修改") : undefined}
    >
      {#if isBusy}
        <span class="spinner" style="width: 14px; height: 14px;"></span>
      {:else}
        <Icon name="upload" size={15} />
      {/if}
      {t("导入 Mod")}
    </button>
  </div>
</div>

{#if busyProgress && !wizard}
  <div class="install-panel">
    <span class="spinner" style="width: 15px; height: 15px;"></span>
    <span>
      {t("正在{0} {1} / {2}：{3}", [busyProgress === installing ? "安装" : "扫描", busyProgress.current, busyProgress.total, busyProgress.name])}
    </span>
    {#if installPercent !== null}
      <span class="install-percent">{t("解压 {0}%", [installPercent])}</span>
    {/if}
    <span class="muted">{t("请不要关闭启动器")}</span>
    <div class="modal-progress"><span style={`width: ${installPercent ?? (busyProgress.current / busyProgress.total) * 100}%`}></span></div>
  </div>
{/if}

{#if detail.mods.length === 0}
  <div class="empty-state">
    <div class="empty-icon"><Icon name="package" size={24} /></div>
    <h3>{t("这个实例是干净的")}</h3>
    <p>{t("把本地 .zip / .7z 压缩包导入进来。每个 Mod 都会单独存放，启用与停用不会污染共享本体。")}</p>
    <button
      class="btn btn-primary"
      onclick={importMods}
      disabled={isBusy || locked}
      title={locked ? t("游戏运行中，退出后可修改") : undefined}
    >
      <Icon name="plus" size={15} />{t("导入第一个 Mod")}
    </button>
  </div>
{:else}
  <div class="mod-search-wrap">
    <div class="mod-search-row">
      <span class="mod-search-icon"><Icon name="search" size={15} /></span>
      <input
        class="input mod-search-input"
        type="search"
        placeholder={t("搜索 Mod 名称…")}
        aria-label={t("搜索 Mod")}
        bind:value={modSearchQuery}
      />
    </div>
    {#if modSearchActive}
      <div class="mod-search-results" role="listbox" aria-label={t("搜索结果")}>
        <div class="mod-search-results-head">
          {t("找到 {0} / {1} 个 Mod", [modSearchMatches.length, detail.mods.length])}
        </div>
        {#if modSearchMatches.length === 0}
          <p class="mod-search-empty">{t("没有匹配的 Mod")}</p>
        {:else}
          {#each modSearchMatches as { mod, index } (mod.id)}
            <button
              type="button"
              class="mod-search-result"
              onclick={() => jumpToSearchResult(mod.id)}
            >
              <span class="mod-search-result-index">{String(index + 1).padStart(2, "0")}</span>
              <span class="mod-search-result-name">{mod.name}</span>
            </button>
          {/each}
        {/if}
      </div>
    {/if}
  </div>
  <div class={`mod-list${modDrag?.active === true ? " mod-dragging" : ""}${modCompact ? " mod-compact" : ""}`} bind:this={modListEl}>
    {#each modRows as { mod, index } (mod.id)}
      <div
        class={`mod-row${!mod.enabled ? " disabled" : ""}${selectedModId === mod.id ? " selected" : ""}${modDrag?.active === true && modDrag.id === mod.id ? " dragging" : ""}${flashModId === mod.id ? " flash" : ""}`}
        role="button"
        tabindex="0"
        data-mod-id={mod.id}
        onclick={(event) => selectMod(mod, event)}
        onkeydown={(event) => selectModKeydown(mod, event)}
        onpointerdown={(event) => beginModDrag(event, mod, index)}
        onpointermove={moveModDrag}
        onpointerup={(event) => endModDrag(event)}
        onpointercancel={(event) => endModDrag(event, true)}
      >
        <div class="mod-grip" title={t("拖动调整顺序")} aria-hidden="true">
          <Icon name="grip" size={16} stroke={2.4} />
        </div>
        <div class="mod-priority">{String(index + 1).padStart(2, "0")}</div>
        <div class="mod-main">
          <div class="mod-name" title={mod.name}>{mod.name}</div>
          <div class="mod-badges">
            <span class="tag">{t("{0} 插件", [mod.plugins.length])}</span>
            {#if mod.rootFileCount > 0}
              <span class="tag">{t("根目录 {0}", [mod.rootFileCount])}</span>
            {/if}
            <span class="tag">{t("{0} 文件", [mod.fileCount])}</span>
            <span class="tag">{formatBytes(mod.sizeBytes)}</span>
            {#if conflictStats.has(mod.id)}
              <button
                class="tag conflict-badge"
                title={t("这个 Mod 参与了 {0} 个冲突，其中 {1} 个由它生效", [conflictStats.get(mod.id)?.conflictCount ?? 0, conflictStats.get(mod.id)?.wonCount ?? 0])}
                onclick={() => focusConflictMod(mod.id)}
              >
                {t("冲突 {0}", [conflictStats.get(mod.id)?.conflictCount ?? 0])}
              </button>
            {/if}
          </div>
        </div>
        <div class="mod-actions">
          <button
            class="btn-icon"
            title={t("提高优先级")}
            aria-label={t("提高优先级")}
            onclick={() => move(mod, 1)}
            disabled={locked || index === 0}
          >
            <Icon name="chevronUp" size={16} />
          </button>
          <button
            class="btn-icon"
            title={t("降低优先级")}
            aria-label={t("降低优先级")}
            onclick={() => move(mod, -1)}
            disabled={locked || index === detail.mods.length - 1}
          >
            <Icon name="chevronDown" size={16} />
          </button>
          <label class="switch" title={mod.enabled ? t("停用") : t("启用")}>
            <input
              type="checkbox"
              checked={mod.enabled}
              disabled={locked}
              onchange={(event) => toggle(mod, (event.currentTarget as HTMLInputElement).checked)}
            />
            <span class="switch-track"></span>
          </label>
          <button
            class="btn-icon danger"
            title={t("移除")}
            aria-label={t("移除")}
            onclick={() => (removeTarget = mod)}
            disabled={locked}
          >
            <Icon name="trash" size={16} />
          </button>
        </div>
      </div>
    {/each}
  </div>
{/if}
  </div>

  {#if conflictPanelOpen && selectedMod}
    <aside class="panel conflict-panel mod-detail-panel" aria-label={t("Mod 详情")}>
      <div class="conflict-panel-head">
        <div class="conflict-panel-title">
          <strong>{t("Mod 详情")}</strong>
          <p>
            {t("第 {0} 位 · 列表越靠上优先级越高", [
              String(selectedModIndex + 1).padStart(2, "0")
            ])}
          </p>
        </div>
        <button
          class="btn-icon"
          onclick={closeSidebar}
          title={t("关闭侧边栏")}
          aria-label={t("关闭侧边栏")}
        >
          <Icon name="x" size={15} />
        </button>
      </div>

      <div class="mod-detail-name">{selectedMod.name}</div>
      <div class="mod-detail-tags">
        <span class={`tag ${selectedMod.enabled ? "success" : ""}`}>
          {selectedMod.enabled ? t("已启用") : t("已停用")}
        </span>
        <span class="tag">{t("{0} 插件", [selectedMod.plugins.length])}</span>
        <span class="tag">{t("{0} 文件", [selectedMod.fileCount])}</span>
        <span class="tag">{formatBytes(selectedMod.sizeBytes)}</span>
        {#if selectedMod.rootFileCount > 0}
          <span class="tag">{t("根目录 {0}", [selectedMod.rootFileCount])}</span>
        {/if}
      </div>

      <div class="mod-detail-meta">
        <div class="mod-detail-meta-row">
          <span>{t("来源压缩包")}</span>
          <strong title={selectedMod.sourceArchive}>{selectedMod.sourceArchive || "—"}</strong>
        </div>
        <div class="mod-detail-meta-row">
          <span>{t("安装时间")}</span>
          <strong>{formatDateTime(selectedMod.installedAt)}</strong>
        </div>
        {#if selectedModConflict}
          <div class="mod-detail-meta-row">
            <span>{t("冲突情况")}</span>
            <strong>
              {t("参与 {0} 个冲突，其中 {1} 个生效", [
                selectedModConflict.conflictCount,
                selectedModConflict.wonCount
              ])}
            </strong>
          </div>
        {/if}
      </div>

      <div class="mod-detail-actions">
        <button class="btn btn-sm" onclick={() => { selectedModId = null; modPluginQuery = ""; }}>
          <Icon name="back" size={13} />{t("返回 Mod 面板")}
        </button>
        {#if selectedModConflict && selectedModConflict.conflictCount > 0}
          <button class="btn btn-sm" onclick={() => showModConflicts(selectedMod)}>
            <Icon name="alert" size={13} />{t("查看它的冲突")}
          </button>
        {/if}
      </div>

      <div class="mod-detail-section">
        <div class="mod-detail-section-head">
          <strong>{t("插件列表")}</strong>
          <span class="muted">{selectedMod.plugins.length}</span>
        </div>
        <button
          class={`btn btn-sm mod-detail-compact-btn${modPluginCompact ? " active" : ""}`}
          onclick={toggleModPluginCompact}
          aria-pressed={modPluginCompact}
          title={t("紧凑模式：只显示插件名称与类型")}
        >
          <Icon name="minimize" size={12} />{t("紧凑模式")}
        </button>
      </div>

      {#if selectedMod.plugins.length === 0}
        <p class="conflict-empty">{t("这个 Mod 没有包含插件")}</p>
      {:else}
        <div class="plugin-search-wrap">
          <div class="mod-search-row">
            <span class="mod-search-icon"><Icon name="search" size={14} /></span>
            <input
              class="conflict-search plugin-search-input"
              type="search"
              placeholder={t("搜索插件名称…")}
              aria-label={t("搜索插件")}
              bind:value={modPluginQuery}
            />
          </div>
          {#if modPluginSearchActive}
            <div
              class="mod-search-results plugin-search-results"
              role="listbox"
              aria-label={t("插件搜索结果")}
            >
              <div class="mod-search-results-head">
                {t("找到 {0} / {1} 个插件", [modPluginSearchMatches.length, selectedMod.plugins.length])}
              </div>
              {#if modPluginSearchMatches.length === 0}
                <p class="mod-search-empty">{t("没有匹配的插件")}</p>
              {:else}
                {#each modPluginSearchMatches as plugin (plugin.name)}
                  <button
                    type="button"
                    class="mod-search-result"
                    onclick={() => void jumpToDetailPluginResult(plugin.name)}
                  >
                    <span class="mod-search-result-index">
                      {plugin.order !== null ? String(plugin.order).padStart(2, "0") : "—"}
                    </span>
                    <span class="mod-search-result-name">{plugin.name}</span>
                    <span class="tag">{plugin.kind}</span>
                    {#if plugin.status === "disabled"}
                      <span class="tag">{t("已禁用")}</span>
                    {/if}
                  </button>
                {/each}
              {/if}
            </div>
          {/if}
        </div>
        <div
          class={`mod-plugin-list${modPluginCompact ? " mod-plugin-compact" : ""}${detailPluginDrag ? " mod-plugin-dragging" : ""}`}
          bind:this={modPluginListEl}
        >
          {#each selectedModActivePlugins as plugin (plugin.name)}
            <div
              class={`mod-plugin-row${detailPluginDrag?.active === true && detailPluginDrag.name === plugin.name ? " dragging" : ""}${flashDetailPluginName === plugin.name.toLowerCase() ? " flash" : ""}`}
              role="listitem"
              data-mod-plugin-name={plugin.name}
              onpointerdown={(event) => beginDetailPluginDrag(event, plugin.name, plugin.order)}
              onpointermove={moveDetailPluginDrag}
              onpointerup={(event) => endDetailPluginDrag(event)}
              onpointercancel={(event) => endDetailPluginDrag(event, true)}
            >
              <span class="mod-plugin-grip" title={t("拖动调整插件顺序")} aria-hidden="true">
                <Icon name="grip" size={16} stroke={2.4} />
              </span>
              <div class="mod-plugin-main">
                <span class="mod-plugin-name" title={plugin.name}>{plugin.name}</span>
                {#if plugin.order !== null}
                  <div class="mod-plugin-meta"><span class="mod-plugin-order">{t("加载顺序 #{0}", [plugin.order])}</span></div>
                {:else if plugin.status === "disabled"}
                  <div class="mod-plugin-meta">{t("已禁用")}</div>
                {:else if plugin.status === "inactive"}
                  <div class="mod-plugin-meta">{t("未激活")}</div>
                {/if}
              </div>
              <span class="tag">{plugin.kind}</span>
              {#if plugin.status === "active"}
                <button
                  class="plugin-hide"
                  title={t("单独禁用这个插件")}
                  onclick={() => void togglePlugin(plugin, false)}
                  disabled={pluginSaving || locked}
                >
                  {t("禁用")}
                </button>
              {:else if plugin.status === "disabled"}
                <button
                  class="btn btn-sm"
                  onclick={() => void togglePlugin(plugin, true)}
                  disabled={pluginSaving || locked}
                >
                  {t("启用")}
                </button>
              {/if}
            </div>
          {/each}
        </div>
        {#if selectedModDisabledPlugins.length > 0}
          <div class="mod-plugin-disabled-head">
            {t("已禁用的插件（{0}）", [selectedModDisabledPlugins.length])}
          </div>
          <div
            class={`mod-plugin-disabled-list${modPluginCompact ? " mod-plugin-compact" : ""}`}
            bind:this={modPluginDisabledListEl}
          >
            {#each selectedModDisabledPlugins as plugin (plugin.name)}
              <div
                class={`mod-plugin-row disabled-plugin${flashDetailPluginName === plugin.name.toLowerCase() ? " flash" : ""}`}
                data-mod-plugin-name={plugin.name}
              >
                <div class="mod-plugin-main">
                  <span class="mod-plugin-name" title={plugin.name}>{plugin.name}</span>
                </div>
                <span class="tag">{plugin.kind}</span>
                <button
                  class="btn btn-sm"
                  onclick={() => void togglePlugin(plugin, true)}
                  disabled={pluginSaving || locked}
                >
                  {t("启用")}
                </button>
              </div>
            {/each}
          </div>
        {/if}
      {/if}
    </aside>
  {:else if conflictPanelOpen}
    <aside
      class={`panel conflict-panel${conflictTab === "plugins" && pluginDisabledExpanded && (pluginReport?.disabled.length ?? 0) > 0 ? " plugin-pane-open" : ""}${pluginDisabledResize ? " resizing" : ""}`}
      aria-label={t("Mod 面板")}
    >
      <div class="conflict-panel-head">
        <div class="conflict-panel-title">
          <strong>{t("Mod 面板")}</strong>
          <p>{t("文件冲突、插件顺序、排序快照与预设都在这里。")}</p>
        </div>
        <button
          class="btn-icon"
          onclick={closeSidebar}
          title={t("收起 Mod 面板")}
          aria-label={t("收起 Mod 面板")}
        >
          <Icon name="x" size={15} />
        </button>
      </div>

      <div class="conflict-tabs">
        <button class={`conflict-tab${conflictTab === "files" ? " active" : ""}`} onclick={() => (conflictTab = "files")}>
          {t("文件冲突")}
          {#if conflictReport}<span class="conflict-tab-count">{conflictReport.conflictCount}</span>{/if}
        </button>
        <button class={`conflict-tab${conflictTab === "plugins" ? " active" : ""}`} onclick={() => (conflictTab = "plugins")}>
          {t("插件顺序")}
          {#if pluginReport}<span class="conflict-tab-count">{pluginReport.total}</span>{/if}
        </button>
        <button class={`conflict-tab${conflictTab === "snapshots" ? " active" : ""}`} onclick={() => (conflictTab = "snapshots")}>
          {t("排序快照")}
          {#if snapshotList.length > 0}<span class="conflict-tab-count">{snapshotList.length}</span>{/if}
        </button>
        <button class={`conflict-tab${conflictTab === "presets" ? " active" : ""}`} onclick={() => (conflictTab = "presets")}>
          {t("预设")}
          {#if presetList.presets.length > 0}<span class="conflict-tab-count">{presetList.presets.length}</span>{/if}
        </button>
      </div>

      {#if conflictTab === "files"}
        {#if conflictLoading && !conflictReport}
          <div class="conflict-status">
            <span class="spinner" style="width:14px;height:14px;"></span>
            {t("正在扫描冲突…")}
          </div>
        {:else if conflictError && !conflictReport}
          <div class="conflict-status conflict-error">
            <span>{t("无法读取冲突：{0}", [conflictError])}</span>
            <button class="btn btn-sm" onclick={() => void refreshConflicts(true)}>{t("重试")}</button>
          </div>
        {:else if conflictReport}
          <div class="conflict-summary">
            <span class="tag gold">{t("{0} 个冲突", [conflictReport.conflictCount])}</span>
            <span class="muted">
              {t("{0} 个大小不同 · 已启用 {1} 个 Mod · 扫描 {2} 个文件", [conflictReport.differentSizeCount, conflictReport.enabledModCount, conflictReport.scannedFiles])}
            </span>
            <button
              class="btn btn-sm conflict-refresh"
              onclick={() => void refreshConflicts(true, true)}
              disabled={conflictLoading}
              title={t("重新扫描冲突并刷新缓存")}
            >
              {#if conflictLoading}
                <span class="spinner" style="width:12px;height:12px;"></span>
              {:else}
                <Icon name="refresh" size={12} />
              {/if}
              {t("刷新冲突")}
            </button>
          </div>
          <input
            class="conflict-search"
            type="search"
            placeholder={t("搜索路径或 Mod 名…")}
            aria-label={t("搜索冲突路径或 Mod 名")}
            bind:value={conflictQuery}
          />
          {#if conflictScope}
            <div class="conflict-scope">
              <span title={conflictScopeName}>{t("只看「{0}」的冲突", [conflictScopeName])}</span>
              <button class="link-btn" onclick={() => (conflictScope = null)}>{t("清除筛选")}</button>
            </div>
          {/if}
          {#if conflictFiltered.length === 0}
            <p class="conflict-empty">{t("没有匹配的冲突文件")}</p>
          {:else}
            <div class="conflict-list">
              {#each conflictVisible as conflict (conflict.layer + "|" + conflict.path)}
                <div class="conflict-item">
                  <div class="conflict-path" title={conflict.path}>{conflict.path}</div>
                  <div class="conflict-meta">
                    <span>{t("{0} 个 Mod 提供", [conflict.providers.length])}</span>
                    {#if conflict.differentSize}
                      <span class="tag gold">{t("大小不同")}</span>
                    {:else}
                      <span class="tag">{t("大小相同")}</span>
                    {/if}
                  </div>
                  <div class="conflict-chain">
                    {#each conflict.providers as provider, position (provider.modId)}
                      <div class={`conflict-provider${position === 0 ? " winner" : ""}`}>
                        <span class="conflict-rank">{provider.priority}</span>
                        <span class="conflict-provider-name" title={provider.modName}>{provider.modName}</span>
                        <span class="conflict-provider-size">{formatBytes(provider.sizeBytes)}</span>
                        <span class="conflict-role">{position === 0 ? t("生效") : t("被覆盖")}</span>
                        {#if position > 0}
                          <button
                            class="conflict-promote"
                            title={t("把这个 Mod 提到列表最顶（最高优先级）")}
                            onclick={() => void promoteConflictProvider(provider.modId)}
                            disabled={locked}
                          >
                            {t("提到最高")}
                          </button>
                        {/if}
                      </div>
                    {/each}
                  </div>
                </div>
              {/each}
            </div>
            {#if conflictFiltered.length > conflictVisible.length}
              <button class="btn btn-sm conflict-more" onclick={() => (conflictLimit += 80)}>
                {t("显示更多（还有 {0} 条）", [conflictFiltered.length - conflictVisible.length])}
              </button>
            {/if}
            {#if conflictReport.truncated}
              <p class="conflict-note">{t("冲突太多，只显示前 {0} 条。", [conflictReport.conflicts.length])}</p>
            {/if}
          {/if}
        {:else}
          <p class="conflict-empty">{t("暂无冲突数据")}</p>
        {/if}
      {:else if conflictTab === "plugins"}
        {#if pluginLoading && !pluginReport}
          <div class="conflict-status">
            <span class="spinner" style="width:14px;height:14px;"></span>
            {t("正在读取插件顺序…")}
          </div>
        {:else if pluginError && !pluginReport}
          <div class="conflict-status conflict-error">
            <span>{t("无法读取插件顺序：{0}", [pluginError])}</span>
            <button class="btn btn-sm" onclick={() => void refreshPluginOrder(true)}>{t("重试")}</button>
          </div>
        {:else if pluginReport}
          <div class="conflict-summary">
            <span class="tag">{t("{0} 个激活插件", [pluginReport.total])}</span>
            {#if pluginReport.duplicatedCount > 0}
              <span class="tag gold">{t("{0} 个同名插件重复提供", [pluginReport.duplicatedCount])}</span>
            {/if}
            {#if pluginReport.manual}
              <span class="tag gold">{t("手动排序")}</span>
            {/if}
          </div>
          <p class="conflict-note">
            {t("拖动可调整插件加载顺序，松手即保存为手动排序。官方 master 始终在最前，master 依赖优先保证。同名插件只加载最高优先级的那一份。")}
          </p>
          <div class="plugin-actions">
            <span class="muted">
              {locked
                ? t("游戏运行中，退出后可修改")
                : pluginCanDrag
                  ? t("拖动排序，松手即保存")
                  : t("取消「只看同名重复」后可拖动排序")}
            </span>
            <div class="plugin-action-buttons">
              <button
                class={`btn btn-sm mod-compact-btn${pluginCompact ? " active" : ""}`}
                onclick={togglePluginCompact}
                aria-pressed={pluginCompact}
                title={t("紧凑模式：只显示序号与插件名称")}
              >
                <Icon name="minimize" size={13} />{t("紧凑模式")}
              </button>
              {#if pluginReport.manual}
                <button class="btn btn-sm" onclick={() => void autoSortPlugins()} disabled={pluginSaving || locked}>
                  {t("恢复自动排序")}
                </button>
              {/if}
            </div>
          </div>
          <div class="plugin-search-wrap">
            <div class="mod-search-row">
              <span class="mod-search-icon"><Icon name="search" size={14} /></span>
              <input
                class="conflict-search plugin-search-input"
                type="search"
                placeholder={t("搜索插件或 Mod 名…")}
                aria-label={t("搜索插件或 Mod 名")}
                bind:value={pluginQuery}
              />
            </div>
            {#if pluginSearchActive}
              <div
                class="mod-search-results plugin-search-results"
                role="listbox"
                aria-label={t("插件搜索结果")}
              >
                <div class="mod-search-results-head">
                  {t("找到 {0} / {1} 个插件", [pluginSearchMatches.length, pluginSearchTotal])}
                </div>
                {#if pluginSearchMatches.length === 0}
                  <p class="mod-search-empty">{t("没有匹配的插件")}</p>
                {:else}
                  {#each pluginSearchMatches as match (`${match.disabled ? "d" : "a"}:${match.entry.name}`)}
                    <button
                      type="button"
                      class="mod-search-result"
                      onclick={() => void jumpToPluginSearchResult(match.entry.name, match.disabled)}
                    >
                      <span class="mod-search-result-index">
                        {match.disabled ? "—" : String(match.entry.index).padStart(2, "0")}
                      </span>
                      <span class="mod-search-result-name">{match.entry.name}</span>
                      {#if match.disabled}
                        <span class="tag">{t("已禁用")}</span>
                      {/if}
                    </button>
                  {/each}
                {/if}
              </div>
            {/if}
          </div>
          <label class="conflict-check">
            <input type="checkbox" bind:checked={pluginDuplicateOnly} />
            {t("只看同名重复")}
          </label>
          {#if pluginFiltered.length === 0}
            <p class="conflict-empty">{t("没有匹配的插件")}</p>
          {:else}
            <div
              class={`conflict-list${pluginDrag ? " plugin-dragging" : ""}${pluginCompact ? " plugin-compact" : ""}${pluginDisabledExpanded && pluginReport.disabled.length > 0 ? " plugin-disabled-open" : ""}`}
              bind:this={pluginListEl}
            >
              {#each pluginVisible as entry (entry.index)}
                <div
                  class={`plugin-row${entry.duplicate ? " duplicate" : ""}${pluginDrag?.active === true && pluginDrag.id === entry.index - 1 ? " dragging" : ""}${flashPluginName === entry.name.toLowerCase() ? " flash" : ""}`}
                  role="listitem"
                  data-plugin-key={entry.index - 1}
                  data-plugin-order={entry.index}
                  data-plugin-name={entry.name}
                  onpointerdown={(event) => beginPluginDrag(event, entry.index - 1)}
                  onpointermove={movePluginDrag}
                  onpointerup={(event) => endPluginDrag(event)}
                  onpointercancel={(event) => endPluginDrag(event, true)}
                >
                  <span class="plugin-grip" title={t("拖动调整插件顺序")} aria-hidden="true">
                    <Icon name="grip" size={16} stroke={2.4} />
                  </span>
                  <span class="plugin-index">{entry.index}</span>
                  <div class="plugin-main">
                    <div class="plugin-name-line">
                      <span class="plugin-name" title={entry.name}>{entry.name}</span>
                      <span class="tag">{entry.isLight ? "ESL" : entry.name.toLowerCase().endsWith(".esm") ? "ESM" : "ESP"}</span>
                    </div>
                    <div class="plugin-meta">
                      <span>{entry.sourceModName ?? t("游戏本体")}</span>
                      {#if entry.masterCount > 0}
                        <span class="muted"> · {t("{0} 个 master", [entry.masterCount])}</span>
                      {/if}
                    </div>
                    {#if entry.duplicate}
                      <div class="plugin-dup">
                        {t("同名 {0} 份：{1}（仅最高优先级生效）", [entry.providerModNames.length, entry.providerModNames.join(" → ")])}
                      </div>
                    {/if}
                  </div>
                  {#if !isOfficialPlugin(entry.name)}
                    <button
                      class="plugin-hide"
                      title={t("单独禁用这个插件")}
                      onclick={() => void togglePlugin(entry, false)}
                      disabled={pluginSaving || locked}
                    >
                      {t("禁用")}
                    </button>
                  {/if}
                </div>
              {/each}
            </div>
            {#if pluginFiltered.length > pluginVisible.length}
              <button class="btn btn-sm conflict-more" onclick={() => (pluginLimit += 200)}>
                {t("显示更多（还有 {0} 条）", [pluginFiltered.length - pluginVisible.length])}
              </button>
            {/if}
          {/if}
          {#if pluginReport.disabled.length > 0}
            <div class="plugin-disabled-head">
              <span>{t("已禁用的插件（{0}）", [pluginReport.disabled.length])}</span>
              <button
                type="button"
                class="plugin-disabled-toggle"
                onclick={() => (pluginDisabledExpanded = !pluginDisabledExpanded)}
                aria-expanded={pluginDisabledExpanded}
                aria-controls="plugin-disabled-list"
                aria-label={pluginDisabledExpanded ? t("收起已禁用的插件") : t("展开已禁用的插件")}
              >
                <Icon name={pluginDisabledExpanded ? "chevronDown" : "chevronUp"} size={11} />
                {pluginDisabledExpanded ? t("收起") : t("展开")}
              </button>
            </div>
            {#if pluginDisabledExpanded}
              <button
                type="button"
                class={`plugin-disabled-resize${pluginDisabledResize ? " resizing" : ""}`}
                aria-label={t("拖动调节已禁用插件列表高度")}
                onpointerdown={beginPluginDisabledResize}
                onpointermove={movePluginDisabledResize}
                onpointerup={endPluginDisabledResize}
                onpointercancel={endPluginDisabledResize}
                onlostpointercapture={endPluginDisabledResize}
                onkeydown={onPluginDisabledResizeKeydown}
              >
                <span aria-hidden="true"></span>
              </button>
              <div
                id="plugin-disabled-list"
                class={`plugin-disabled-list${pluginCompact ? " plugin-compact" : ""}`}
                style={pluginDisabledHeight !== null ? `height: ${pluginDisabledHeight}px` : undefined}
                bind:this={pluginDisabledListEl}
              >
                {#each pluginReport.disabled as entry (entry.name)}
                  <div
                    class={`plugin-row disabled-plugin${flashPluginName === entry.name.toLowerCase() ? " flash" : ""}`}
                    data-plugin-name={entry.name}
                  >
                    <div class="plugin-main">
                      <div class="plugin-name-line">
                        <span class="plugin-name">{entry.name}</span>
                        <span class="tag">{entry.isLight ? "ESL" : entry.name.toLowerCase().endsWith(".esm") ? "ESM" : "ESP"}</span>
                      </div>
                      <div class="plugin-meta">
                        <span>{entry.sourceModName ?? t("游戏本体")}</span>
                      </div>
                    </div>
                    <button class="btn btn-sm" onclick={() => void togglePlugin(entry, true)} disabled={pluginSaving || locked}>
                      {t("启用")}
                    </button>
                  </div>
                {/each}
              </div>
            {/if}
          {/if}
        {:else}
          <p class="conflict-empty">{t("暂无插件数据")}</p>
        {/if}
      {:else if conflictTab === "snapshots"}
        {#if snapshotLoading && snapshotList.length === 0}
          <div class="conflict-status">
            <span class="spinner" style="width:14px;height:14px;"></span>
            {t("正在读取排序快照…")}
          </div>
        {:else if snapshotError && snapshotList.length === 0}
          <div class="conflict-status conflict-error">
            <span>{t("无法读取排序快照：{0}", [snapshotError])}</span>
            <button class="btn btn-sm" onclick={() => void refreshSnapshots(true)}>{t("重试")}</button>
          </div>
        {:else}
          <div class="snapshot-create">
            <input
              class="conflict-search"
              type="text"
              bind:value={snapshotLabel}
              placeholder={t("给快照起个名字（可选）…")}
              aria-label={t("排序快照名称")}
            />
            <button class="btn btn-sm btn-primary" onclick={() => void createSnapshot()} disabled={snapshotSaving || locked}>
              {t("保存当前排序")}
            </button>
          </div>
          <p class="conflict-note">
            {t("每次排序或启用状态变化后会自动留一份快照（保留最近 30 份）；也可手动命名保存。恢复快照会还原 Mod 顺序、启用状态和插件顺序。")}
          </p>
          {#if snapshotList.length === 0}
            <p class="conflict-empty">{t("还没有排序快照")}</p>
          {:else}
            <div class="conflict-list">
              {#each snapshotList as snapshot (snapshot.id)}
                <div class="snapshot-row">
                  <div class="snapshot-main">
                    <div class="snapshot-title-line">
                      <span class="snapshot-title">{snapshot.kind === "manual" ? snapshot.label : t("自动保存")}</span>
                      <span class={`tag${snapshot.kind === "manual" ? " gold" : ""}`}>
                        {snapshot.kind === "manual" ? t("手动") : t("自动")}
                      </span>
                    </div>
                    <div class="snapshot-meta">
                      {formatDateTime(snapshot.createdAt)} · {t("{0} 个 Mod · {1} 个插件", [snapshot.mods.filter((mod) => mod.enabled).length, snapshot.pluginOrder.length])}
                    </div>
                  </div>
                  <div class="snapshot-actions">
                    <button class="btn btn-sm" onclick={() => void restoreSnapshot(snapshot)} disabled={snapshotSaving || locked}>
                      {t("恢复")}
                    </button>
                    <button
                      class="btn-icon danger"
                      title={t("删除")}
                      aria-label={t("删除")}
                      onclick={() => void deleteSnapshot(snapshot)}
                      disabled={snapshotSaving || locked}
                    >
                      <Icon name="trash" size={14} />
                    </button>
                  </div>
                </div>
              {/each}
            </div>
          {/if}
        {/if}
      {:else if conflictTab === "presets"}
        {#if presetLoading && presetList.presets.length === 0}
          <div class="conflict-status">
            <span class="spinner" style="width:14px;height:14px;"></span>
            {t("正在读取预设…")}
          </div>
        {:else if presetError && presetList.presets.length === 0}
          <div class="conflict-status conflict-error">
            <span>{t("无法读取预设：{0}", [presetError])}</span>
            <button class="btn btn-sm" onclick={() => void refreshPresets(true)}>{t("重试")}</button>
          </div>
        {:else}
          <div class="preset-toolbar">
            <button class="btn btn-sm btn-primary" onclick={() => (presetCreateOpen = !presetCreateOpen)} disabled={presetSaving || locked}>
              <Icon name="plus" size={13} />{t("保存当前为预设")}
            </button>
          </div>

          {#if presetCreateOpen}
            <div class="preset-form">
              <input
                class="preset-input"
                type="text"
                bind:value={presetName}
                placeholder={t("预设名称，如：ENB 夜晚")}
                aria-label={t("预设名称")}
                maxlength="60"
              />
              <Select variant="compact" ariaLabel={t("预设类型")} bind:value={presetKind} options={presetKindOptions} />
              <input
                class="preset-input"
                type="text"
                bind:value={presetNote}
                placeholder={t("备注（可选）")}
                aria-label={t("预设备注")}
                maxlength="200"
              />
              <button class="btn btn-sm btn-primary" onclick={() => void createPreset()} disabled={presetSaving || locked}>
                {t("保存")}
              </button>
              <button class="btn btn-sm" onclick={() => (presetCreateOpen = false)} disabled={presetSaving}>
                {t("取消")}
              </button>
            </div>
          {/if}

          {#if presetList.presets.length === 0}
            <p class="conflict-empty">{t("还没有预设。点击上方「保存当前为预设」，就能把当前的 Mod 启用状态和排序保存下来。")}</p>
          {:else}
            <input
              class="conflict-search"
              type="search"
              placeholder={t("搜索预设名称或备注…")}
              aria-label={t("搜索预设")}
              bind:value={presetQuery}
            />
            <p class="conflict-note">{t("点「切换」即可一键切换预设；切换前会自动存一份排序快照。")}</p>
            {#if presetFiltered.length === 0}
              <p class="conflict-empty">{t("没有匹配的预设")}</p>
            {:else}
              <div class="conflict-list">
                {#each presetFiltered as preset (preset.id)}
                  <div class="preset-manage-row">
                    {#if presetEditingId === preset.id}
                      <div class="preset-edit-form">
                        <input
                          class="conflict-search"
                          type="text"
                          bind:value={presetEditName}
                          placeholder={t("预设名称")}
                          aria-label={t("预设名称")}
                        />
                        <input
                          class="conflict-search"
                          type="text"
                          bind:value={presetEditNote}
                          placeholder={t("备注（可选）")}
                          aria-label={t("预设备注")}
                        />
                        <div class="preset-manage-actions">
                          <button class="btn btn-sm btn-primary" onclick={() => void savePresetEdit(preset)} disabled={presetSaving || locked}>{t("保存")}</button>
                          <button class="btn btn-sm" onclick={cancelEditPreset} disabled={presetSaving}>{t("取消")}</button>
                        </div>
                      </div>
                    {:else}
                      <div class="preset-manage-main">
                        <div class="snapshot-title-line">
                          <span class="preset-manage-name">{preset.name}</span>
                          <span class="tag">{presetKindLabel(preset.kind)}</span>
                          {#if presetList.activeId === preset.id}<span class="tag gold">{t("使用中")}</span>{/if}
                        </div>
                        {#if preset.note}<div class="snapshot-meta">{preset.note}</div>{/if}
                        <div class="snapshot-meta">
                          {t("{0} 个 Mod 启用 · 更新于 {1}", [presetEnabledCount(preset), formatDateTime(preset.updatedAt)])}
                        </div>
                      </div>
                      <div class="preset-manage-actions">
                        <button class="btn btn-sm" onclick={() => (presetConfirm = { action: "apply", preset })} disabled={presetSaving || locked}>{t("切换")}</button>
                        <button class="btn btn-sm" onclick={() => (presetConfirm = { action: "overwrite", preset })} disabled={presetSaving || locked}>{t("用当前状态覆盖")}</button>
                        <button class="btn btn-sm" onclick={() => beginEditPreset(preset)} disabled={presetSaving || locked}>{t("编辑")}</button>
                        <button
                          class="btn-icon danger"
                          title={t("删除")}
                          aria-label={t("删除")}
                          onclick={() => (presetConfirm = { action: "delete", preset })}
                          disabled={presetSaving || locked}
                        >
                          <Icon name="trash" size={14} />
                        </button>
                      </div>
                    {/if}
                  </div>
                {/each}
              </div>
            {/if}
          {/if}
        {/if}
      {/if}
    </aside>
  {/if}
</div>

<Modal
  open={wizard !== null}
  title={t("导入 Mod")}
  subtitle={(wizard?.preview.fomod?.steps.length ?? 0) > 0
    ? t("预扫描完成，请按向导选择要安装的选项。")
    : t("预扫描完成，请确认各分组的安装位置。")}
  width="760px"
  onClose={cancelWizard}
>
  {#if wizard}
    <div class="archive-summary" bind:this={modalTop}>
      <strong class="archive-name" title={wizard.path}>{fileName(wizard.path)}</strong>
      <span class="tag">{t("{0} 个文件", [wizard.preview.totalFiles])}</span>
      <span class="tag">{formatBytes(wizard.preview.totalBytes)}</span>
      {#if wizard.preview.fomodPresent}<span class="tag gold">{t("含 FOMOD")}</span>{/if}
    </div>

    {#if wizard.preview.fomod && wizard.preview.fomod.steps.length > 0}
      <div class="fomod-head">
        <strong>{wizard.preview.fomod.moduleName}</strong>
        <span class="tag">{t("第 {0} / {1} 步", [wizard.fomodStep + 1, wizard.preview.fomod.steps.length])}</span>
      </div>
      {#each wizard.preview.fomod.steps as step, stepIndex}
        {#if stepIndex === wizard.fomodStep}
          <h4 class="fomod-step-name">{step.name || t("步骤 {0}", [stepIndex + 1])}</h4>
          {#each step.groups as group}
            <div class="fomod-group">
              <div class="fomod-group-head">
                <strong>{group.name}</strong>
                <span class="tag">{group.kind}</span>
              </div>
              {#each group.plugins as plugin (plugin.id)}
                <label class="fomod-plugin" class:selected={fomodChosen(plugin.id)}>
                  <input
                    type="checkbox"
                    checked={fomodChosen(plugin.id)}
                    disabled={plugin.locked || installing !== null}
                    onchange={() => toggleFomod(group, plugin)}
                  />
                  <span class="fomod-plugin-copy">
                    <strong>{plugin.name}</strong>
                    {#if plugin.description}
                      <small title={plugin.description}>{plugin.description}</small>
                    {/if}
                    {#if plugin.image}
                      {#await loadFomodImage(wizard.path, plugin.image) then src}
                        {#if src}
                          <img class="fomod-image" src={src} alt={plugin.name} loading="lazy" />
                        {/if}
                      {/await}
                    {/if}
                  </span>
                </label>
              {/each}
            </div>
          {/each}
          <div class="fomod-nav">
            <button class="btn" onclick={() => moveFomodStep(-1)} disabled={wizard.fomodStep === 0}>
              {t("上一步")}
            </button>
            {#if wizard.fomodStep < wizard.preview.fomod.steps.length - 1}
              <button class="btn" onclick={() => moveFomodStep(1)}>{t("下一步")}</button>
            {/if}
          </div>
          {#if fomodNeedsPick}
            <p class="fomod-pick-hint">{t("请至少选择一个要安装的选项，再开始导入。")}</p>
          {/if}
        {/if}
      {/each}
    {:else}
      {#each wizard.preview.warnings as warning}
        <div class="notice-strip warning import-notice">
          <span class="notice-icon"><Icon name="alert" size={15} /></span>
          <span>{warning}</span>
        </div>
      {/each}

      {#if wizard.choices.length === 0}
        <p class="muted empty-groups">{t("压缩包内没有可安装的文件")}</p>
      {:else}
        <div class="group-list">
          {#each wizard.choices as choice (choice.prefix)}
            <div class="group-row">
              <div class="group-main">
                <div class="group-head">
                  <span class="group-prefix">
                    {choice.prefix || t("压缩包根目录的散落文件")}
                  </span>
                  <span class="tag">{t("{0} 个文件", [choice.group.fileCount])}</span>
                  <span class="tag">{formatBytes(choice.group.sizeBytes)}</span>
                </div>
                {#if choice.group.samples.length > 0}
                  <div class="group-samples muted" title={choice.group.samples.join("\n")}>
                    {choice.group.samples.slice(0, 3).join("  ·  ")}
                  </div>
                {/if}
              </div>
              <div class="group-picker">
                <Select
                  variant="compact"
                  value={choice.kind}
                  disabled={installing !== null}
                  ariaLabel={t("{0} 的安装位置", [choice.prefix || "压缩包根目录的散落文件"])}
                  options={KIND_OPTIONS}
                  onValueChange={(next) => (choice.kind = next as ArchiveGroupKind)}
                />
              </div>
            </div>
          {/each}
        </div>
      {/if}

      <p class="muted config-hint">{t("仅当压缩包内含 INI 预设时使用，会写入本实例配置")}</p>
    {/if}
  {/if}
  {#snippet footer()}
    {#if installing}
      <div class="modal-install-status">
        <div class="modal-install-line">
          <span class="spinner" style="width: 14px; height: 14px;"></span>
          <span class="modal-install-label">
            {t("正在{0} {1} / {2}：{3}", ["安装", installing.current, installing.total, installing.name])}
          </span>
          {#if installPercent !== null}
            <span class="install-percent">{t("解压 {0}%", [installPercent])}</span>
          {/if}
        </div>
        <div class="modal-progress">
          <span style={`width: ${installPercent ?? (installing.current / installing.total) * 100}%`}></span>
        </div>
      </div>
    {/if}
    <button class="btn" onclick={cancelWizard} disabled={installing !== null}>{t("取消")}</button>
    <button class="btn btn-primary" onclick={confirmWizard} disabled={installing !== null || fomodNeedsPick || locked}>
      {#if installing}<span class="spinner" style="width: 14px; height: 14px;"></span>{/if}
      {installing ? t("正在导入") : t("开始导入")}
    </button>
  {/snippet}
</Modal>

<Modal
  open={removeTarget !== null}
  title={t("移除 Mod")}
  width="440px"
  onClose={() => {
    if (!removing) removeTarget = null;
  }}
>
  <div class="modal-icon-badge danger"><Icon name="trash" size={19} /></div>
  <div class="modal-copy">
    {t("将从本实例中删除 ")}<strong>{removeTarget?.name ?? t("这个 Mod")}</strong>{t(" 的文件与配置。")}
    {t("这不会影响共享游戏本体，也不会影响其他实例。")}
  </div>
  <div class="form-actions" style="margin-top:20px;">
    <button class="btn" onclick={() => (removeTarget = null)} disabled={removing}>{t("取消")}</button>
    <button class="btn btn-danger" onclick={confirmRemove} disabled={removing || locked}>
      {#if removing}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
      {t("确认移除")}
    </button>
  </div>
</Modal>

<Modal
  open={presetConfirm !== null}
  title={presetConfirm?.action === "delete"
    ? t("删除预设")
    : presetConfirm?.action === "overwrite"
      ? t("覆盖预设")
      : t("切换预设")}
  width="460px"
  onClose={() => {
    if (!presetSaving) presetConfirm = null;
  }}
>
  {#if presetConfirm}
    <div class="modal-copy">
      {#if presetConfirm.action === "apply"}
        {t("将把当前实例切换到预设「{0}」：按它保存的状态启用 / 停用 Mod，并恢复 Mod 顺序与插件顺序。切换前会自动把现在的状态存成一份排序快照，可在「排序快照」页签恢复。", [presetConfirm.preset.name])}
      {:else if presetConfirm.action === "overwrite"}
        {t("将用当前状态覆盖预设「{0}」保存的 Mod 启用状态、顺序和插件顺序。原来的预设状态无法恢复。", [presetConfirm.preset.name])}
      {:else}
        {t("将删除预设「{0}」。这不会改动 Mod 或排序，只会删掉这个预设。", [presetConfirm.preset.name])}
      {/if}
    </div>
    <div class="form-actions" style="margin-top:20px;">
      <button class="btn" onclick={() => (presetConfirm = null)} disabled={presetSaving}>{t("取消")}</button>
      <button
        class={`btn ${presetConfirm.action === "delete" ? "btn-danger" : "btn-primary"}`}
        onclick={() => void confirmPresetAction()}
        disabled={presetSaving || locked}
      >
        {#if presetSaving}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
        {presetConfirm.action === "apply"
          ? t("切换到此预设")
          : presetConfirm.action === "overwrite"
            ? t("确认覆盖")
            : t("确认删除")}
      </button>
    </div>
  {/if}
</Modal>

<style>
  .archive-summary {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    margin-bottom: 12px;
  }

  .archive-name {
    min-width: 0;
    overflow: hidden;
    color: var(--text);
    font-size: 13.5px;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .import-notice {
    margin-bottom: 10px;
  }

  .notice-icon {
    display: inline-flex;
    flex: 0 0 auto;
    margin-top: 2px;
  }

  .group-list {
    display: flex;
    flex-direction: column;
    max-height: 360px;
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: 12px;
    background: var(--surface-soft);
  }

  .empty-groups {
    padding: 18px 0;
    font-size: 12px;
    text-align: center;
  }

  .group-row {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 11px 13px;
    border-bottom: 1px solid var(--border);
  }

  .group-row:last-child {
    border-bottom: 0;
  }

  .group-main {
    flex: 1;
    min-width: 0;
  }

  .group-head {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    min-width: 0;
  }

  .group-prefix {
    min-width: 0;
    max-width: 100%;
    color: var(--text);
    font-size: 12.5px;
    font-weight: 550;
    overflow-wrap: anywhere;
  }

  .group-samples {
    margin-top: 4px;
    overflow: hidden;
    font-size: 10.5px;
    line-height: 1.5;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .group-picker {
    position: relative;
    flex: 0 0 auto;
  }

  .config-hint {
    margin-top: 10px;
    font-size: 11px;
    line-height: 1.6;
  }

  .mods-layout {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 360px;
    gap: 14px;
    align-items: start;
  }

  .mods-layout:not(.conflict-open) {
    grid-template-columns: minmax(0, 1fr);
  }

  .mods-main {
    min-width: 0;
  }

  .conflict-badge {
    cursor: pointer;
    font-family: inherit;
    color: var(--gold-strong) !important;
    border-color: rgba(var(--gold-rgb), 0.28) !important;
    background: rgba(var(--gold-rgb), 0.09) !important;
  }

  .conflict-badge:hover {
    border-color: rgba(var(--gold-rgb), 0.5) !important;
  }

  .conflict-panel {
    position: sticky;
    top: 14px;
    display: flex;
    flex-direction: column;
    gap: 9px;
    min-width: 0;
    /* 40px 标题栏 + 上下各 14px 留白：粘性侧栏的底边始终留在窗口内。 */
    max-height: calc(100vh - 68px);
    padding: 14px 13px 12px;
  }

  .conflict-panel-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px;
  }

  .conflict-panel-title strong {
    font-size: 13px;
  }

  .conflict-panel-title p {
    margin-top: 2px;
    color: var(--muted-2);
    font-size: 10.5px;
    line-height: 1.5;
  }

  .conflict-tabs {
    display: flex;
    gap: 4px;
    padding: 3px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface-soft);
  }

  .conflict-tab {
    display: inline-flex;
    flex: 1;
    align-items: center;
    justify-content: center;
    gap: 4px;
    min-width: 0;
    min-height: 30px;
    padding: 0 3px;
    border-radius: 8px;
    color: var(--muted);
    font-size: 11.5px;
    font-weight: 550;
    white-space: nowrap;
  }

  .conflict-tab.active {
    background: rgba(var(--accent-rgb), 0.14);
    color: var(--accent-strong);
  }

  .conflict-tab-count {
    color: var(--muted-2);
    font-size: 10px;
    font-variant-numeric: tabular-nums;
  }

  .conflict-summary {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    font-size: 10.5px;
    line-height: 1.5;
  }

  .conflict-note {
    color: var(--muted-2);
    font-size: 10.5px;
    line-height: 1.55;
  }

  .conflict-search {
    width: 100%;
    min-height: 32px;
    padding: 0 10px;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface-soft);
    color: var(--text);
    font-size: 12px;
    outline: none;
  }

  .conflict-search:focus-visible {
    border-color: rgba(var(--gold-rgb), 0.5);
    box-shadow: 0 0 0 3px rgba(var(--gold-rgb), 0.12);
  }

  .conflict-check {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--muted);
    font-size: 11px;
    cursor: pointer;
  }

  .plugin-search-wrap {
    position: relative;
    z-index: 40;
    flex: 0 0 auto;
    width: 100%;
  }

  .plugin-search-input {
    padding-left: 32px;
  }

  .plugin-search-results .mod-search-result-name {
    flex: 1;
  }

  .plugin-search-results .tag {
    flex: 0 0 auto;
  }

  .conflict-scope {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 5px 8px;
    border: 1px solid rgba(var(--gold-rgb), 0.24);
    border-radius: 8px;
    background: rgba(var(--gold-rgb), 0.07);
    color: var(--gold-strong);
    font-size: 10.5px;
  }

  .conflict-scope span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .link-btn {
    flex: 0 0 auto;
    color: var(--accent-strong);
    font-size: 10.5px;
    text-decoration: underline;
  }

  .conflict-status {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 14px 2px;
    color: var(--muted);
    font-size: 11.5px;
  }

  .conflict-error {
    flex-wrap: wrap;
  }

  .conflict-empty {
    padding: 22px 0;
    color: var(--muted);
    font-size: 11.5px;
    text-align: center;
  }

  .conflict-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-height: 0;
    max-height: 55vh;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding-right: 2px;
  }

  .conflict-item {
    padding: 8px 9px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface-soft);
  }

  .conflict-path {
    color: var(--text);
    font-size: 11.5px;
    font-weight: 550;
    line-height: 1.4;
    overflow-wrap: anywhere;
  }

  .conflict-meta {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
    margin-top: 3px;
    color: var(--muted);
    font-size: 10px;
  }

  .conflict-chain {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin-top: 6px;
  }

  .conflict-provider {
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 2px 4px;
    border-radius: 6px;
    color: var(--muted);
    font-size: 10.5px;
  }

  .conflict-provider.winner {
    background: rgba(var(--gold-rgb), 0.08);
    color: var(--text);
  }

  .conflict-rank {
    width: 17px;
    flex: 0 0 auto;
    color: var(--muted-2);
    font-size: 10px;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .conflict-provider-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .conflict-provider-size {
    flex: 0 0 auto;
    color: var(--muted-2);
    font-size: 10px;
    font-variant-numeric: tabular-nums;
  }

  .conflict-role {
    width: 42px;
    flex: 0 0 auto;
    color: var(--muted-2);
    font-size: 9.5px;
    text-align: right;
  }

  .conflict-provider.winner .conflict-role {
    color: var(--gold-strong);
    font-weight: 600;
  }

  .conflict-more {
    width: 100%;
    justify-content: center;
    margin-top: 2px;
  }

  .plugin-row {
    display: flex;
    gap: 8px;
    padding: 7px 8px;
    border: 1px solid var(--border);
    border-radius: 9px;
    background: var(--surface-soft);
  }

  .plugin-row.duplicate {
    border-color: rgba(var(--gold-rgb), 0.3);
    background: rgba(var(--gold-rgb), 0.05);
  }

  .plugin-index {
    width: 22px;
    flex: 0 0 auto;
    padding-top: 1px;
    color: var(--muted-2);
    font-size: 10px;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .plugin-main {
    flex: 1;
    min-width: 0;
  }

  .plugin-name-line {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
  }

  .plugin-name {
    font-size: 11px;
    font-weight: 550;
    line-height: 1.4;
    overflow-wrap: anywhere;
  }

  .plugin-meta {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin-top: 2px;
    color: var(--muted);
    font-size: 10px;
  }

  .plugin-dup {
    margin-top: 4px;
    color: var(--gold-strong);
    font-size: 10px;
    line-height: 1.45;
    overflow-wrap: anywhere;
  }

  .plugin-actions {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 10.5px;
  }

  .plugin-action-buttons {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 6px;
  }

  .plugin-grip {
    display: inline-flex;
    width: 16px;
    flex: 0 0 auto;
    align-items: center;
    color: var(--grip-ink);
    cursor: grab;
    opacity: 1;
  }

  .plugin-row:hover .plugin-grip {
    opacity: 1;
  }

  .conflict-list.plugin-dragging {
    user-select: none;
  }

  .conflict-list.plugin-dragging .plugin-row {
    transition: none;
    will-change: transform;
  }

  .conflict-list.plugin-compact .plugin-row,
  .plugin-disabled-list.plugin-compact .plugin-row {
    padding: 4px 8px;
  }

  .conflict-list.plugin-compact .plugin-meta,
  .conflict-list.plugin-compact .plugin-dup,
  .plugin-disabled-list.plugin-compact .plugin-meta {
    display: none;
  }

  .plugin-row.dragging {
    position: relative;
    z-index: 20;
    opacity: 1;
    cursor: grabbing;
    border-color: rgba(var(--accent-rgb), 0.55);
    background: var(--surface-raised);
    box-shadow:
      inset 0 0 0 1px rgba(var(--accent-rgb), 0.55),
      0 10px 24px rgba(0, 0, 0, 0.3);
    transition: none;
    will-change: transform;
  }

  .plugin-hide {
    flex: 0 0 auto;
    align-self: center;
    padding: 3px 5px;
    border-radius: 6px;
    color: var(--muted-2);
    font-size: 10px;
  }

  .plugin-hide:hover {
    color: #ffb4b4;
    background: var(--danger-soft);
  }

  .plugin-disabled-head {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 4px;
    color: var(--muted);
    font-size: 10.5px;
    font-weight: 600;
  }

  .plugin-disabled-toggle {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    min-height: 24px;
    padding: 2px 8px;
    border: 1px solid var(--border);
    border-radius: 7px;
    background: var(--surface-soft);
    color: var(--muted);
    font-family: inherit;
    font-size: 10px;
    font-weight: 550;
    line-height: 1;
    cursor: pointer;
  }

  .plugin-disabled-toggle:hover,
  .plugin-disabled-toggle:focus-visible {
    color: var(--text);
    border-color: rgba(var(--accent-rgb), 0.45);
    background: rgba(var(--accent-rgb), 0.08);
    outline: none;
  }

  .conflict-panel.plugin-pane-open {
    height: calc(100vh - 68px);
  }

  .conflict-panel.resizing {
    user-select: none;
  }

  .conflict-list.plugin-disabled-open {
    flex: 1 1 0;
    min-height: 64px;
    max-height: none;
  }

  .plugin-disabled-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    flex: 0 1 auto;
    height: 32vh;
    min-height: 88px;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding-right: 2px;
  }

  .plugin-disabled-resize {
    display: flex;
    flex: 0 0 auto;
    align-items: center;
    justify-content: center;
    width: 100%;
    height: 14px;
    margin: -3px 0;
    padding: 0;
    border: 0;
    background: transparent;
    cursor: ns-resize;
    touch-action: none;
  }

  .plugin-disabled-resize span {
    display: block;
    width: 42px;
    height: 4px;
    border-radius: 99px;
    background: var(--border);
    transition: width 0.16s ease, background 0.16s ease;
  }

  .plugin-disabled-resize:hover span,
  .plugin-disabled-resize:focus-visible span,
  .plugin-disabled-resize.resizing span {
    width: 58px;
    background: rgba(var(--accent-rgb), 0.65);
  }

  .plugin-disabled-resize:focus-visible {
    outline: none;
  }

  .disabled-plugin {
    opacity: 0.68;
  }

  .conflict-promote {
    flex: 0 0 auto;
    color: var(--accent-strong);
    font-size: 9.5px;
    text-decoration: underline;
  }

  .conflict-promote:hover {
    color: var(--text);
  }

  .snapshot-create {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .snapshot-create .conflict-search {
    flex: 1;
    min-width: 0;
  }

  .snapshot-row {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 8px 9px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface-soft);
  }

  .snapshot-main {
    flex: 1;
    min-width: 0;
  }

  .snapshot-title-line {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
  }

  .snapshot-title {
    font-size: 11.5px;
    font-weight: 550;
    overflow-wrap: anywhere;
  }

  .snapshot-meta {
    margin-top: 2px;
    color: var(--muted);
    font-size: 10px;
  }

  .snapshot-actions {
    display: flex;
    align-items: center;
    gap: 4px;
    flex: 0 0 auto;
  }

  .preset-form {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
  }

  .preset-input {
    height: 30px;
    padding: 0 8px;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface-soft);
    color: var(--text);
    font-size: 11.5px;
  }

  .preset-input {
    flex: 1 1 130px;
    min-width: 0;
  }

  .preset-toolbar {
    display: flex;
    align-items: center;
    gap: 6px;
  }


  .preset-manage-row {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px 9px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface-soft);
  }

  .preset-manage-main {
    min-width: 0;
  }

  .preset-manage-name {
    font-size: 11.5px;
    font-weight: 550;
    overflow-wrap: anywhere;
  }

  .preset-manage-actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px;
  }

  .preset-edit-form {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  @media (max-width: 1050px) {
    .mods-layout {
      grid-template-columns: minmax(0, 1fr);
    }

    .conflict-panel {
      position: static;
      max-height: none;
    }

    .conflict-list {
      max-height: 420px;
    }
  }

  .mod-search-wrap {
    position: relative;
    width: 100%;
    margin-bottom: 10px;
    z-index: 30;
  }

  .mod-search-row {
    position: relative;
    display: block;
    width: 100%;
  }

  .mod-search-icon {
    position: absolute;
    left: 13px;
    top: 50%;
    display: inline-flex;
    color: var(--muted-2);
    transform: translateY(-50%);
    pointer-events: none;
  }

  .mod-search-input {
    min-width: 0;
    width: 100%;
    max-width: none;
    padding-left: 35px;
  }

  .mod-search-results {
    position: absolute;
    top: calc(100% + 4px);
    left: 0;
    z-index: 60;
    width: 100%;
    max-height: min(360px, calc(100vh - 150px));
    overflow-y: auto;
    overscroll-behavior: contain;
    margin: 0;
    padding: 5px;
    border: 1px solid var(--border);
    border-radius: 12px;
    background: var(--surface-solid);
    box-shadow: 0 14px 32px rgba(0, 0, 0, 0.22);
  }

  .mod-search-results-head {
    padding: 5px 8px 6px;
    color: var(--muted);
    font-size: 10.5px;
  }

  .mod-search-result {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 8px 9px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .mod-search-result:hover,
  .mod-search-result:focus-visible {
    background: rgba(var(--accent-rgb), 0.12);
    outline: none;
  }

  .mod-search-result-index {
    flex: 0 0 auto;
    width: 22px;
    color: var(--muted-2);
    font-size: 10px;
    text-align: right;
  }

  .mod-search-result-name {
    min-width: 0;
    overflow: hidden;
    font-size: 12.5px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .mod-search-empty {
    margin: 10px 8px;
    color: var(--muted);
    font-size: 12.5px;
    text-align: center;
  }

  .conflict-refresh {
    margin-left: auto;
  }

  .mod-row {
    cursor: pointer;
  }

  .mod-row .mod-grip {
    cursor: grab;
  }

  .mod-row.dragging {
    cursor: grabbing;
  }

  .mod-row.selected {
    border-color: rgba(var(--accent-rgb), 0.5);
    background: rgba(var(--accent-rgb), 0.08);
    box-shadow: inset 0 0 0 1px rgba(var(--accent-rgb), 0.5);
  }

  .mod-row:focus-visible {
    outline: 2px solid var(--gold);
    outline-offset: 2px;
  }

  @keyframes mod-flash {
    0% {
      background: rgba(var(--accent-rgb), 0.26);
      box-shadow: inset 0 0 0 2px rgba(var(--accent-rgb), 0.75);
    }
    55% {
      background: rgba(var(--accent-rgb), 0.18);
      box-shadow: inset 0 0 0 2px rgba(var(--accent-rgb), 0.55);
    }
    100% {
      background: rgba(var(--accent-rgb), 0);
      box-shadow: inset 0 0 0 2px rgba(var(--accent-rgb), 0);
    }
  }

  .mod-row.flash {
    animation: mod-flash 1.3s ease-out;
  }

  .mod-detail-panel {
    gap: 11px;
  }

  .mod-detail-panel > * {
    flex-shrink: 0;
  }

  .mod-detail-name {
    color: var(--text);
    font-size: 13px;
    font-weight: 600;
    line-height: 1.5;
    overflow-wrap: anywhere;
  }

  .mod-detail-tags {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }

  .mod-detail-meta {
    display: flex;
    flex-direction: column;
    gap: 7px;
    padding: 9px 10px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface-soft);
  }

  .mod-detail-meta-row {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    font-size: 10.5px;
    line-height: 1.5;
  }

  .mod-detail-meta-row span {
    width: 62px;
    flex: 0 0 auto;
    color: var(--muted-2);
  }

  .mod-detail-meta-row strong {
    flex: 1;
    min-width: 0;
    color: var(--muted);
    font-weight: 500;
    overflow-wrap: anywhere;
  }

  .mod-detail-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .mod-detail-section {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .mod-detail-section strong {
    color: var(--text);
    font-size: 12px;
    font-weight: 600;
  }

  .mod-detail-section .muted {
    font-size: 10.5px;
    font-variant-numeric: tabular-nums;
  }

  .mod-detail-section-head {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .mod-detail-compact-btn.active {
    border-color: rgba(var(--accent-rgb), 0.5);
    background: rgba(var(--accent-rgb), 0.12);
  }

  .mod-plugin-list {
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    gap: 5px;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding-right: 2px;
  }

  .mod-plugin-list.mod-plugin-dragging {
    user-select: none;
  }

  .mod-plugin-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 8px;
    border: 1px solid var(--border);
    border-radius: 9px;
    background: var(--surface-soft);
  }

  .mod-plugin-grip {
    display: inline-flex;
    width: 16px;
    flex: 0 0 auto;
    align-items: center;
    color: var(--grip-ink);
    cursor: grab;
    opacity: 1;
  }

  .mod-plugin-row:hover .mod-plugin-grip {
    opacity: 1;
  }

  .mod-plugin-row.dragging {
    position: relative;
    z-index: 20;
    opacity: 1;
    cursor: grabbing;
    border-color: rgba(var(--accent-rgb), 0.55);
    background: var(--surface-raised);
    box-shadow:
      inset 0 0 0 1px rgba(var(--accent-rgb), 0.55),
      0 10px 24px rgba(0, 0, 0, 0.3);
    transition: none;
    will-change: transform;
  }

  .mod-plugin-list.mod-plugin-compact .mod-plugin-row {
    padding: 4px 8px;
  }

  .mod-plugin-list.mod-plugin-compact .mod-plugin-meta {
    display: none;
  }

  .mod-plugin-disabled-head {
    margin-top: 4px;
    color: var(--muted);
    font-size: 10.5px;
    font-weight: 600;
  }

  .mod-plugin-disabled-list {
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-height: 0;
    max-height: 220px;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding-right: 2px;
  }

  .mod-plugin-row.disabled-plugin {
    opacity: 0.68;
  }

  .mod-plugin-disabled-list.mod-plugin-compact .mod-plugin-row {
    padding: 4px 8px;
  }

  .mod-plugin-disabled-list.mod-plugin-compact .mod-plugin-meta {
    display: none;
  }

  .mod-plugin-main {
    flex: 1;
    min-width: 0;
  }

  .mod-plugin-name {
    display: block;
    color: var(--text);
    font-size: 11px;
    font-weight: 550;
    line-height: 1.4;
    overflow-wrap: anywhere;
  }

  .mod-plugin-meta {
    margin-top: 2px;
    color: var(--muted-2);
    font-size: 10px;
  }

  .mod-plugin-row .tag {
    flex: 0 0 auto;
  }

  .plugin-row.flash,
  .mod-plugin-row.flash {
    animation: mod-flash 1.3s ease-out;
  }

  .mods-layout.locked .mod-row,
  .mods-layout.locked .plugin-row,
  .mods-layout.locked .mod-plugin-row {
    cursor: default;
  }

  .mods-layout.locked .mod-grip,
  .mods-layout.locked .plugin-grip,
  .mods-layout.locked .mod-plugin-grip {
    opacity: 0.3;
    cursor: default;
  }

  .mods-layout.locked .switch-track {
    opacity: 0.45;
  }

  .mods-layout.locked .btn:disabled,
  .mods-layout.locked .btn-icon:disabled,
  .mods-layout.locked .plugin-hide:disabled,
  .mods-layout.locked .conflict-promote:disabled {
    opacity: 0.42;
  }
</style>
