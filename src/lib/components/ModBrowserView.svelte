<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import type {
    Dashboard,
    InstanceDetail,
    ModBrowserSettings,
    ModEntry,
    NexusDependencyGroup,
    NexusDownloadTask,
    NexusFileVersion,
    NexusModDetail,
    NexusModSummary,
    NexusSearchResult,
    NexusTaskRequest
  } from "../types";
  import { api, errorText } from "../api";
  import { formatBytes, formatDateTime } from "../format";
  import { i18n, t } from "../i18n.svelte";
  import { toast } from "../toast.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";
  import ModBrowserSettingsPanel from "./ModBrowserSettings.svelte";
  import FomodPickerModal from "./FomodPickerModal.svelte";

  type Props = {
    dashboard: Dashboard;
    onInstancesChanged: () => void;
  };
  let { dashboard, onInstancesChanged }: Props = $props();

  type DepOverride = {
    candidateUid?: string;
    forceDownload?: boolean;
    confirmFuzzy?: boolean;
    downloadMissing?: boolean;
    enableExisting?: boolean;
  };

  type DepRow = {
    group: NexusDependencyGroup;
    candidateUid: string;
    candidate: NexusFileVersion;
    exact: ModEntry[];
    fuzzy: ModEntry[];
    action: "download" | "skip";
    targets: ModEntry[];
    enableIds: string[];
  };

  let tab = $state<"browse" | "settings" | "tasks">("browse");
  let settings = $state<ModBrowserSettings | null>(null);
  let settingsLoading = $state(true);
  let settingsError = $state("");

  // ---------- 列表 ----------
  let query = $state("");
  let sort = $state("endorsements");
  let includeAdult = $state(false);
  let onlyModManagers = $state(false);
  let searching = $state(false);
  let searchError = $state("");
  let searchTicket = 0;
  let pageInput = $state("");
  let results = $state<NexusSearchResult | null>(null);
  let listTranslations = $state<Record<string, { name?: string; summary?: string }>>({});
  let showOriginalList = $state<Record<string, boolean>>({});
  let translatingList = $state(false);
  let translatingIds = $state<Record<string, boolean>>({});

  // ---------- 详情 ----------
  let detailModId = $state<string | null>(null);
  let detail = $state<NexusModDetail | null>(null);
  let detailSummary = $state("");
  let detailHistory = $state<{ gameScopedId: string; summary: string; selectedVersionUid: string }[]>([]);
  let detailLoading = $state(false);
  let detailError = $state("");
  let files = $state<NexusFileVersion[]>([]);
  let filesLoading = $state(false);
  let filesError = $state("");
  let selectedVersionUid = $state("");
  let detailTranslation = $state<{ name?: string; summary?: string; description?: string }>({});
  let detailShowOriginal = $state(false);
  let translatingDetail = $state(false);
  let galleryOpen = $state<string | null>(null);
  let fileTranslations = $state<Record<string, string>>({});
  let fileShowOriginal = $state<Record<string, boolean>>({});
  let translatingFiles = $state<Record<string, boolean>>({});
  let dependencies = $state<NexusDependencyGroup[] | null>(null);
  let dependenciesLoading = $state(false);
  let dependenciesError = $state("");
  let depsVersionUid = "";
  let depsTicket = 0;
  let depOverrides = $state<Record<string, DepOverride>>({});
  let instanceId = $state("");
  let includePrereqs = $state(true);
  let instanceDetail = $state<InstanceDetail | null>(null);
  let instanceLoading = $state(false);
  let instanceError = $state("");
  let instanceTicket = 0;

  // ---------- 预检 / 任务 ----------
  let preflightOpen = $state(false);
  let preflightBusy = $state(false);
  let preflightError = $state("");
  let tasks = $state<NexusDownloadTask[]>([]);
  let fomodPicker = $state<{ taskId: string; itemId: string; archivePath: string } | null>(null);
  let fomodBusy = $state(false);
  let unlistenTask: UnlistenFn | null = null;
  let unlistenTaskRemoved: UnlistenFn | null = null;
  let unlistenInstance: UnlistenFn | null = null;

  const selectedFile = $derived(
    files.find((file) => file.versionUid === selectedVersionUid) ?? null
  );
  const plainDescription = $derived(detail ? bbcodeToPlain(detail.description) : "");
  const galleryImages = $derived.by<
    { id: string; url: string; thumbnailUrl: string; title: string }[]
  >(() => {
    if (!detail) return [];
    const list: { id: string; url: string; thumbnailUrl: string; title: string }[] = [];
    const seen = new Set<string>();
    const push = (id: string, url: string, thumbnailUrl: string, title: string) => {
      const clean = url.trim();
      if (!clean || seen.has(clean)) return;
      seen.add(clean);
      list.push({ id, url: clean, thumbnailUrl: thumbnailUrl || clean, title: title || "" });
    };
    if (detail.primaryImageUrl) push("primary", detail.primaryImageUrl, detail.thumbnailUrl, detail.name);
    for (const image of detail.galleryImages ?? []) push(image.id, image.url, image.thumbnailUrl, image.title);
    const re = /\[img\]([^\[\]]+?)\[\/img\]/gi;
    let match: RegExpExecArray | null;
    while ((match = re.exec(detail.description)) !== null) {
      push(`desc-${list.length}`, match[1] ?? "", match[1] ?? "", "");
    }
    return list;
  });

  function scrollGallery(event: WheelEvent) {
    const target = event.currentTarget as HTMLDivElement;
    if (Math.abs(event.deltaY) > Math.abs(event.deltaX)) {
      target.scrollLeft += event.deltaY;
      event.preventDefault();
    }
  }
  const instanceMods = $derived(instanceDetail?.mods ?? []);
  const mainMatches = $derived(
    selectedFile ? findMatches(selectedFile, instanceMods) : { exact: [] as ModEntry[], fuzzy: [] as ModEntry[] }
  );
  const mainExisting = $derived(mainMatches.exact.length > 0 || mainMatches.fuzzy.length > 0);
  const depRows = $derived.by<DepRow[]>(() => {
    if (!dependencies) return [];
    return dependencies.map((group) => {
      const override = depOverrides[group.id] ?? {};
      const candidateUid = override.candidateUid ?? recommendedCandidate(group.candidates);
      const candidate =
        group.candidates.find((item) => item.versionUid === candidateUid) ?? group.candidates[0];
      const matches = findMatches(candidate, instanceMods);
      let action: "download" | "skip" = "download";
      let targets: ModEntry[] = [];
      if (matches.exact.length > 0) {
        targets = matches.exact;
        action = override.forceDownload ? "download" : "skip";
      } else if (matches.fuzzy.length > 0) {
        targets = matches.fuzzy;
        action = (override.confirmFuzzy ?? true) ? "skip" : "download";
      } else {
        action = (override.downloadMissing ?? true) ? "download" : "skip";
      }
      const enableIds =
        action === "skip" && (override.enableExisting ?? true)
          ? targets.filter((mod) => !mod.enabled).map((mod) => mod.id)
          : [];
      return { group, candidateUid, candidate, exact: matches.exact, fuzzy: matches.fuzzy, action, targets, enableIds };
    });
  });
  const unsupportedSelected = $derived(
    (selectedFile !== null && !selectedFile.supportsModManagers) ||
      (includePrereqs && depRows.some((row) => row.action === "download" && !row.candidate.supportsModManagers))
  );
  const plannedDownloads = $derived(
    (includePrereqs ? depRows.filter((row) => row.action === "download").length : 0) +
      (selectedFile ? 1 : 0)
  );
  const authRemaining = $derived(
    tasks.reduce(
      (sum, task) =>
        sum +
        (task.state === "waiting_auth"
          ? task.items.filter((item) => item.state === "waiting_auth" || item.state === "pending").length
          : 0),
      0
    )
  );
  const autoEnabledPreview = $derived(settings?.autoEnable ?? true);
  const effectiveDownloadDir = $derived(
    ((settings?.downloadDir ?? "").trim() || settings?.defaultDownloadDir || "").trim()
  );
  const downloadDirConfigured = $derived(!!effectiveDownloadDir);
  const totalPages = $derived.by(() => {
    if (!results) return 0;
    if (results.total !== null) {
      return Math.max(1, Math.ceil(results.total / Math.max(1, results.pageSize)));
    }
    return results.hasMore ? results.page + 1 : results.page;
  });
  const pagerPages = $derived.by<(number | "ellipsis")[]>(() =>
    buildPagerPages(results?.page ?? 1, totalPages)
  );

  // ---------- 工具函数 ----------
  function decodeEntities(input: string): string {
    return input
      .replace(/&nbsp;/gi, " ")
      .replace(/&amp;/gi, "&")
      .replace(/&lt;/gi, "<")
      .replace(/&gt;/gi, ">")
      .replace(/&quot;/gi, '"')
      .replace(/&#39;/g, "'");
  }

  function bbcodeToPlain(input: string): string {
    let text = input.replace(/\r/g, "");
    text = text.replace(/\[img\][\s\S]*?\[\/img\]/gi, "");
    text = text.replace(/\[url=[^\]]*\]([\s\S]*?)\[\/url\]/gi, "$1");
    text = text.replace(/\[url\]([\s\S]*?)\[\/url\]/gi, "$1");
    text = text.replace(/\[code\][\s\S]*?\[\/code\]/gi, "");
    text = text.replace(/\[br\s*\/?\]/gi, "\n");
    text = text.replace(/<br\s*\/?>/gi, "\n");
    text = text.replace(/\[\*\]/g, "• ");
    text = text.replace(/\[\/\*\]/gi, "");
    text = text.replace(
      /\[\/?(?:b|i|u|s|center|left|right|justify|quote|list|size|color|font|heading|spoiler|url|img|code)[^\]]*\]/gi,
      ""
    );
    text = text.replace(/<[^>]+>/g, "");
    text = decodeEntities(text);
    return text
      .replace(/\uFEFF/g, "")
      .replace(/[ \t]+\n/g, "\n")
      .replace(/\n{3,}/g, "\n\n")
      .trim();
  }

  function isoDate(value: string): number {
    const time = Date.parse(value);
    return Number.isFinite(time) ? time : 0;
  }

  function dateLabel(value: string): string {
    const time = isoDate(value);
    return time > 0 ? formatDateTime(time) : "—";
  }

  function formatCount(value: number): string {
    return value.toLocaleString();
  }

  const NAME_STOP = new Set([
    "steam", "gog", "mod", "mods", "edition", "special", "skyrim", "the", "of", "and", "for", "version", "v"
  ]);

  function normalizedTokens(name: string): string[] {
    return name
      .toLowerCase()
      .replace(/[^a-z0-9\u4e00-\u9fff]+/g, " ")
      .split(/\s+/)
      .filter(
        (token) =>
          token.length >= 2 && !/^\d+$/.test(token) && !NAME_STOP.has(token)
      );
  }

  function normalizeName(name: string): string {
    return normalizedTokens(name).join(" ");
  }

  function bigrams(text: string): string[] {
    const out: string[] = [];
    for (let i = 0; i < text.length - 1; i += 1) out.push(text.slice(i, i + 2));
    return out;
  }

  function diceCoefficient(a: string, b: string): number {
    const left = bigrams(a);
    const right = bigrams(b);
    if (left.length === 0 || right.length === 0) return 0;
    const pool = new Map<string, number>();
    for (const item of right) pool.set(item, (pool.get(item) ?? 0) + 1);
    let hits = 0;
    for (const item of left) {
      const count = pool.get(item) ?? 0;
      if (count > 0) {
        hits += 1;
        pool.set(item, count - 1);
      }
    }
    return (2 * hits) / (left.length + right.length);
  }

  function nameMatchScore(candidateName: string, installedName: string): number {
    const a = normalizeName(candidateName);
    const b = normalizeName(installedName);
    if (!a || !b) return 0;
    if (a === b) return 1;
    const shorter = a.length <= b.length ? a : b;
    const longer = a.length <= b.length ? b : a;
    if (longer.includes(shorter) && shorter.length / longer.length >= 0.55) return 0.86;
    return diceCoefficient(a, b);
  }

  function findMatches(
    file: NexusFileVersion,
    mods: ModEntry[]
  ): { exact: ModEntry[]; fuzzy: ModEntry[] } {
    const exact: ModEntry[] = [];
    const fuzzy: Array<{ mod: ModEntry; score: number }> = [];
    for (const mod of mods) {
      if (mod.nexusModId && mod.nexusModId === file.modId) {
        exact.push(mod);
        continue;
      }
      const score = nameMatchScore(file.modName, mod.name);
      if (score >= 0.62) fuzzy.push({ mod, score });
    }
    fuzzy.sort((a, b) => b.score - a.score);
    return { exact, fuzzy: fuzzy.map((item) => item.mod) };
  }

  function preferredPlatform(): string {
    const path = (dashboard.base?.path ?? "").toLowerCase();
    if (path.includes("steam")) return "steam";
    if (path.includes("gog")) return "gog";
    return "";
  }

  function recommendedCandidate(candidates: NexusFileVersion[]): string {
    const platform = preferredPlatform();
    let pool = candidates;
    if (platform) {
      const filtered = candidates.filter((item) =>
        item.modName.toLowerCase().includes(platform)
      );
      if (filtered.length > 0) pool = filtered;
    }
    return (pool.find((item) => item.isPrimary) ?? pool[0] ?? candidates[0])?.versionUid ?? "";
  }

  function effectiveTarget(): string {
    if (!settings) return "zh-Hans";
    if (settings.translationTarget !== "app") return settings.translationTarget;
    return i18n.locale === "zh" ? "zh-Hans" : "en-US";
  }

  function translationConfigured(): boolean {
    if (!settings || !settings.translationEnabled) return false;
    // Microsoft translation works without an Azure account: without a key
    // (or region) the backend falls back to the anonymous Edge endpoint.
    return settings.translationEngine === "microsoft" ? true : settings.hasDeeplKey;
  }

  function promptTranslationSettings() {
    toast.error(
      t("请先在「Mod 浏览 → 设置」中启用翻译（DeepL 还需要填写 API Key）"),
      t("翻译尚未配置")
    );
    tab = "settings";
  }

  // ---------- 设置 ----------
  async function loadSettings() {
    settingsLoading = true;
    settingsError = "";
    try {
      settings = await api.getModBrowserSettings();
      if (results && settings.translationEnabled && settings.autoTranslateList) {
        void translateMods(results.mods, false);
      }
    } catch (error) {
      settingsError = errorText(error);
    } finally {
      settingsLoading = false;
    }
  }

  function handleSettingsSaved(next: ModBrowserSettings) {
    const engineChanged =
      settings?.translationEngine !== next.translationEngine ||
      settings?.translationTarget !== next.translationTarget;
    settings = next;
    if (engineChanged) {
      listTranslations = {};
      detailTranslation = {};
    }
    if (tab === "browse" && results && next.translationEnabled && next.autoTranslateList) {
      void translateMods(results.mods, false);
    }
    if (
      detail &&
      next.translationEnabled &&
      next.autoTranslateDetail &&
      !detailTranslation.description
    ) {
      void translateDetail(false);
    }
  }

  // ---------- 列表 ----------
  async function search(targetPage = 1) {
    const ticket = ++searchTicket;
    searching = true;
    searchError = "";
    try {
      const result = await api.nexusSearchMods({
        query: query.trim(),
        sort,
        page: targetPage,
        pageSize: 12,
        includeAdult,
        onlyModManagers
      });
      if (ticket !== searchTicket) return;
      results = result;
      pageInput = String(result.page);
      if (settings?.translationEnabled && settings.autoTranslateList) {
        void translateMods(result.mods, false);
      }
    } catch (error) {
      if (ticket === searchTicket) searchError = errorText(error);
    } finally {
      if (ticket === searchTicket) searching = false;
    }
  }

  async function translateMods(mods: NexusModSummary[], manual: boolean) {
    if (!translationConfigured()) {
      if (manual) promptTranslationSettings();
      return;
    }
    if (!settings) return;
    const engine = settings.translationEngine;
    const target = effectiveTarget();
    const pending: Array<{ id: string; field: "name" | "summary"; text: string }> = [];
    for (const mod of mods) {
      const current = listTranslations[mod.id] ?? {};
      if (!current.name && mod.name.trim()) pending.push({ id: mod.id, field: "name", text: mod.name });
      if (!current.summary && mod.summary?.trim()) {
        pending.push({ id: mod.id, field: "summary", text: mod.summary });
      }
    }
    if (pending.length === 0) return;
    translatingList = true;
    const nextBusy = { ...translatingIds };
    for (const mod of mods) nextBusy[mod.id] = true;
    translatingIds = nextBusy;
    try {
      const response = await api.translateTexts(
        engine,
        target,
        pending.map((item) => item.text)
      );
      const next = { ...listTranslations };
      pending.forEach((item, index) => {
        next[item.id] = {
          ...(next[item.id] ?? {}),
          [item.field]: response.translations[index] ?? item.text
        };
      });
      listTranslations = next;
    } catch (error) {
      toast.error(errorText(error), t("翻译失败"));
    } finally {
      translatingList = false;
      translatingIds = {};
    }
  }

  function toggleListOriginal(modId: string) {
    showOriginalList = { ...showOriginalList, [modId]: !showOriginalList[modId] };
  }

  function buildPagerPages(current: number, total: number): (number | "ellipsis")[] {
    if (total <= 0) return [];
    if (total <= 7) return Array.from({ length: total }, (_, index) => index + 1);
    const start = Math.max(2, current - 2);
    const end = Math.min(total - 1, current + 2);
    const pages: (number | "ellipsis")[] = [1];
    if (start > 2) pages.push("ellipsis");
    for (let page = start; page <= end; page += 1) pages.push(page);
    if (end < total - 1) pages.push("ellipsis");
    pages.push(total);
    return pages;
  }

  function goToPage(target: number) {
    if (!results || searching) return;
    const next = Math.max(1, Math.min(totalPages, Math.trunc(target)));
    if (next !== results.page) void search(next);
  }

  function jumpToPage() {
    if (!results) return;
    const value = Number(pageInput.trim());
    if (!Number.isInteger(value) || value < 1 || value > totalPages) {
      toast.error(t("请输入 1 到 {0} 之间的页码", [totalPages]));
      return;
    }
    if (value !== results.page) void search(value);
  }

  function openCard(mod: NexusModSummary, event: MouseEvent) {
    const target = event.target as Element | null;
    if (target?.closest("button, a, input, select, label")) return;
    void openMod(mod);
  }

  // ---------- 详情 ----------
  async function openMod(mod: NexusModSummary) {
    detailHistory = [];
    await openModDetail(mod.gameScopedId, mod.summary ?? "");
  }

  async function openPrereqDetail(candidate: NexusFileVersion) {
    if (!detailModId || candidate.modId === detailModId) return;
    detailHistory = [
      ...detailHistory,
      { gameScopedId: detailModId, summary: detailSummary, selectedVersionUid }
    ];
    await openModDetail(candidate.modId, "");
  }

  async function backFromDetail() {
    const previous = detailHistory[detailHistory.length - 1];
    if (!previous) {
      backToList();
      return;
    }
    detailHistory = detailHistory.slice(0, -1);
    await openModDetail(previous.gameScopedId, previous.summary, previous.selectedVersionUid);
  }

  async function openModDetail(gameScopedId: string, summary: string, preferredVersionUid = "") {
    detailModId = gameScopedId;
    detailSummary = summary;
    detail = null;
    detailError = "";
    detailLoading = true;
    files = [];
    filesError = "";
    filesLoading = false;
    selectedVersionUid = "";
    detailTranslation = {};
    detailShowOriginal = false;
    fileTranslations = {};
    fileShowOriginal = {};
    translatingFiles = {};
    dependencies = null;
    dependenciesError = "";
    dependenciesLoading = false;
    depsVersionUid = "";
    depOverrides = {};
    try {
      const loaded = await api.nexusGetMod(gameScopedId);
      detail = loaded;
      if (settings?.translationEnabled && settings.autoTranslateDetail) {
        void translateDetail(false);
      }
      if (!settings?.hasNexusKey) {
        filesError = t("请先在「Mod 浏览 → 设置」中填写 Nexus API Key，才能读取文件列表、前置与下载。");
      } else {
        await loadFiles(loaded);
        if (preferredVersionUid && files.some((item) => item.versionUid === preferredVersionUid)) {
          selectedVersionUid = preferredVersionUid;
        }
        if (instanceId && !instanceDetail) await loadInstanceDetail();
        if (includePrereqs) await loadDependencies();
      }
    } catch (error) {
      detailError = errorText(error);
    } finally {
      detailLoading = false;
    }
  }

  async function loadFiles(mod: NexusModDetail) {
    filesLoading = true;
    filesError = "";
    try {
      const list = await api.nexusListModFiles({
        modUid: mod.id,
        modId: mod.gameScopedId,
        modName: mod.name,
        modAuthor: mod.author,
        modVersion: mod.version,
        primaryVersionUid: mod.mainFileVersion?.id ?? ""
      });
      files = list;
      const primary =
        list.find((item) => item.isPrimary) ??
        list.find((item) => item.versionUid === mod.mainFileVersion?.id) ??
        list[0];
      selectedVersionUid = primary?.versionUid ?? "";
    } catch (error) {
      filesError = errorText(error);
    } finally {
      filesLoading = false;
    }
  }

  function backToList() {
    detailHistory = [];
    detailModId = null;
    detail = null;
    detailError = "";
    files = [];
    filesError = "";
    selectedVersionUid = "";
    detailTranslation = {};
    detailShowOriginal = false;
    fileTranslations = {};
    fileShowOriginal = {};
    translatingFiles = {};
    dependencies = null;
    dependenciesError = "";
    depsVersionUid = "";
    depOverrides = {};
  }

  async function selectVersion(uid: string) {
    if (uid === selectedVersionUid) return;
    selectedVersionUid = uid;
    depOverrides = {};
    dependencies = null;
    dependenciesError = "";
    depsVersionUid = "";
    await loadDependencies();
  }

  async function translateDetail(manual = true) {
    if (!detail) return;
    if (!translationConfigured()) {
      if (manual) promptTranslationSettings();
      return;
    }
    if (detailTranslation.description || translatingDetail) return;
    if (!settings) return;
    translatingDetail = true;
    try {
      const response = await api.translateTexts(
        settings.translationEngine,
        effectiveTarget(),
        [detail.name, detailSummary || "", plainDescription || ""]
      );
      detailTranslation = {
        name: response.translations[0] ?? detail.name,
        summary: detailSummary ? (response.translations[1] ?? detailSummary) : "",
        description: plainDescription ? (response.translations[2] ?? plainDescription) : ""
      };
      detailShowOriginal = false;
    } catch (error) {
      toast.error(errorText(error), t("翻译失败"));
    } finally {
      translatingDetail = false;
    }
  }

  function toggleDetailOriginal() {
    detailShowOriginal = !detailShowOriginal;
  }

  async function translateFileDescription(file: NexusFileVersion) {
    if (!translationConfigured()) {
      promptTranslationSettings();
      return;
    }
    if (!settings || fileTranslations[file.versionUid] || translatingFiles[file.versionUid]) return;
    const text = bbcodeToPlain(file.description).trim();
    if (!text) return;
    translatingFiles = { ...translatingFiles, [file.versionUid]: true };
    try {
      const response = await api.translateTexts(settings.translationEngine, effectiveTarget(), [text]);
      fileTranslations = {
        ...fileTranslations,
        [file.versionUid]: response.translations[0] ?? text
      };
      fileShowOriginal = { ...fileShowOriginal, [file.versionUid]: false };
    } catch (error) {
      toast.error(errorText(error), t("翻译失败"));
    } finally {
      const next = { ...translatingFiles };
      delete next[file.versionUid];
      translatingFiles = next;
    }
  }

  function toggleFileOriginal(versionUid: string) {
    fileShowOriginal = { ...fileShowOriginal, [versionUid]: !fileShowOriginal[versionUid] };
  }

  function fileDescriptionText(file: NexusFileVersion): string {
    return fileShowOriginal[file.versionUid] || !fileTranslations[file.versionUid]
      ? bbcodeToPlain(file.description)
      : fileTranslations[file.versionUid];
  }

  async function loadInstanceDetail() {
    if (!instanceId) {
      instanceDetail = null;
      instanceError = "";
      return;
    }
    const ticket = ++instanceTicket;
    instanceLoading = true;
    instanceError = "";
    try {
      const loaded = await api.getInstance(instanceId);
      if (ticket === instanceTicket) instanceDetail = loaded;
    } catch (error) {
      if (ticket === instanceTicket) {
        instanceDetail = null;
        instanceError = errorText(error);
      }
    } finally {
      if (ticket === instanceTicket) instanceLoading = false;
    }
  }

  async function refreshInstanceDetail() {
    if (!instanceId) return;
    try {
      instanceDetail = await api.getInstance(instanceId);
    } catch {
      // 实例刷新失败不影响当前浏览；下次操作会重新读取。
    }
  }

  async function handleInstanceChange(value: string) {
    instanceId = value;
    instanceDetail = null;
    instanceError = "";
    dependencies = null;
    dependenciesError = "";
    depsVersionUid = "";
    depOverrides = {};
    if (!value) return;
    await loadInstanceDetail();
    if (detail && selectedVersionUid) await loadDependencies();
  }

  async function handlePrereqToggle() {
    if (includePrereqs && detail && selectedVersionUid && !dependencies) await loadDependencies();
  }

  async function loadDependencies() {
    if (!detail || !selectedVersionUid) return;
    const versionUid = selectedVersionUid;
    const ticket = ++depsTicket;
    dependenciesLoading = true;
    dependenciesError = "";
    depOverrides = {};
    try {
      const groups = await api.nexusGetDependencies(versionUid);
      if (ticket !== depsTicket) return;
      dependencies = groups;
      depsVersionUid = versionUid;
    } catch (error) {
      if (ticket === depsTicket) {
        dependencies = null;
        dependenciesError = errorText(error);
      }
    } finally {
      if (ticket === depsTicket) dependenciesLoading = false;
    }
  }

  function updateDepOverride(groupId: string, patch: Partial<DepOverride>) {
    depOverrides = {
      ...depOverrides,
      [groupId]: { ...(depOverrides[groupId] ?? {}), ...patch }
    };
  }

  function depStatusLabel(row: DepRow): string {
    if (row.action === "download") return instanceId ? t("将下载并安装") : t("将下载");
    if (row.exact.length > 0) return t("已安装，跳过下载");
    if (row.fuzzy.length > 0) return t("已确认已有，跳过下载");
    return t("跳过不下载");
  }

  // ---------- 预检与下载 ----------
  async function openPreflight() {
    if (!detail || !selectedFile || !settings) return;
    if (!settings.hasNexusKey) {
      toast.error(t("请先在「Mod 浏览 → 设置」中填写 Nexus API Key"));
      tab = "settings";
      return;
    }
    preflightError = "";
    if (instanceId) {
      if (!instanceDetail) await loadInstanceDetail();
    } else if (!downloadDirConfigured) {
      toast.error(t("请先在「Mod 浏览 → 设置」中选择无实例时的下载位置"));
      tab = "settings";
      return;
    }
    if (includePrereqs && depsVersionUid !== selectedVersionUid) await loadDependencies();
    if (includePrereqs && dependenciesError) {
      toast.error(dependenciesError, t("无法解析前置 Mod"));
      return;
    }
    preflightOpen = true;
  }

  async function startFromPreflight(stillDownload: boolean) {
    if (!detail || !selectedFile || !settings || preflightBusy) return;
    if (unsupportedSelected) {
      preflightError = t("选中的文件不允许 Mod 管理器下载，请前往 Nexus 网页手动下载，或在设置里更换版本。");
      return;
    }
    preflightBusy = true;
    preflightError = "";
    try {
      const items: NexusTaskRequest["items"] = [];
      const enableIds: string[] = [];
      if (includePrereqs) {
        for (const row of depRows) {
          if (row.action === "download") {
            items.push({
              role: "prerequisite",
              file: row.candidate,
              installEnabled: settings.autoEnable
            });
          } else {
            enableIds.push(...row.enableIds);
          }
        }
      }
      const mainEnabled = instanceId ? (stillDownload ? false : settings.autoEnable) : false;
      items.push({ role: "main", file: selectedFile, installEnabled: mainEnabled });
      if (instanceId && enableIds.length > 0) {
        for (const modId of Array.from(new Set(enableIds))) {
          try {
            await api.setModEnabled(instanceId, modId, true);
          } catch {
            // 单个已有前置启用失败不阻塞下载；任务结束后可再手动启用。
          }
        }
      }
      const request: NexusTaskRequest = {
        instanceId: instanceId || null,
        downloadDir: instanceId ? "" : effectiveDownloadDir,
        autoEnable: settings.autoEnable,
        items
      };
      const task = await api.nexusStartDownload(request);
      upsertTask(task);
      preflightOpen = false;
      tab = "tasks";
      if (instanceId) {
        toast.success(
          stillDownload
            ? t("已开始下载，主 Mod 会以停用状态导入实例")
            : t("已开始下载，完成后会自动导入实例")
        );
        void refreshInstanceDetail();
      } else {
        toast.success(t("已开始下载到 {0}", [effectiveDownloadDir]));
      }
      onInstancesChanged();
    } catch (error) {
      preflightError = errorText(error);
    } finally {
      preflightBusy = false;
    }
  }

  function upsertTask(task: NexusDownloadTask) {
    const exists = tasks.some((item) => item.id === task.id);
    tasks = exists
      ? tasks.map((item) => (item.id === task.id ? task : item))
      : [task, ...tasks];
    if (task.instanceId && task.instanceId === instanceId) {
      void refreshInstanceDetail();
    }
  }

  async function loadTasks() {
    try {
      tasks = await api.nexusListTasks();
    } catch {
      // 读取任务失败只影响队列显示，不阻塞浏览。
    }
  }

  async function cancelTask(taskId: string) {
    try {
      await api.nexusCancelTask(taskId);
    } catch (error) {
      toast.error(errorText(error), t("取消任务失败"));
    }
  }

  async function removeTask(taskId: string) {
    try {
      await api.nexusRemoveTask(taskId);
      tasks = tasks.filter((task) => task.id !== taskId);
      if (fomodPicker?.taskId === taskId) fomodPicker = null;
    } catch (error) {
      toast.error(errorText(error), t("删除任务失败"));
    }
  }

  async function clearFinishedTasks() {
    const finished = tasks.filter((task) => !taskActive(task));
    for (const task of finished) {
      try {
        await api.nexusRemoveTask(task.id);
        tasks = tasks.filter((item) => item.id !== task.id);
      } catch (error) {
        toast.error(errorText(error), t("删除任务失败"));
      }
    }
  }

  async function openAuthPage(task: NexusDownloadTask, itemId: string) {
    try {
      await api.nexusOpenTaskPage(task.id, itemId);
      toast.info(
        t("请在浏览器中登录并点击页面顶部 Download 区的「Vortex」按钮（不要点 Slow download），启动器会自动继续下载。"),
        t("等待浏览器授权")
      );
    } catch (error) {
      toast.error(errorText(error), t("无法打开浏览器"));
    }
  }

  function openFomod(task: NexusDownloadTask, itemId: string, archivePath: string | null) {
    if (!archivePath) return;
    fomodPicker = { taskId: task.id, itemId, archivePath };
  }

  async function confirmFomod(selected: string[]) {
    if (!fomodPicker || fomodBusy) return;
    fomodBusy = true;
    try {
      const updated = await api.nexusInstallFomodItem(
        fomodPicker.taskId,
        fomodPicker.itemId,
        selected
      );
      upsertTask(updated);
      fomodPicker = null;
      toast.success(t("已按所选选项导入实例"));
    } catch (error) {
      toast.error(errorText(error), t("安装失败"));
    } finally {
      fomodBusy = false;
    }
  }

  function taskTitle(task: NexusDownloadTask): string {
    return (
      task.items.find((item) => item.role === "main")?.file.modName ??
      task.items[0]?.file.modName ??
      t("下载任务")
    );
  }

  function taskStateLabel(state: string): string {
    switch (state) {
      case "running":
        return t("进行中");
      case "waiting_auth":
        return t("等待浏览器授权");
      case "installing":
        return t("正在安装");
      case "paused_wizard":
        return t("等待选择安装选项");
      case "done":
        return t("已完成");
      case "failed":
        return t("有失败项");
      case "cancelled":
        return t("已取消");
      default:
        return state;
    }
  }

  function taskStateClass(state: string): string {
    if (state === "done") return "success";
    if (state === "failed") return "danger";
    if (state === "waiting_auth" || state === "paused_wizard") return "gold";
    return "";
  }

  function itemStateLabel(state: string): string {
    switch (state) {
      case "pending":
        return t("等待中");
      case "waiting_auth":
        return t("等待浏览器授权");
      case "downloading":
        return t("正在下载");
      case "downloaded":
        return t("下载完成");
      case "installing":
        return t("正在导入");
      case "installed":
        return t("已导入");
      case "needs_choice":
        return t("需要选择安装选项");
      case "failed":
        return t("失败");
      case "cancelled":
        return t("已取消");
      default:
        return state;
    }
  }

  function itemPercent(item: NexusDownloadTask["items"][number]): number | null {
    if (item.totalBytes <= 0) return null;
    return Math.max(0, Math.min(100, Math.round((item.downloadedBytes / item.totalBytes) * 100)));
  }

  function taskActive(task: NexusDownloadTask): boolean {
    return ["running", "waiting_auth", "installing", "paused_wizard"].includes(task.state);
  }

  function modCardKeydown(mod: NexusModSummary, event: KeyboardEvent) {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      void openMod(mod);
    }
  }

  // ---------- 生命周期 ----------
  onMount(() => {
    void loadSettings();
    void loadTasks();
    void search(1);
    void listen<NexusDownloadTask>("nexus-task-updated", (event) => {
      upsertTask(event.payload);
    })
      .then((unlisten) => {
        unlistenTask = unlisten;
      })
      .catch(() => {});
    void listen<string>("nexus-task-removed", (event) => {
      tasks = tasks.filter((task) => task.id !== event.payload);
    })
      .then((unlisten) => {
        unlistenTaskRemoved = unlisten;
      })
      .catch(() => {});
    void listen<string>("nexus-instance-updated", (event) => {
      if (event.payload === instanceId) void refreshInstanceDetail();
    })
      .then((unlisten) => {
        unlistenInstance = unlisten;
      })
      .catch(() => {});
  });

  onDestroy(() => {
    unlistenTask?.();
    unlistenTaskRemoved?.();
    unlistenInstance?.();
  });
</script>

<div class="page browser-page">
  <div class="page-head">
    <div>
      <div class="eyebrow">NEXUS MODS</div>
      <h1 class="page-title">{t("Mod 浏览")}</h1>
      <p class="page-subtitle">
        {t("在启动器内浏览 Nexus Mods，查看前置、翻译名称与介绍，并下载或直接导入实例。")}
      </p>
    </div>
    <div class="browser-tabs" role="tablist" aria-label={t("Mod 浏览页面")}>
      <button
        class={`browser-tab${tab === "browse" ? " active" : ""}`}
        role="tab"
        aria-selected={tab === "browse"}
        onclick={() => (tab = "browse")}
      >
        <Icon name="search" size={15} />{t("浏览 Mod")}
      </button>
      <button
        class={`browser-tab task-tab${tab === "tasks" ? " active" : ""}`}
        role="tab"
        aria-selected={tab === "tasks"}
        onclick={() => (tab = "tasks")}
      >
        <Icon name="download" size={15} />{t("下载任务")}
        {#if tasks.length > 0}
          <span class="task-count">{tasks.length}</span>
        {/if}
      </button>
      <button
        class={`browser-tab${tab === "settings" ? " active" : ""}`}
        role="tab"
        aria-selected={tab === "settings"}
        onclick={() => (tab = "settings")}
      >
        <Icon name="settings" size={15} />{t("设置")}
      </button>
    </div>
  </div>

  {#if tab === "settings"}
    {#if settings}
      <ModBrowserSettingsPanel {settings} onSaved={handleSettingsSaved} />
    {:else if settingsLoading}
      <div class="browser-status"><span class="spinner" style="width:16px;height:16px;"></span>{t("正在读取 Mod 浏览设置…")}</div>
    {:else}
      <div class="notice-strip danger">
        <Icon name="alert" size={16} /><span>{settingsError || t("无法读取 Mod 浏览设置")}</span>
        <button class="btn btn-sm" onclick={() => void loadSettings()}>{t("重试")}</button>
      </div>
    {/if}
  {:else if tab === "tasks"}
    <section class="panel panel-pad task-panel task-page">
      <div class="section-title task-page-head">
        <div class="task-page-heading">
          <h3>{t("下载任务")}</h3>
          {#if tasks.length > 0}<span class="tag">{t("{0} 个任务", [tasks.length])}</span>{/if}
        </div>
        {#if tasks.some((task) => !taskActive(task))}
          <button class="btn btn-sm" onclick={() => void clearFinishedTasks()}>{t("清理已结束")}</button>
        {/if}
      </div>
      <p class="hint">{t("等待浏览器授权时已自动打开浏览器；请在网页顶部 Download 区点「Vortex」按钮（不要点 Slow download）。页面关闭了可点「重新打开授权页」。")}</p>
      {#if tasks.some((task) => task.state === "waiting_auth")}
        <div class="notice-strip warning" style="margin-bottom: 10px;">
          <Icon name="alert" size={15} />
          <span>
            {t("浏览器里若看到 Slow download / Fast download 弹窗，请按 Esc 关掉，再点页面顶部 Download 区的「Vortex」按钮。点 Slow download 只会在浏览器里下载文件，启动器收不到授权，会一直等待。")}
          </span>
        </div>
      {/if}
      {#if authRemaining > 0}
        <div class="notice-strip warning" style="margin-bottom: 10px;">
          <Icon name="alert" size={15} />
          <span>
            {t("还有 {0} 个文件需要浏览器授权（含当前文件）。完成当前文件的「Vortex」授权后，会自动打开下一个文件页面。", [authRemaining])}
          </span>
        </div>
      {/if}
      {#if tasks.length === 0}
        <p class="muted task-empty">{t("还没有下载任务。选择 Mod、文件与实例后点「下载」即可开始。")}</p>
      {:else}
        <div class="task-list">
          {#each tasks as task (task.id)}
            <div class="task-card">
              <div class="task-head">
                <div class="task-head-copy">
                  <strong>{taskTitle(task)}</strong>
                  <span class="task-sub">
                    {task.instanceName ? t("安装到实例「{0}」", [task.instanceName]) : t("仅下载")}
                    {#if task.instanceId}{" · "}{t("下载到临时目录，成功后删除压缩包")}{/if}
                  </span>
                </div>
                <div class="task-head-actions">
                  <span class={`tag ${taskStateClass(task.state)}`}>{taskStateLabel(task.state)}</span>
                  {#if taskActive(task)}
                    <button class="btn btn-sm" onclick={() => void cancelTask(task.id)}>{t("取消任务")}</button>
                  {/if}
                  <button class="btn btn-sm" onclick={() => void removeTask(task.id)}>{t("删除任务")}</button>
                </div>
              </div>
              {#if task.error}
                <div class="notice-strip danger" style="margin:8px 0 0;"><Icon name="alert" size={15} /><span>{task.error}</span></div>
              {/if}
              <div class="task-items">
                {#each task.items as item (item.id)}
                  {@const percent = itemPercent(item)}
                  <div class={`task-item state-${item.state}`}>
                    <div class="task-item-main">
                      <div class="task-item-title">
                        <span class="tag">{item.role === "main" ? t("主 Mod") : t("前置")}</span>
                        <strong title={item.file.modName}>{item.file.modName}</strong>
                        {#if item.file.version}<span class="muted">v{item.file.version}</span>{/if}
                        {#if item.file.fileName && item.file.fileName !== item.file.modName}
                          <span class="muted task-file-name">{item.file.fileName}</span>
                        {/if}
                      </div>
                      <div class="task-item-state">
                        <span>{itemStateLabel(item.state)}</span>
                        {#if item.message}<span class="task-message">{item.message}</span>{/if}
                        {#if task.instanceId && item.state === "installed"}
                          <span class="task-message">{item.installEnabled ? t("已启用") : t("未启用，可在 Mod 页手动启用")}</span>
                        {/if}
                      </div>
                      {#if item.state === "downloading" || item.state === "downloaded"}
                        <div class="task-progress">
                          <div class="task-progress-track">
                            <span style={`width: ${item.state === "downloaded" ? 100 : (percent ?? 0)}%`}></span>
                          </div>
                          <span class="task-progress-copy">
                            {formatBytes(item.downloadedBytes)}
                            {#if item.totalBytes > 0} / {formatBytes(item.totalBytes)}{/if}
                            {#if percent !== null && item.state === "downloading"} · {percent}%{/if}
                          </span>
                        </div>
                      {/if}
                    </div>
                    <div class="task-item-actions">
                      {#if item.state === "waiting_auth"}
                        <button class="btn btn-sm btn-primary" onclick={() => void openAuthPage(task, item.id)}>
                          <Icon name="globe" size={13} />{t("重新打开授权页")}
                        </button>
                      {/if}
                      {#if item.state === "needs_choice"}
                        <button class="btn btn-sm btn-primary" onclick={() => openFomod(task, item.id, item.archivePath)}>
                          <Icon name="package" size={13} />{t("选择安装选项")}
                        </button>
                      {/if}
                    </div>
                  </div>
                {/each}
              </div>
            </div>
          {/each}
        </div>
      {/if}
    </section>
  {:else}
    {#if detailModId}
      {#if detailLoading && !detail}
        <div class="browser-status"><span class="spinner" style="width:16px;height:16px;"></span>{t("正在读取 Mod 详情…")}</div>
      {:else if detailError && !detail}
        <div class="notice-strip danger">
          <Icon name="alert" size={16} /><span>{detailError}</span>
          <button class="btn btn-sm" onclick={backToList}>{t("返回 Mod 列表")}</button>
        </div>
      {:else if detail}
        <div class="detail-top">
          <button class="btn btn-sm" onclick={() => void backFromDetail()}><Icon name="back" size={14} />{detailHistory.length > 0 ? t("返回上一页") : t("返回 Mod 列表")}</button>
          <button class="btn btn-sm" onclick={() => void api.nexusOpenModPage(detail!.gameScopedId, selectedFile?.versionGameScopedId || detail!.mainFileVersion?.gameScopedId || null).catch((error) => toast.error(errorText(error)))}>
            <Icon name="globe" size={14} />{t("在浏览器打开所选文件")}
          </button>
        </div>

        <section class="panel panel-pad detail-hero">
          <div class="detail-hero-main">
            {#if detail.thumbnailUrl}
              <img class="detail-thumb" src={detail.thumbnailUrl} alt="" loading="lazy" />
            {:else}
              <div class="detail-thumb placeholder"><Icon name="package" size={26} /></div>
            {/if}
            <div class="detail-copy">
              <h2>{detail.name}</h2>
              {#if detailTranslation.name && detailTranslation.name !== detail.name}
                <div class="translated-name">{detailTranslation.name}</div>
              {/if}
              <div class="detail-meta">
                <span>{detail.author || t("未知作者")}</span>
                {#if detail.version}<span>v{detail.version}</span>{/if}
                {#if detail.category}<span>{detail.category}</span>{/if}
                <span>{t("{0} 次下载", [formatCount(detail.downloads)])}</span>
                <span>{t("{0} 个推荐", [formatCount(detail.endorsements)])}</span>
                {#if detail.adult}<span class="tag gold">{t("成人内容")}</span>{/if}
              </div>
              {#if detailSummary}
                <p class="detail-summary">
                  {detailShowOriginal || !detailTranslation.summary
                    ? detailSummary
                    : detailTranslation.summary}
                </p>
              {/if}
            </div>
          </div>
          <div class="detail-hero-actions">
            {#if detailTranslation.description}
              <button class="btn btn-sm" onclick={toggleDetailOriginal}>
                <Icon name="refresh" size={14} />{detailShowOriginal ? t("查看译文") : t("查看原文")}
              </button>
            {:else}
              <button
                class="btn btn-sm"
                onclick={() => void translateDetail(true)}
                disabled={translatingDetail}
              >
                {#if translatingDetail}
                  <span class="spinner" style="width:12px;height:12px;"></span>{t("正在翻译…")}
                {:else}
                  <Icon name="spark" size={14} />{t("翻译")}
                {/if}
              </button>
            {/if}
          </div>
        </section>

        {#if galleryImages.length > 0}
          <section class="panel panel-pad detail-gallery-panel">
            <div class="section-title">
              <h3>{t("Mod 图片")}</h3>
              <span class="tag">{t("{0} 张", [galleryImages.length])}</span>
            </div>
            <div class="detail-gallery" onwheel={scrollGallery}>
              {#each galleryImages as image (image.id)}
                <button
                  type="button"
                  class="detail-gallery-item"
                  title={image.title || detail.name}
                  onclick={() => (galleryOpen = image.url)}
                >
                  <img src={image.thumbnailUrl} alt={image.title || detail.name} loading="lazy" />
                </button>
              {/each}
            </div>
          </section>
        {/if}

        <div class="detail-grid">
          <div class="detail-col">
            <section class="panel panel-pad">
              <div class="section-title">
                <h3>{t("Mod 介绍")}</h3>
                {#if detail.tags.length > 0}
                  <div class="tag-row">
                    {#each detail.tags.slice(0, 6) as tag (tag)}
                      <span class="tag">{tag}</span>
                    {/each}
                  </div>
                {/if}
              </div>
              {#if plainDescription}
                <pre class="description-text">{detailShowOriginal || !detailTranslation.description
                  ? plainDescription
                  : detailTranslation.description}</pre>
              {:else}
                <p class="muted">{t("这个 Mod 没有填写介绍。")}</p>
              {/if}
            </section>

            <section class="panel panel-pad">
              <div class="section-title">
                <h3>{t("前置 Mod")}</h3>
                {#if dependencies && dependencies.length > 0}
                  <span class="tag">{t("{0} 组", [dependencies.length])}</span>
                {/if}
              </div>
              {#if dependenciesLoading}
                <div class="browser-status"><span class="spinner" style="width:14px;height:14px;"></span>{t("正在解析前置 Mod…")}</div>
              {:else if dependenciesError}
                <div class="notice-strip danger"><Icon name="alert" size={15} /><span>{dependenciesError}</span></div>
                <button class="btn btn-sm" onclick={() => void loadDependencies()}>{t("重试")}</button>
              {:else if dependencies === null}
                <p class="muted">{t("选择文件后会自动读取 Nexus 声明的前置 Mod。")}</p>
              {:else if dependencies.length === 0}
                <p class="muted">{t("Nexus 没有为这个文件声明前置 Mod。像 SKSE64 这类外部前置请查看简介并单独安装。")}</p>
              {:else}
                <div class="prereq-preview">
                  {#each depRows as row (row.group.id)}
                    <div class="prereq-preview-row">
                      <button
                        type="button"
                        class="prereq-name prereq-name-link"
                        onclick={() => void openPrereqDetail(row.candidate)}
                      >
                        {row.candidate.modName}
                      </button>
                      <span class="tag" class:success={row.action === "skip"} class:gold={row.action === "download"}>
                        {depStatusLabel(row)}
                      </span>
                    </div>
                  {/each}
                </div>
              {/if}
              <p class="hint">{t("以上是 Nexus 为所选文件声明的依赖；只在简介中写明的前置（如 SKSE64）不会出现在这里。")}</p>
            </section>
          </div>

          <div class="detail-col">
            <section class="panel panel-pad">
              <div class="section-title">
                <h3>{t("文件")}</h3>
                {#if files.length > 0}<span class="tag">{t("{0} 个版本", [files.length])}</span>{/if}
              </div>
              {#if filesLoading}
                <div class="browser-status"><span class="spinner" style="width:14px;height:14px;"></span>{t("正在读取文件列表…")}</div>
              {:else if filesError}
                <div class="notice-strip danger"><Icon name="alert" size={15} /><span>{filesError}</span></div>
                <div class="row-actions" style="margin-top:10px;">
                  {#if !settings?.hasNexusKey}
                    <button class="btn btn-sm btn-primary" onclick={() => (tab = "settings")}>{t("去填写 API Key")}</button>
                  {:else}
                    <button class="btn btn-sm" onclick={() => void loadFiles(detail!)}>{t("重试")}</button>
                  {/if}
                </div>
              {:else if files.length === 0}
                <p class="muted">{t("没有可用的文件。")}</p>
              {:else}
                <div class="file-list">
                  {#each files as file (file.versionUid)}
                    <label class={`file-row${selectedVersionUid === file.versionUid ? " selected" : ""}`}>
                      <input
                        type="radio"
                        name="nexus-file-version"
                        value={file.versionUid}
                        checked={selectedVersionUid === file.versionUid}
                        onchange={() => void selectVersion(file.versionUid)}
                      />
                      <span class="file-copy">
                        <span class="file-name-line">
                          <strong title={file.fileName || file.versionName}>{file.fileName || file.versionName}</strong>
                          {#if file.isPrimary}<span class="tag gold">{t("主文件")}</span>{/if}
                          {#if !file.supportsModManagers}<span class="tag danger">{t("不允许管理器下载")}</span>{/if}
                        </span>
                        <span class="file-meta">
                          {#if file.version}<span>v{file.version}</span>{/if}
                          <span>{formatBytes(file.sizeBytes)}</span>
                          {#if file.category}<span>{file.category}</span>{/if}
                          {#if file.uploadedAt}<span>{dateLabel(file.uploadedAt)}</span>{/if}
                        </span>
                        {#if file.description}
                          <span class="file-desc">{fileDescriptionText(file)}</span>
                          <span class="file-desc-actions">
                            {#if fileTranslations[file.versionUid]}
                              <button
                                type="button"
                                class="link-btn"
                                onclick={(event) => {
                                  event.preventDefault();
                                  event.stopPropagation();
                                  toggleFileOriginal(file.versionUid);
                                }}
                              >
                                {fileShowOriginal[file.versionUid] ? t("查看译文") : t("查看原文")}
                              </button>
                            {:else}
                              <button
                                type="button"
                                class="link-btn"
                                disabled={translatingFiles[file.versionUid]}
                                onclick={(event) => {
                                  event.preventDefault();
                                  event.stopPropagation();
                                  void translateFileDescription(file);
                                }}
                              >
                                {translatingFiles[file.versionUid] ? t("翻译中…") : t("翻译文件介绍")}
                              </button>
                            {/if}
                          </span>
                        {/if}
                      </span>
                    </label>
                  {/each}
                </div>
              {/if}
            </section>

            <section class="panel panel-pad">
              <div class="section-title"><h3>{t("下载与安装")}</h3></div>
              <div class="form-row">
                <label class="field-label" for="browser-instance">{t("选择实例")}</label>
                <select
                  id="browser-instance"
                  class="input"
                  value={instanceId}
                  onchange={(event) => void handleInstanceChange(event.currentTarget.value)}
                >
                  <option value="">{t("无实例（只下载到设置里的下载位置）")}</option>
                  {#each dashboard.instances as item (item.id)}
                    <option value={item.id}>{item.name}</option>
                  {/each}
                </select>
              </div>

              {#if instanceId}
                {#if instanceLoading}
                  <div class="browser-status"><span class="spinner" style="width:14px;height:14px;"></span>{t("正在读取实例 Mod 列表…")}</div>
                {:else if instanceError}
                  <div class="notice-strip danger"><Icon name="alert" size={15} /><span>{instanceError}</span></div>
                {/if}
              {:else}
                <p class="hint">
                  {downloadDirConfigured
                    ? t("下载位置：{0}", [effectiveDownloadDir])
                    : t("还没有在「设置」里选择无实例时的下载位置。")}
                  {t(" 下载完成后不会自动删除压缩包。")}
                </p>
              {/if}

              <label class="check-row">
                <input type="checkbox" bind:checked={includePrereqs} onchange={() => void handlePrereqToggle()} />
                <span>
                  <strong>{t("同时下载前置 Mod")}</strong>
                  <small>{instanceId
                    ? t("会自动检测当前实例中是否已有主 Mod 与前置。已有前置会提示并跳过；主 Mod 已存在时仍可点「仍然下载」，但新副本会以停用状态导入。")
                    : t("会读取 Nexus 为所选文件声明的前置 Mod，并按「前置 → 主 Mod」顺序下载到下载位置。")}</small>
                </span>
              </label>
              {#if includePrereqs}
                {#if dependenciesLoading}
                  <div class="browser-status"><span class="spinner" style="width:14px;height:14px;"></span>{t("正在解析前置 Mod…")}</div>
                {:else if dependenciesError}
                  <div class="notice-strip danger">
                    <Icon name="alert" size={15} /><span>{dependenciesError}</span>
                    <button class="btn btn-sm" onclick={() => void loadDependencies()}>{t("重试")}</button>
                  </div>
                {:else if depRows.length > 0}
                  <div class="prereq-preview">
                    <div class="prereq-preview-head">
                      <strong>{t("前置 Mod")}</strong>
                      <span class="muted">{t("共 {0} 组，点下方按钮进入预检确认", [depRows.length])}</span>
                    </div>
                    {#each depRows as row (row.group.id)}
                      <div class="prereq-preview-row">
                        <button
                          type="button"
                          class="prereq-name prereq-name-link"
                          onclick={() => void openPrereqDetail(row.candidate)}
                        >
                          {row.candidate.modName}
                        </button>
                        <span class="tag" class:success={row.action === "skip"} class:gold={row.action === "download"}>
                          {depStatusLabel(row)}
                        </span>
                      </div>
                    {/each}
                  </div>
                {:else if dependencies}
                  <p class="muted" style="font-size:11.5px;">{t("这个文件没有检测到前置 Mod。")}</p>
                {/if}
              {/if}

              <div class="download-bar">
                <div class="download-summary">
                  {#if selectedFile}
                    <strong>{selectedFile.fileName || selectedFile.versionName}</strong>
                    <span class="muted">
                      {selectedFile.version ? `v${selectedFile.version} · ` : ""}{formatBytes(selectedFile.sizeBytes)}
                      {#if includePrereqs && depRows.length > 0}
                        {" · "}{t("共 {0} 个文件", [plannedDownloads])}
                      {/if}
                    </span>
                  {/if}
                </div>
                <button
                  class="btn btn-primary"
                  onclick={() => void openPreflight()}
                  disabled={!selectedFile || filesLoading || !settings?.hasNexusKey}
                >
                  <Icon name="download" size={15} />
                  {instanceId ? t("下载并安装") : t("下载到文件夹")}
                </button>
              </div>
              <p class="hint" style="margin:10px 0 0;">
                {#if instanceId}
                  {autoEnabledPreview
                    ? t("当前设置：新下载并导入的 Mod 会自动启用。")
                    : t("当前设置：新下载并导入的 Mod 会保持停用。")}
                {/if}
                {t(" 免费账号在下载每个文件时，需要在浏览器页面顶部 Download 区点一次「Vortex」按钮（不要点 Slow download）。")}
              </p>
            </section>
          </div>
        </div>
      {/if}
    {:else}
      <section class="panel panel-pad search-panel">
        <form class="search-form" onsubmit={(event) => { event.preventDefault(); void search(1); }}>
          <div class="search-input-wrap">
            <Icon name="search" size={16} />
            <input
              class="input search-input"
              type="search"
              placeholder={t("搜索 Nexus Mod 名称（至少 2 个字符）…")}
              aria-label={t("搜索 Nexus Mod")}
              bind:value={query}
            />
          </div>
          <button class="btn btn-primary" type="submit" disabled={searching}>
            {#if searching}<span class="spinner" style="width:13px;height:13px;"></span>{/if}
            {t("搜索")}
          </button>
        </form>
        <div class="search-options">
          <label class="inline-field">
            <span>{t("排序")}</span>
            <select class="mini-select" bind:value={sort} onchange={() => void search(1)}>
              <option value="endorsements">{t("推荐数")}</option>
              <option value="downloads">{t("下载量")}</option>
              <option value="updated">{t("最近更新")}</option>
              <option value="new">{t("最新发布")}</option>
            </select>
          </label>
          <label class="inline-check">
            <input type="checkbox" bind:checked={onlyModManagers} onchange={() => void search(1)} />
            {t("仅显示支持 Mod 管理器的 Mod")}
          </label>
          <label class="inline-check">
            <input type="checkbox" bind:checked={includeAdult} onchange={() => void search(1)} />
            {t("包含成人内容")}
          </label>
          {#if settings && !settings.hasNexusKey}
            <span class="key-hint">
              <Icon name="info" size={13} />{t("未填写 Nexus API Key：可以搜索和看详情，但读取文件、前置与下载前需要先到设置里填写。")}
              <button class="link-btn" onclick={() => (tab = "settings")}>{t("去设置")}</button>
            </span>
          {/if}
        </div>
      </section>

      {#if searchError}
        <div class="notice-strip danger" style="margin-top:12px;">
          <Icon name="alert" size={16} /><span>{searchError}</span>
          <button class="btn btn-sm" onclick={() => void search(results?.page ?? 1)}>{t("重试")}</button>
        </div>
      {/if}

      <div class="results-head">
        <span class="muted">
          {#if results}
            {#if results.total !== null}
              {t("共 {0} 个结果 · 第 {1} 页", [formatCount(results.total), results.page])}
            {:else}
              {t("第 {0} 页", [results.page])}
            {/if}
          {:else if searching}
            {t("正在搜索…")}
          {/if}
        </span>
        <div class="pager">
          <button class="btn btn-sm" disabled={(results?.page ?? 1) <= 1 || searching} onclick={() => void search((results?.page ?? 1) - 1)}>{t("上一页")}</button>
          <button class="btn btn-sm" disabled={!results?.hasMore || searching} onclick={() => void search((results?.page ?? 1) + 1)}>{t("下一页")}</button>
        </div>
      </div>

      {#if searching && !results}
        <div class="browser-status"><span class="spinner" style="width:16px;height:16px;"></span>{t("正在从 Nexus 搜索 Mod…")}</div>
      {:else if results && results.mods.length === 0}
        <div class="empty-browser">
          <div class="empty-icon"><Icon name="search" size={24} /></div>
          <h3>{t("没有找到匹配的 Mod")}</h3>
          <p>{t("换一个名称关键词，或清空搜索框浏览推荐 Mod。")}</p>
        </div>
      {:else if results}
        <div class="mod-grid">
          {#each results.mods as mod (mod.id)}
            {@const translated = listTranslations[mod.id] ?? {}}
            <div
              class="mod-card"
              role="button"
              tabindex="0"
              onclick={(event) => openCard(mod, event)}
              onkeydown={(event) => modCardKeydown(mod, event)}
            >
              <div class="mod-card-top">
                {#if mod.thumbnailUrl}
                  <img class="mod-thumb" src={mod.thumbnailUrl} alt="" loading="lazy" />
                {:else}
                  <div class="mod-thumb placeholder"><Icon name="package" size={22} /></div>
                {/if}
                <div class="mod-card-copy">
                  <div class="mod-title" title={mod.name}>{mod.name}</div>
                  {#if translated.name && translated.name !== mod.name}
                    <div class="mod-title-translated">{translated.name}</div>
                  {/if}
                  <div class="mod-card-meta">
                    <span>{mod.author || t("未知作者")}</span>
                    {#if mod.version}<span>v{mod.version}</span>{/if}
                    {#if mod.category}<span>{mod.category}</span>{/if}
                  </div>
                </div>
              </div>
              <p class="mod-summary">
                {translated.summary && !showOriginalList[mod.id]
                  ? translated.summary
                  : (mod.summary || t("暂无简介"))}
              </p>
              <div class="mod-card-foot">
                <div class="mod-stats">
                  <span><Icon name="download" size={12} />{formatCount(mod.downloads)}</span>
                  <span><Icon name="spark" size={12} />{formatCount(mod.endorsements)}</span>
                  {#if mod.adult}<span class="tag gold">{t("成人内容")}</span>{/if}
                  {#if !mod.supportsModManagers}<span class="tag">{t("仅网页下载")}</span>{/if}
                </div>
                <div class="mod-card-actions">
                  {#if translated.name || translated.summary}
                    <button class="btn btn-sm" onclick={() => toggleListOriginal(mod.id)}>
                      {showOriginalList[mod.id] ? t("查看译文") : t("查看原文")}
                    </button>
                  {:else}
                    <button
                      class="btn btn-sm"
                      onclick={() => void translateMods([mod], true)}
                      disabled={translatingIds[mod.id] || translatingList}
                    >
                      {#if translatingIds[mod.id]}
                        <span class="spinner" style="width:12px;height:12px;"></span>{t("翻译中…")}
                      {:else}
                        <Icon name="spark" size={13} />{t("翻译")}
                      {/if}
                    </button>
                  {/if}
                  <button class="btn btn-sm btn-primary" onclick={() => void openMod(mod)}>
                    {t("详情与下载")}
                  </button>
                </div>
              </div>
            </div>
          {/each}
        </div>
        <div class="pager bottom-pager">
          <button class="btn btn-sm" disabled={(results.page ?? 1) <= 1 || searching} onclick={() => goToPage(results!.page - 1)}>{t("上一页")}</button>
          <span class="page-buttons">
            {#each pagerPages as page, index (index)}
              {#if page === "ellipsis"}
                <span class="pager-ellipsis">…</span>
              {:else}
                <button
                  class={`btn btn-sm page-btn${page === results.page ? " current" : ""}`}
                  aria-current={page === results.page ? "page" : undefined}
                  disabled={searching}
                  onclick={() => goToPage(page)}
                >{page}</button>
              {/if}
            {/each}
          </span>
          <button class="btn btn-sm" disabled={!results.hasMore || searching} onclick={() => goToPage(results!.page + 1)}>{t("下一页")}</button>
          <span class="pager-jump">
            <input
              class="input page-input"
              type="text"
              inputmode="numeric"
              placeholder={t("页码")}
              aria-label={t("跳转到页码")}
              bind:value={pageInput}
              onkeydown={(event) => {
                if (event.key === "Enter") {
                  event.preventDefault();
                  jumpToPage();
                }
              }}
            />
            <button class="btn btn-sm" onclick={() => jumpToPage()} disabled={searching}>{t("跳转")}</button>
          </span>
        </div>
      {/if}
    {/if}
  {/if}
</div>

<Modal
  open={preflightOpen}
  title={instanceId ? t("下载预检") : t("确认下载")}
  subtitle={detail?.name ?? ""}
  width="680px"
  onClose={() => {
    if (!preflightBusy) preflightOpen = false;
  }}
>
  {#if detail && selectedFile}
    <div class="preflight">
      {#if instanceId && mainExisting}
        <div class="notice-strip warning">
          <Icon name="alert" size={16} />
          <span>
            <strong>{t("当前实例中可能已有这个 Mod：")}</strong>
            {[...mainMatches.exact, ...mainMatches.fuzzy].map((mod) => mod.name).join("、")}
            <br />
            {t("按你的选择可以点「仍然下载」：新副本会以停用状态导入，避免出现两份同时启用的副本。")}
          </span>
        </div>
      {/if}

      <div class="preflight-main">
        <div class="preflight-main-title">
          <span class="tag gold">{t("主 Mod")}</span>
          <strong>{selectedFile.modName}</strong>
          <span class="muted">{selectedFile.fileName || selectedFile.versionName}{selectedFile.version ? ` · v${selectedFile.version}` : ""} · {formatBytes(selectedFile.sizeBytes)}</span>
        </div>
        {#if !selectedFile.supportsModManagers}
          <div class="notice-strip danger"><Icon name="alert" size={15} /><span>{t("这个文件不允许 Mod 管理器下载，只能前往网页手动下载。")}</span></div>
        {/if}
      </div>

      {#if instanceId}
        <div class="preflight-note">
          {#if mainExisting}
            {t("主 Mod 将作为新副本导入，并保持停用。")}
          {:else if autoEnabledPreview}
            {t("主 Mod 与缺失前置导入后会自动启用。")}
          {:else}
            {t("主 Mod 与缺失前置导入后会保持停用，可在 Mod 页手动启用。")}
          {/if}
        </div>
      {:else}
        <div class="preflight-dir">
          <span class="field-label">{t("下载位置")}</span>
          <code>{effectiveDownloadDir}</code>
          <p class="muted" style="font-size:11.5px; line-height:1.6;">
            {t("没有选择实例：下载完成后压缩包会保留在这个文件夹，不会自动安装或删除。")}
          </p>
        </div>
      {/if}

        {#if includePrereqs}
          <div class="preflight-section-title">
            <strong>{t("前置 Mod")}</strong>
            <span class="muted">
              {dependenciesLoading ? t("正在解析…") : t("{0} 组", [depRows.length])}
            </span>
          </div>
          {#if dependenciesLoading}
            <div class="browser-status"><span class="spinner" style="width:14px;height:14px;"></span>{t("正在解析前置 Mod…")}</div>
          {:else if dependenciesError}
            <div class="notice-strip danger"><Icon name="alert" size={15} /><span>{dependenciesError}</span></div>
          {:else if depRows.length === 0}
            <p class="muted" style="font-size:11.5px;">{t("这个文件没有检测到前置 Mod。")}</p>
          {:else}
            <div class="preflight-deps">
              {#each depRows as row (row.group.id)}
                {@const override = depOverrides[row.group.id] ?? {}}
                <div class="preflight-dep">
                  <div class="preflight-dep-head">
                    <select
                      class="mini-select dep-candidate"
                      value={row.candidateUid}
                      onchange={(event) =>
                        updateDepOverride(row.group.id, {
                          candidateUid: event.currentTarget.value,
                          forceDownload: false,
                          confirmFuzzy: undefined,
                          downloadMissing: undefined,
                          enableExisting: undefined
                        })}
                      disabled={row.group.candidates.length <= 1}
                    >
                      {#each row.group.candidates as candidate (candidate.versionUid)}
                        <option value={candidate.versionUid}>
                          {candidate.modName}{candidate.version ? ` — v${candidate.version}` : ""} · {formatBytes(candidate.sizeBytes)}
                        </option>
                      {/each}
                    </select>
                    <span class="tag" class:success={row.action === "skip"} class:gold={row.action === "download"}>
                      {depStatusLabel(row)}
                    </span>
                  </div>
                  {#if row.exact.length > 0}
                    <div class="preflight-dep-match">
                      {t("已安装：{0}", [row.exact.map((mod) => mod.name).join("、")])}
                    </div>
                  {:else if row.fuzzy.length > 0}
                    <div class="preflight-dep-match">
                      {t("可能已安装（名称匹配）：{0}", [row.fuzzy.map((mod) => mod.name).join("、")])}
                    </div>
                  {/if}
                  {#if !row.candidate.supportsModManagers && row.action === "download"}
                    <div class="notice-strip danger" style="margin-top:6px;"><Icon name="alert" size={14} /><span>{t("这个前置文件不允许 Mod 管理器下载，请更换候选版本或前往网页手动下载。")}</span></div>
                  {/if}
                  <div class="preflight-dep-actions">
                    {#if row.exact.length > 0}
                      <label class="inline-check">
                        <input
                          type="checkbox"
                          checked={override.forceDownload ?? false}
                          onchange={(event) => updateDepOverride(row.group.id, { forceDownload: event.currentTarget.checked })}
                        />
                        {t("仍然下载此前置")}
                      </label>
                    {:else if row.fuzzy.length > 0}
                      <label class="inline-check">
                        <input
                          type="checkbox"
                          checked={override.confirmFuzzy ?? true}
                          onchange={(event) => updateDepOverride(row.group.id, { confirmFuzzy: event.currentTarget.checked })}
                        />
                        {t("确认已有，跳过下载")}
                      </label>
                    {:else}
                      <label class="inline-check">
                        <input
                          type="checkbox"
                          checked={override.downloadMissing ?? true}
                          onchange={(event) => updateDepOverride(row.group.id, { downloadMissing: event.currentTarget.checked })}
                        />
                        {t("下载并安装")}
                      </label>
                    {/if}
                    {#if row.action === "skip" && row.targets.some((mod) => !mod.enabled)}
                      <label class="inline-check">
                        <input
                          type="checkbox"
                          checked={override.enableExisting ?? true}
                          onchange={(event) => updateDepOverride(row.group.id, { enableExisting: event.currentTarget.checked })}
                        />
                        {t("顺便启用已安装的前置")}
                      </label>
                    {/if}
                  </div>
                </div>
              {/each}
            </div>
          {/if}
        {/if}
        <p class="preflight-footnote">
          {instanceId
            ? t("免费账号下载每个文件时，启动器会打开浏览器对应页面；请在网页顶部 Download 区点「Vortex」按钮（不要点 Slow download）完成授权。授权后会自动下载并按顺序导入（前置先装、主 Mod 后装）。")
            : t("免费账号下载每个文件时，启动器会打开浏览器对应页面；请在网页顶部 Download 区点「Vortex」按钮（不要点 Slow download）完成授权。授权后会自动下载（前置先装、主 Mod 后装）。")}
        </p>

      {#if unsupportedSelected}
        <div class="notice-strip danger" style="margin-top:10px;">
          <Icon name="alert" size={15} /><span>{t("选中的文件不允许 Mod 管理器下载，无法自动下载。请更换版本或前往网页手动下载。")}</span>
        </div>
      {/if}
      {#if preflightError}
        <div class="notice-strip danger" style="margin-top:10px;">
          <Icon name="alert" size={15} /><span>{preflightError}</span>
        </div>
      {/if}
    </div>
  {/if}
  {#snippet footer()}
    <button class="btn" onclick={() => (preflightOpen = false)} disabled={preflightBusy}>{t("取消")}</button>
    {#if instanceId}
      {#if mainExisting}
        <button class="btn btn-primary" onclick={() => void startFromPreflight(true)} disabled={preflightBusy || unsupportedSelected || (includePrereqs && dependenciesLoading)}>
          {#if preflightBusy}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
          {t("仍然下载（导入为停用）")}
        </button>
      {:else}
        <button class="btn btn-primary" onclick={() => void startFromPreflight(false)} disabled={preflightBusy || unsupportedSelected || (includePrereqs && dependenciesLoading)}>
          {#if preflightBusy}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
          {t("开始下载并安装")}
        </button>
      {/if}
    {:else}
      <button class="btn btn-primary" onclick={() => void startFromPreflight(false)} disabled={preflightBusy || unsupportedSelected || (includePrereqs && dependenciesLoading)}>
        {#if preflightBusy}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
        {t("开始下载")}
      </button>
    {/if}
  {/snippet}
</Modal>

<FomodPickerModal
  open={fomodPicker !== null}
  archivePath={fomodPicker?.archivePath ?? null}
  busy={fomodBusy}
  onConfirm={(selected) => void confirmFomod(selected)}
  onCancel={() => {
    if (!fomodBusy) fomodPicker = null;
  }}
/>

<Modal
  open={galleryOpen !== null}
  title={detail?.name ?? ""}
  width="960px"
  onClose={() => (galleryOpen = null)}
>
  {#if galleryOpen}
    <img class="gallery-full" src={galleryOpen} alt="" />
  {/if}
</Modal>

<style>
  .browser-page {
    padding-bottom: 40px;
  }

  .browser-tabs {
    display: inline-flex;
    gap: 4px;
    padding: 4px;
    border: 1px solid var(--border);
    border-radius: 12px;
    background: var(--surface-soft);
  }

  .browser-tab {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 34px;
    padding: 0 13px;
    border-radius: 9px;
    color: var(--muted);
    font-size: 12.5px;
    font-weight: 550;
  }

  .browser-tab.active {
    background: rgba(var(--accent-rgb), 0.14);
    color: var(--accent-strong);
  }

  .browser-status {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 16px 2px;
    color: var(--muted);
    font-size: 12px;
  }

  .search-panel {
    margin-bottom: 12px;
  }

  .search-form {
    display: flex;
    gap: 9px;
  }

  .search-input-wrap {
    position: relative;
    flex: 1;
    min-width: 0;
  }

  .search-input-wrap :global(svg) {
    position: absolute;
    top: 50%;
    left: 13px;
    color: var(--muted-2);
    transform: translateY(-50%);
    pointer-events: none;
  }

  .search-input {
    padding-left: 37px;
  }

  .search-options {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px 16px;
    margin-top: 11px;
    font-size: 11.5px;
  }

  .inline-field {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--muted);
  }

  .mini-select {
    min-height: 30px;
    padding: 0 9px;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface-soft);
    color: var(--text);
    font-size: 11.5px;
    outline: none;
  }

  .inline-check {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--muted);
    font-size: 11.5px;
    cursor: pointer;
  }

  .inline-check input {
    accent-color: var(--gold-strong);
  }

  .key-hint {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    color: var(--gold-strong);
    line-height: 1.5;
  }

  .link-btn {
    color: var(--accent-strong);
    font-size: 11.5px;
    text-decoration: underline;
  }

  .results-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin: 4px 2px 10px;
    font-size: 11.5px;
  }

  .pager {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .bottom-pager {
    justify-content: center;
    flex-wrap: wrap;
    margin-top: 14px;
  }

  .page-buttons {
    display: inline-flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px;
  }

  .page-btn {
    min-width: 30px;
    justify-content: center;
    padding: 0 7px;
  }

  .page-btn.current {
    border-color: rgba(var(--accent-rgb), 0.55);
    background: rgba(var(--accent-rgb), 0.14);
    color: var(--accent-strong);
    font-weight: 650;
  }

  .pager-ellipsis {
    color: var(--muted-2);
    padding: 0 2px;
  }

  .pager-jump {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    margin-left: 6px;
  }

  .page-input {
    width: 58px;
    min-height: 30px;
    padding: 0 6px;
    font-size: 11.5px;
    text-align: center;
  }

  .task-count {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 18px;
    height: 18px;
    padding: 0 5px;
    border-radius: 99px;
    background: var(--accent);
    color: #fff;
    font-size: 10px;
    font-weight: 650;
  }

  .task-page {
    margin-top: 10px;
  }

  .task-page-head {
    align-items: center;
  }

  .task-page-heading {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .mod-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(330px, 1fr));
    gap: 12px;
  }

  .mod-card {
    display: flex;
    flex-direction: column;
    gap: 9px;
    padding: 13px;
    border: 1px solid var(--border);
    border-radius: 14px;
    background: var(--surface);
    cursor: pointer;
    transition:
      border-color 0.18s ease,
      background 0.18s ease,
      transform 0.18s var(--ease-out);
  }

  .mod-card:hover {
    border-color: rgba(var(--accent-rgb), 0.35);
    background: rgba(var(--accent-rgb), 0.04);
    transform: translateY(-1px);
  }

  .mod-card:focus-visible {
    outline: 2px solid var(--gold);
    outline-offset: 2px;
  }

  .mod-card-top {
    display: flex;
    align-items: flex-start;
    gap: 10px;
  }

  .mod-thumb {
    width: 70px;
    height: 70px;
    flex: 0 0 auto;
    border-radius: 10px;
    object-fit: cover;
    background: var(--surface-soft);
  }

  .mod-thumb.placeholder,
  .detail-thumb.placeholder {
    display: grid;
    place-items: center;
    color: var(--muted-2);
  }

  .mod-card-copy {
    flex: 1;
    min-width: 0;
  }

  .mod-title {
    overflow: hidden;
    color: var(--text);
    font-size: 13px;
    font-weight: 600;
    line-height: 1.4;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .mod-title-translated {
    margin-top: 2px;
    color: var(--accent-strong);
    font-size: 11.5px;
    line-height: 1.45;
  }

  .mod-card-meta {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 8px;
    margin-top: 4px;
    color: var(--muted-2);
    font-size: 10.5px;
  }

  .mod-summary {
    display: -webkit-box;
    min-height: 34px;
    margin: 0;
    overflow: hidden;
    color: var(--muted);
    font-size: 11.5px;
    line-height: 1.55;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
  }

  .mod-card-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 7px;
    margin-top: auto;
  }

  .mod-stats {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 7px;
    color: var(--muted-2);
    font-size: 10.5px;
  }

  .mod-stats > span {
    display: inline-flex;
    align-items: center;
    gap: 3px;
  }

  .mod-card-actions {
    display: flex;
    gap: 5px;
  }

  .empty-browser {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 42px 20px;
    border: 1px dashed var(--border);
    border-radius: 14px;
    color: var(--muted);
    text-align: center;
  }

  .empty-browser h3 {
    margin: 0;
    color: var(--text);
    font-size: 14px;
  }

  .empty-browser p {
    margin: 0;
    font-size: 12px;
  }

  .empty-icon {
    display: grid;
    place-items: center;
    width: 46px;
    height: 46px;
    border-radius: 14px;
    background: rgba(var(--gold-rgb), 0.09);
    color: var(--gold);
  }

  .detail-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    margin-bottom: 10px;
  }

  .detail-hero {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 14px;
    margin-bottom: 12px;
  }

  .detail-hero-main {
    display: flex;
    align-items: flex-start;
    gap: 14px;
    min-width: 0;
  }

  .detail-thumb {
    width: 96px;
    height: 96px;
    flex: 0 0 auto;
    border-radius: 13px;
    object-fit: cover;
    background: var(--surface-soft);
  }

  .detail-copy {
    min-width: 0;
  }

  .detail-copy h2 {
    margin: 0;
    color: var(--text);
    font-size: 19px;
    font-weight: 650;
    line-height: 1.35;
  }

  .translated-name {
    margin-top: 3px;
    color: var(--accent-strong);
    font-size: 13px;
    font-weight: 550;
  }

  .detail-meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px 10px;
    margin-top: 7px;
    color: var(--muted-2);
    font-size: 11px;
  }

  .detail-summary {
    margin: 8px 0 0;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.6;
  }

  .detail-hero-actions {
    display: flex;
    flex: 0 0 auto;
    flex-wrap: wrap;
    gap: 6px;
  }

  .detail-gallery-panel {
    margin-bottom: 12px;
  }

  .detail-gallery {
    display: flex;
    flex-wrap: nowrap;
    gap: 8px;
    overflow-x: auto;
    overflow-y: hidden;
    padding-bottom: 6px;
    scroll-behavior: smooth;
  }

  .detail-gallery-item {
    display: block;
    flex: 0 0 240px;
    overflow: hidden;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface-soft);
    aspect-ratio: 16 / 9;
    cursor: zoom-in;
  }

  .detail-gallery::-webkit-scrollbar {
    height: 10px;
  }

  .detail-gallery::-webkit-scrollbar-thumb {
    border-radius: 99px;
    background: var(--border);
  }

  .detail-gallery-item img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .gallery-full {
    display: block;
    max-width: 100%;
    max-height: 70vh;
    margin: 0 auto;
    border-radius: 10px;
    object-fit: contain;
  }

  .detail-grid {
    display: grid;
    grid-template-columns: minmax(0, 1.05fr) minmax(0, 0.95fr);
    align-items: start;
    gap: 12px;
  }

  .detail-col {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }

  .tag-row {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }

  .description-text {
    max-height: 560px;
    margin: 0;
    overflow-y: auto;
    color: var(--muted);
    font-family: inherit;
    font-size: 12px;
    line-height: 1.7;
    white-space: pre-wrap;
    word-break: break-word;
  }

  .file-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 310px;
    overflow-y: auto;
    padding-right: 2px;
  }

  .file-row {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 8px 9px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.022);
    cursor: pointer;
  }

  .file-row.selected {
    border-color: rgba(var(--accent-rgb), 0.5);
    background: rgba(var(--accent-rgb), 0.08);
  }

  .file-row input {
    margin-top: 3px;
    accent-color: var(--gold-strong);
  }

  .file-copy {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }

  .file-name-line {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
  }

  .file-name-line strong {
    font-size: 12px;
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .file-meta {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 9px;
    color: var(--muted-2);
    font-size: 10.5px;
  }

  .file-desc {
    color: var(--muted);
    font-size: 10.5px;
    line-height: 1.5;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .file-desc-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 1px;
  }

  .file-desc-actions .link-btn {
    font-size: 10.5px;
  }

  .hint {
    margin: 0 0 10px;
    color: var(--muted-2);
    font-size: 11.5px;
    line-height: 1.6;
  }

  .check-row {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    margin: 8px 0 10px;
    font-size: 12px;
    line-height: 1.5;
    cursor: pointer;
  }

  .check-row input {
    margin-top: 2px;
    accent-color: var(--gold-strong);
  }

  .check-row strong {
    display: block;
    font-weight: 600;
  }

  .check-row small {
    display: block;
    margin-top: 2px;
    color: var(--muted-2);
    font-size: 11px;
    line-height: 1.6;
  }

  .prereq-preview {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-bottom: 10px;
    padding: 9px 10px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.022);
  }

  .prereq-preview-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
    font-size: 11px;
  }

  .prereq-preview-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 11.5px;
  }

  .prereq-name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .prereq-name-link {
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent-strong);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .prereq-name-link:hover {
    text-decoration: underline;
  }

  .download-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px;
    margin-top: 6px;
    padding-top: 12px;
    border-top: 1px solid var(--border);
  }

  .download-summary {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    font-size: 12px;
  }

  .download-summary strong {
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .download-summary .muted {
    font-size: 10.5px;
  }

  .task-panel {
    margin-top: 16px;
  }

  .task-empty {
    margin: 0;
    font-size: 11.5px;
  }

  .task-list {
    display: flex;
    flex-direction: column;
    gap: 9px;
  }

  .task-card {
    padding: 10px 11px;
    border: 1px solid var(--border);
    border-radius: 12px;
    background: rgba(255, 255, 255, 0.022);
  }

  .task-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 10px;
  }

  .task-head-copy strong {
    display: block;
    font-size: 12.5px;
    font-weight: 600;
  }

  .task-sub {
    display: block;
    margin-top: 2px;
    color: var(--muted-2);
    font-size: 10.5px;
  }

  .task-head-actions {
    display: flex;
    align-items: center;
    flex: 0 0 auto;
    gap: 6px;
  }

  .task-items {
    display: flex;
    flex-direction: column;
    gap: 5px;
    margin-top: 8px;
  }

  .task-item {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 10px;
    padding: 7px 8px;
    border: 1px solid var(--border);
    border-radius: 9px;
    background: rgba(255, 255, 255, 0.018);
  }

  .task-item-main {
    flex: 1;
    min-width: 0;
  }

  .task-item-title {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
    font-size: 11.5px;
  }

  .task-item-title strong {
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .task-file-name {
    font-size: 10.5px;
  }

  .task-item-state {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 8px;
    margin-top: 3px;
    color: var(--muted);
    font-size: 10.5px;
    line-height: 1.5;
  }

  .task-message {
    color: var(--muted-2);
  }

  .task-item-actions {
    display: flex;
    flex: 0 0 auto;
    flex-wrap: wrap;
    gap: 5px;
  }

  .task-progress {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 5px;
  }

  .task-progress-track {
    flex: 1;
    height: 5px;
    overflow: hidden;
    border-radius: 99px;
    background: rgba(var(--gold-rgb), 0.14);
  }

  .task-progress-track span {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: linear-gradient(90deg, var(--gold-strong), var(--gold));
    transition: width 0.2s ease;
  }

  .task-progress-copy {
    flex: 0 0 auto;
    color: var(--muted-2);
    font-size: 10px;
    font-variant-numeric: tabular-nums;
  }

  .preflight {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .preflight-main {
    padding: 10px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.022);
  }

  .preflight-main-title {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    font-size: 12px;
  }

  .preflight-main-title strong {
    font-weight: 600;
  }

  .preflight-main-title .muted {
    font-size: 10.5px;
  }

  .preflight-note {
    color: var(--muted);
    font-size: 11.5px;
    line-height: 1.55;
  }

  .preflight-section-title {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
    margin-top: 2px;
    font-size: 12px;
  }

  .preflight-section-title .muted {
    font-size: 10.5px;
  }

  .preflight-deps {
    display: flex;
    flex-direction: column;
    gap: 7px;
    max-height: 300px;
    overflow-y: auto;
    padding-right: 2px;
  }

  .preflight-dep {
    padding: 9px 10px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.022);
  }

  .preflight-dep-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .dep-candidate {
    flex: 1;
    min-width: 0;
    max-width: 100%;
  }

  .preflight-dep-match {
    margin-top: 5px;
    color: var(--muted);
    font-size: 10.5px;
    line-height: 1.5;
    overflow-wrap: anywhere;
  }

  .preflight-dep-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 14px;
    margin-top: 6px;
  }

  .preflight-footnote {
    margin: 0;
    color: var(--muted-2);
    font-size: 10.5px;
    line-height: 1.6;
  }

  .preflight-dir code {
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

  .row-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  @media (max-width: 1050px) {
    .detail-grid {
      grid-template-columns: 1fr;
    }
  }

  @media (max-width: 760px) {
    .mod-grid {
      grid-template-columns: 1fr;
    }
    .detail-hero {
      flex-direction: column;
    }
  }
</style>
