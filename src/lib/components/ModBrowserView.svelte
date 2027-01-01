<script lang="ts">
  import { onMount, untrack } from "svelte";
  import type {
    AiRecommendationResult,
    AiSettingsView,
    Dashboard,
    FavoriteCollection,
    FavoriteMod,
    InstanceDetail,
    ModBrowserSettings,
    ModEntry,
    NexusCategory,
    NexusDependencyGroup,
    NexusFileVersion,
    NexusModDetail,
    NexusModSummary,
    NexusSearchResult
  } from "../types";
  import { api, errorText } from "../api";
  import { formatBytes, formatDateTime } from "../format";
  import { i18n, t } from "../i18n.svelte";
  import { aiAssistant } from "../ai.svelte";
  import { nexusCategoryLabel } from "../nexusCategories";
  import { toast } from "../toast.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";
  import FavoritePickerModal from "./FavoritePickerModal.svelte";
  import MultiSelectFilter from "./MultiSelectFilter.svelte";
  import ModBrowserSettingsPanel from "./ModBrowserSettings.svelte";
  import Select from "./Select.svelte";

  type Props = {
    dashboard: Dashboard;
  };
  let { dashboard }: Props = $props();

  type DepRow = {
    group: NexusDependencyGroup;
    candidate: NexusFileVersion;
    targets: ModEntry[];
    imported: boolean;
  };

  let tab = $state<"browse" | "random" | "favorites" | "recommend" | "settings">("browse");
  let settings = $state<ModBrowserSettings | null>(null);
  let settingsLoading = $state(true);
  let settingsError = $state("");

  // ---------- 列表 ----------
  let query = $state("");
  let sort = $state("endorsements");
  let includeAdult = $state(false);
  let categoryFilters = $state<string[]>([]);
  let tagFilters = $state<string[]>([]);
  let languageFilters = $state<string[]>([]);
  let categories = $state<NexusCategory[]>([]);
  let tags = $state<NexusCategory[]>([]);
  let languages = $state<NexusCategory[]>([]);
  let searching = $state(false);
  let searchError = $state("");
  let searchTicket = 0;
  let pageInput = $state("");
  let results = $state<NexusSearchResult | null>(null);
  let listTranslations = $state<Record<string, { name?: string; summary?: string }>>({});
  let showOriginalList = $state<Record<string, boolean>>({});
  let translatingList = $state(false);
  let translatingIds = $state<Record<string, boolean>>({});

  // ---------- AI 推荐 ----------
  let aiSettings = $state<AiSettingsView | null>(null);
  let aiSettingsLoading = $state(false);
  let recommendModel = $state("");
  let recommendRequest = $state("");
  let recommendLoading = $state(false);
  let recommendError = $state("");
  let recommendResult = $state<AiRecommendationResult | null>(null);
  let recommendTicket = 0;
  let seenAiSettingsTick = 0;
  let seenAiMutationTick = 0;

  // ---------- 随机 ----------
  let randomResults = $state<NexusSearchResult | null>(null);
  let randomLoading = $state(false);
  let randomError = $state("");
  let randomTicket = 0;

  // ---------- 收藏 ----------
  let favoriteCollections = $state<FavoriteCollection[]>([]);
  let favoritesLoading = $state(false);
  let favoritesError = $state("");
  let favoriteCollectionId = $state("");
  let favoriteDialogOpen = $state(false);
  let favoriteDialogMod = $state<NexusModSummary | null>(null);
  let favoriteEditorMode = $state<"create" | "rename" | null>(null);
  let favoriteEditorName = $state("");
  let favoriteEditorError = $state("");
  let favoriteActionBusy = $state(false);
  let favoriteDeleteId = $state<string | null>(null);
  let favoriteSelectionMode = $state(false);
  let selectedFavoriteIds = $state<string[]>([]);
  let bulkRemoving = $state(false);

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
  let translationPickerOpen = $state(false);
  let translationPickerLanguage = $state("");
  let translationPickerLoading = $state(false);
  let translationPickerError = $state("");
  let translationPickerResult = $state<NexusSearchResult | null>(null);
  let fileTranslations = $state<Record<string, string>>({});
  let fileShowOriginal = $state<Record<string, boolean>>({});
  let translatingFiles = $state<Record<string, boolean>>({});
  let dependencies = $state<NexusDependencyGroup[] | null>(null);
  let dependenciesLoading = $state(false);
  let dependenciesError = $state("");
  let depsVersionUid = "";
  let depsTicket = 0;
  let instanceId = $state("");
  let instanceDetail = $state<InstanceDetail | null>(null);
  let instanceLoading = $state(false);
  let instanceError = $state("");
  let instanceTicket = 0;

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
      const candidateUid = recommendedCandidate(group.candidates);
      const candidate =
        group.candidates.find((item) => item.versionUid === candidateUid) ?? group.candidates[0];
      const matches = findMatches(candidate, instanceMods);
      const targets = matches.exact.length > 0 ? matches.exact : matches.fuzzy;
      return { group, candidate, targets, imported: targets.length > 0 };
    });
  });
  const importedDepCount = $derived(depRows.filter((row) => row.imported).length);
  const visibleMods = $derived(results?.mods ?? []);
  const sortOptions = $derived([
    { value: "endorsements", label: t("推荐数") },
    { value: "downloads", label: t("下载量") },
    { value: "updated", label: t("最近更新") },
    { value: "new", label: t("最新发布") }
  ]);
  const categoryOptions = $derived(
    categories.map((category) => ({
      value: category.name,
      label: nexusCategoryLabel(category.name),
      count: category.count
    }))
  );
  const tagOptions = $derived(
    tags.map((tag) => ({ value: tag.name, label: tag.name, count: tag.count }))
  );
  const languageOptions = $derived(
    languages.map((language) => ({
      value: language.name,
      label: language.name,
      count: language.count
    }))
  );
  const favoriteIds = $derived(
    new Set(
      favoriteCollections.flatMap((collection) =>
        collection.mods.map((mod) => mod.gameScopedId)
      )
    )
  );
  const allFavoriteMods = $derived.by(() => {
    const seen = new Map<string, FavoriteMod>();
    for (const collection of favoriteCollections) {
      for (const mod of collection.mods) {
        if (!seen.has(mod.gameScopedId)) seen.set(mod.gameScopedId, mod);
      }
    }
    return [...seen.values()].sort((a, b) => b.addedAt - a.addedAt);
  });
  const visibleFavoriteMods = $derived(
    favoriteCollectionId
      ? [...(favoriteCollections.find((collection) => collection.id === favoriteCollectionId)?.mods ?? [])].sort(
          (a, b) => b.addedAt - a.addedAt
        )
      : allFavoriteMods
  );
  const activeFavoriteCollection = $derived(
    favoriteCollectionId
      ? (favoriteCollections.find((collection) => collection.id === favoriteCollectionId) ?? null)
      : null
  );
  const favoriteDeleteTarget = $derived(
    favoriteDeleteId
      ? (favoriteCollections.find((collection) => collection.id === favoriteDeleteId) ?? null)
      : null
  );
  const allVisibleFavoritesSelected = $derived(
    visibleFavoriteMods.length > 0 &&
      visibleFavoriteMods.every((mod) => selectedFavoriteIds.includes(mod.gameScopedId))
  );
  const detailFavorite = $derived(detail ? favoriteIds.has(detail.gameScopedId) : false);
  $effect(() => {
    // Favorites change (tab switch, collection filter, newly added mods) —
    // keep the auto-translated names applied to whatever is visible.
    if (tab === "favorites" && settings?.translationEnabled && settings.autoTranslateList) {
      void translateMods(visibleFavoriteMods, false);
    }
  });
  const detailLanguages = $derived(
    detail
      ? detail.languages?.length
        ? detail.languages
        : detail.tags.filter((tag) => languageOptions.some((option) => option.value === tag))
      : []
  );
  const pageTitle = $derived(
    tab === "settings"
      ? t("Mod 浏览设置")
      : tab === "random"
        ? t("随机 Mod")
        : tab === "recommend"
          ? t("AI 推荐")
        : tab === "favorites"
          ? t("已收藏")
          : detailModId
            ? t("Mod 详情")
            : t("Mod 浏览")
  );
  const pageSubtitle = $derived(
    tab === "settings"
      ? t("配置 Nexus API Key、下载目录与翻译选项。")
      : tab === "random"
        ? t("每次随机挑选 12 个 Mod，换一批看看有没有新发现。")
        : tab === "recommend"
          ? t("根据所选实例已装的 Mod，让 AI 分析偏好并推荐真实可用的 Nexus Mod。")
        : tab === "favorites"
          ? t("查看收藏到各个收藏夹的 Mod，点击卡片查看详情。")
          : detailModId
            ? t("查看 Mod 的介绍、支持语言、前置与文件版本。")
            : t("在启动器内浏览 Nexus Mods，查看前置、翻译名称与介绍，并前往浏览器下载。")
  );
  const instanceOptions = $derived([
    { value: "", label: t("选择实例以检测") },
    ...dashboard.instances.map((item) => ({ value: item.id, label: item.name }))
  ]);
  const recommendInstanceOptions = $derived([
    { value: "", label: t("选择要分析的实例") },
    ...dashboard.instances.map((item) => ({ value: item.id, label: item.name }))
  ]);
  function modelOptionsFrom(settings: AiSettingsView | null) {
    const options: Array<{ value: string; label: string }> = [];
    for (const provider of settings?.providers ?? []) {
      for (const model of provider.models) {
        options.push({
          value: `${provider.id}::${model.id}`,
          label: `${model.name || model.id} · ${provider.name}`
        });
      }
    }
    return options;
  }
  const recommendModelOptions = $derived(modelOptionsFrom(aiSettings));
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
    if (settings.translationEngine === "microsoft") return true;
    if (settings.translationEngine === "ai") return true;
    return settings.hasDeeplKey;
  }

  function promptTranslationSettings() {
    toast.error(
      t("请先在「Mod 浏览 → 设置」中启用翻译（DeepL 需填写 API Key，AI 翻译需选择模型）"),
      t("翻译尚未配置")
    );
    tab = "settings";
  }

  // ---------- 设置 ----------
  function translateLoadedLists() {
    if (!settings?.translationEnabled || !settings.autoTranslateList) return;
    if (results) void translateMods(results.mods, false);
    if (randomResults) void translateMods(randomResults.mods, false);
    if (favoriteCollections.length > 0) void translateMods(visibleFavoriteMods, false);
  }

  async function loadSettings() {
    settingsLoading = true;
    settingsError = "";
    try {
      settings = await api.getModBrowserSettings();
      translateLoadedLists();
    } catch (error) {
      settingsError = errorText(error);
    } finally {
      settingsLoading = false;
    }
  }

  async function loadAiSettings() {
    aiSettingsLoading = true;
    try {
      const next = await api.aiGetSettings();
      aiSettings = next;
      const options = modelOptionsFrom(next);
      if (!options.some((option) => option.value === recommendModel)) {
        recommendModel =
          next.activeModel && options.some((option) => option.value === next.activeModel)
            ? next.activeModel
            : (options[0]?.value ?? "");
      }
    } catch {
      // 推荐面板会在没有模型时给出配置入口。
    } finally {
      aiSettingsLoading = false;
    }
  }

  async function generateRecommendations() {
    if (recommendLoading) return;
    if (!instanceId) {
      toast.error(t("请先选择要分析的实例"), t("无法生成推荐"));
      return;
    }
    const model = recommendModel || aiSettings?.activeModel || "";
    if (!model) {
      toast.error(
        t("请先在 AI 助手中配置供应商、保存模型并选择当前模型"),
        t("尚未配置 AI 模型")
      );
      aiAssistant.openDrawer("settings");
      return;
    }
    recommendTicket += 1;
    const ticket = recommendTicket;
    recommendLoading = true;
    recommendError = "";
    try {
      const result = await api.aiRecommendMods({
        instanceId,
        request: recommendRequest.trim() || null,
        model: model || null
      });
      if (ticket !== recommendTicket) return;
      recommendResult = result;
    } catch (error) {
      if (ticket !== recommendTicket) return;
      recommendError = errorText(error);
    } finally {
      if (ticket === recommendTicket) recommendLoading = false;
    }
  }

  async function loadFilters() {
    try {
      const [nextCategories, nextTags, nextLanguages] = await Promise.all([
        api.nexusListCategories(includeAdult),
        api.nexusListTags(includeAdult),
        api.nexusListLanguages(includeAdult)
      ]);
      categories = nextCategories;
      tags = nextTags;
      languages = nextLanguages;
    } catch {
      // 筛选项读取失败时仍可浏览；下拉里只保留已选条件。
      categories = [];
      tags = [];
      languages = [];
    }
  }

  function handleSettingsSaved(next: ModBrowserSettings) {
    const engineChanged =
      settings?.translationEngine !== next.translationEngine ||
      settings?.translationTarget !== next.translationTarget ||
      settings?.translationModel !== next.translationModel;
    const wasAutoList = Boolean(settings?.translationEnabled && settings.autoTranslateList);
    settings = next;
    if (engineChanged) {
      listTranslations = {};
      detailTranslation = {};
    }
    if (next.translationEnabled && next.autoTranslateList) {
      // Apply the auto-translate switch right away to every list already
      // loaded, regardless of which tab is currently visible.
      translateLoadedLists();
    } else if (wasAutoList) {
      // Turning the switch off restores the original names and summaries.
      listTranslations = {};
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
        onlyModManagers: false,
        categories: categoryFilters.length ? categoryFilters : undefined,
        tags: tagFilters.length ? tagFilters : undefined,
        languages: languageFilters.length ? languageFilters : undefined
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

  function applyCategory(next: string) {
    tab = "browse";
    categoryFilters = [next];
    void search(1);
  }

  function setCategoryFilters(next: string[]) {
    categoryFilters = next;
    void search(1);
  }

  function setTagFilters(next: string[]) {
    tagFilters = next;
    void search(1);
  }

  function setLanguageFilters(next: string[]) {
    languageFilters = next;
    void search(1);
  }

  async function loadRandom() {
    const ticket = ++randomTicket;
    randomLoading = true;
    randomError = "";
    try {
      const result = await api.nexusRandomMods(includeAdult);
      if (ticket !== randomTicket) return;
      randomResults = result;
      if (settings?.translationEnabled && settings.autoTranslateList) {
        void translateMods(result.mods, false);
      }
    } catch (error) {
      if (ticket === randomTicket) randomError = errorText(error);
    } finally {
      if (ticket === randomTicket) randomLoading = false;
    }
  }

  async function loadFavorites() {
    favoritesLoading = true;
    favoritesError = "";
    try {
      favoriteCollections = await api.listModFavorites();
      if (
        favoriteCollectionId &&
        !favoriteCollections.some((collection) => collection.id === favoriteCollectionId)
      ) {
        favoriteCollectionId = "";
      }
    } catch (error) {
      favoritesError = errorText(error);
    } finally {
      favoritesLoading = false;
    }
  }

  function switchTab(next: "browse" | "random" | "favorites" | "recommend" | "settings") {
    if (next === tab) {
      if (detailModId) backToList();
      return;
    }
    if (detailModId) backToList();
    if (next !== "favorites") {
      favoriteSelectionMode = false;
      selectedFavoriteIds = [];
      favoriteEditorMode = null;
      favoriteDeleteId = null;
    }
    tab = next;
    if (next === "browse" && !results && !searching) void search(1);
    if (next === "random" && !randomResults) void loadRandom();
    if (next === "favorites") void loadFavorites();
    if (next === "recommend" && !aiSettings && !aiSettingsLoading) void loadAiSettings();
  }

  $effect(() => {
    const tick = aiAssistant.settingsTick;
    if (tick === seenAiSettingsTick) return;
    seenAiSettingsTick = tick;
    untrack(() => {
      void loadAiSettings();
    });
  });

  $effect(() => {
    const tick = aiAssistant.mutationTick;
    if (tick === seenAiMutationTick) return;
    seenAiMutationTick = tick;
    untrack(() => {
      void loadSettings();
      void loadAiSettings();
    });
  });

  function openFavoriteDialog() {
    if (!detail) return;
    favoriteDialogMod = {
      id: detail.id,
      gameScopedId: detail.gameScopedId,
      name: detail.name,
      summary: detailSummary,
      version: detail.version,
      author: detail.author,
      category: detail.category,
      thumbnailUrl: detail.thumbnailUrl,
      endorsements: detail.endorsements,
      downloads: detail.downloads,
      uniqueDownloads: 0,
      fileSizeKb: 0,
      createdAt: "",
      updatedAt: "",
      adult: detail.adult,
      supportsModManagers: true
    };
    favoriteDialogOpen = true;
  }

  function handleFavoriteCollections(next: FavoriteCollection[]) {
    favoriteCollections = next;
  }

  function handleFavoritesSaved(next: FavoriteCollection[]) {
    favoriteCollections = next;
    favoriteDialogOpen = false;
    toast.success(t("收藏已更新"));
  }

  function selectFavoriteCollection(id: string) {
    if (favoriteCollectionId === id) return;
    favoriteCollectionId = id;
    selectedFavoriteIds = [];
    favoriteSelectionMode = false;
    favoriteEditorMode = null;
    favoriteDeleteId = null;
  }

  function toggleFavoriteSelectionMode() {
    favoriteSelectionMode = !favoriteSelectionMode;
    selectedFavoriteIds = [];
    favoriteEditorMode = null;
    favoriteDeleteId = null;
  }

  function toggleFavoriteSelected(modId: string) {
    selectedFavoriteIds = selectedFavoriteIds.includes(modId)
      ? selectedFavoriteIds.filter((id) => id !== modId)
      : [...selectedFavoriteIds, modId];
  }

  function toggleSelectAllFavorites() {
    selectedFavoriteIds = allVisibleFavoritesSelected
      ? []
      : visibleFavoriteMods.map((mod) => mod.gameScopedId);
  }

  function openFavoriteEditor(mode: "create" | "rename") {
    favoriteDeleteId = null;
    favoriteEditorMode = mode;
    favoriteEditorName = mode === "rename" ? (activeFavoriteCollection?.name ?? "") : "";
    favoriteEditorError = "";
  }

  async function submitFavoriteEditor() {
    if (favoriteActionBusy) return;
    const name = favoriteEditorName.trim();
    if (!name) {
      favoriteEditorError = t("收藏夹名称不能为空");
      return;
    }
    favoriteActionBusy = true;
    favoriteEditorError = "";
    try {
      const next =
        favoriteEditorMode === "rename" && activeFavoriteCollection
          ? await api.renameModFavoriteCollection(activeFavoriteCollection.id, name)
          : await api.createModFavoriteCollection(name);
      favoriteCollections = next;
      if (favoriteEditorMode === "create") {
        const created = next.find(
          (collection) => collection.name.toLocaleLowerCase() === name.toLocaleLowerCase()
        );
        if (created) selectFavoriteCollection(created.id);
      }
      favoriteEditorMode = null;
      toast.success(t("收藏夹已更新"));
    } catch (error) {
      favoriteEditorError = errorText(error);
    } finally {
      favoriteActionBusy = false;
    }
  }

  function askDeleteFavorite(collectionId: string) {
    favoriteEditorMode = null;
    favoriteDeleteId = collectionId;
  }

  async function confirmDeleteFavorite() {
    if (!favoriteDeleteId || favoriteActionBusy) return;
    const collectionId = favoriteDeleteId;
    favoriteActionBusy = true;
    try {
      const next = await api.deleteModFavoriteCollection(collectionId);
      favoriteCollections = next;
      if (favoriteCollectionId === collectionId) favoriteCollectionId = "";
      favoriteDeleteId = null;
      favoriteSelectionMode = false;
      selectedFavoriteIds = [];
      toast.success(t("收藏夹已删除"));
    } catch (error) {
      favoritesError = errorText(error);
    } finally {
      favoriteActionBusy = false;
    }
  }

  async function bulkRemoveFavorites() {
    if (selectedFavoriteIds.length === 0 || bulkRemoving) return;
    bulkRemoving = true;
    favoritesError = "";
    try {
      const ids = [...selectedFavoriteIds];
      const next = await api.removeModsFromFavorites(favoriteCollectionId || null, ids);
      favoriteCollections = next;
      selectedFavoriteIds = [];
      favoriteSelectionMode = false;
      toast.success(t("已移出 {0} 个 Mod", [ids.length]));
    } catch (error) {
      favoritesError = errorText(error);
    } finally {
      bulkRemoving = false;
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
    try {
      const loaded = await api.nexusGetMod(gameScopedId);
      detail = loaded;
      if (settings?.translationEnabled && settings.autoTranslateDetail) {
        void translateDetail(false);
      }
      if (!settings?.hasNexusKey) {
        filesError = t("请先在「Mod 浏览 → 设置」中填写 Nexus API Key，才能读取文件列表与前置 Mod。");
      } else {
        await loadFiles(loaded);
        if (preferredVersionUid && files.some((item) => item.versionUid === preferredVersionUid)) {
          selectedVersionUid = preferredVersionUid;
        }
        if (instanceId && !instanceDetail) await loadInstanceDetail();
        await loadDependencies();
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
  }

  async function selectVersion(uid: string) {
    if (uid === selectedVersionUid) return;
    selectedVersionUid = uid;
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

  function fileCategoryLabel(category: string): string {
    switch (category.toLowerCase()) {
      case "main":
        return t("主文件");
      case "old_version":
        return t("旧版本");
      case "archived":
        return t("已归档");
      case "optional":
        return t("可选文件");
      case "miscellaneous":
        return t("其他文件");
      default:
        return category;
    }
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

  async function handleInstanceChange(value: string) {
    instanceId = value;
    instanceDetail = null;
    instanceError = "";
    dependencies = null;
    dependenciesError = "";
    depsVersionUid = "";
    if (!value) return;
    await loadInstanceDetail();
    if (detail && selectedVersionUid) await loadDependencies();
  }

  async function loadDependencies() {
    if (!detail || !selectedVersionUid) return;
    const versionUid = selectedVersionUid;
    const ticket = ++depsTicket;
    dependenciesLoading = true;
    dependenciesError = "";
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

  function depStatusLabel(row: DepRow): string {
    if (!instanceId) return t("选择实例后检测");
    return row.imported ? t("已导入") : t("未导入");
  }

  async function openDownloadPage() {
    if (!detail) return;
    try {
      await api.nexusOpenModPage(
        detail.gameScopedId,
        selectedFile?.versionGameScopedId || detail.mainFileVersion?.gameScopedId || null
      );
    } catch (error) {
      toast.error(errorText(error), t("无法打开浏览器"));
    }
  }

  async function openModWebsite() {
    if (!detail) return;
    try {
      await api.nexusOpenModWebsite(detail.gameScopedId);
    } catch (error) {
      toast.error(errorText(error), t("无法打开浏览器"));
    }
  }

  async function openTranslationPicker(language: string) {
    if (!detail) return;
    translationPickerOpen = true;
    translationPickerLanguage = language;
    translationPickerLoading = true;
    translationPickerError = "";
    translationPickerResult = null;
    try {
      translationPickerResult = await api.nexusSearchTranslations(detail.name, language);
    } catch (error) {
      translationPickerError = errorText(error);
    } finally {
      translationPickerLoading = false;
    }
  }

  function closeTranslationPicker() {
    translationPickerOpen = false;
    translationPickerResult = null;
    translationPickerError = "";
  }

  async function openTranslationResult(mod: NexusModSummary) {
    closeTranslationPicker();
    if (detailModId) {
      detailHistory = [
        ...detailHistory,
        { gameScopedId: detailModId, summary: detailSummary, selectedVersionUid }
      ];
    }
    await openModDetail(mod.gameScopedId, mod.summary ?? "");
  }

  function modCardKeydown(mod: NexusModSummary, event: KeyboardEvent, selectable = false) {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      if (selectable) toggleFavoriteSelected(mod.gameScopedId);
      else void openMod(mod);
    }
  }

  // ---------- 生命周期 ----------
  onMount(() => {
    void loadSettings();
    void loadFilters();
    void loadFavorites();
    void search(1);
  });
</script>

<div class="page browser-page">

  {#snippet modCards(mods: NexusModSummary[], selectable = false)}
        <div class="mod-grid">
          {#each mods as mod (mod.id)}
            {@const translated = listTranslations[mod.id] ?? {}}
            <div
              class={`mod-card${selectable && selectedFavoriteIds.includes(mod.gameScopedId) ? " bulk-selected" : ""}`}
              role="button"
              tabindex="0"
              aria-pressed={selectable ? selectedFavoriteIds.includes(mod.gameScopedId) : undefined}
              onclick={(event) =>
                selectable ? toggleFavoriteSelected(mod.gameScopedId) : openCard(mod, event)}
              onkeydown={(event) => modCardKeydown(mod, event, selectable)}
            >
              {#if selectable}
                <div class="card-select-row">
                  <button
                    type="button"
                    class={`card-select${selectedFavoriteIds.includes(mod.gameScopedId) ? " active" : ""}`}
                    aria-pressed={selectedFavoriteIds.includes(mod.gameScopedId)}
                    onclick={(event) => {
                      event.stopPropagation();
                      toggleFavoriteSelected(mod.gameScopedId);
                    }}
                  >
                    <Icon name={selectedFavoriteIds.includes(mod.gameScopedId) ? "check" : "circle"} size={13} />
                    {selectedFavoriteIds.includes(mod.gameScopedId) ? t("已选择") : t("选择")}
                  </button>
                </div>
              {/if}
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
                    {#if mod.category}
                      {#if selectable}
                        <span class="tag category-tag">{nexusCategoryLabel(mod.category)}</span>
                      {:else}
                        <button
                          type="button"
                          class="tag category-tag"
                          title={t("只看分类「{0}」", [nexusCategoryLabel(mod.category)])}
                          onclick={(event) => {
                            event.stopPropagation();
                            applyCategory(mod.category);
                          }}
                        >
                          {nexusCategoryLabel(mod.category)}
                        </button>
                      {/if}
                    {/if}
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
                </div>
                {#if !selectable}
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
                    {t("查看详情")}
                  </button>
                </div>
                {/if}
              </div>
            </div>
          {/each}
        </div>
  {/snippet}
  <div class="page-head browser-head">
    <div>
      <div class="eyebrow">
        {tab === "settings"
          ? "NEXUS MODS · SETTINGS"
          : tab === "random"
            ? "NEXUS MODS · RANDOM"
            : tab === "recommend"
              ? "NEXUS MODS · AI RECOMMEND"
            : tab === "favorites"
              ? "NEXUS MODS · FAVORITES"
              : detailModId
                ? "NEXUS MODS · MOD DETAIL"
                : "NEXUS MODS · BROWSE"}
      </div>
      <h1 class="page-title">{pageTitle}</h1>
      <p class="page-subtitle">{pageSubtitle}</p>
    </div>
    <div class="browser-tabs" role="tablist" aria-label={t("Mod 浏览页面")}>
      <button
        class={`browser-tab${tab === "browse" ? " active" : ""}`}
        role="tab"
        aria-selected={tab === "browse"}
        onclick={() => switchTab("browse")}
      >
        <Icon name="search" size={15} />{t("浏览 Mod")}
      </button>
      <button
        class={`browser-tab${tab === "random" ? " active" : ""}`}
        role="tab"
        aria-selected={tab === "random"}
        onclick={() => switchTab("random")}
      >
        <Icon name="shuffle" size={15} />{t("随机 Mod")}
      </button>
      <button
        class={`browser-tab${tab === "recommend" ? " active" : ""}`}
        role="tab"
        aria-selected={tab === "recommend"}
        onclick={() => switchTab("recommend")}
      >
        <Icon name="spark" size={15} />{t("AI 推荐")}
      </button>
      <button
        class={`browser-tab${tab === "favorites" ? " active" : ""}`}
        role="tab"
        aria-selected={tab === "favorites"}
        onclick={() => switchTab("favorites")}
      >
        <Icon name="heart" size={15} />{t("已收藏")}
        {#if allFavoriteMods.length > 0}<span class="tab-count">{allFavoriteMods.length}</span>{/if}
      </button>
      <button
        class={`browser-tab${tab === "settings" ? " active" : ""}`}
        role="tab"
        aria-selected={tab === "settings"}
        onclick={() => switchTab("settings")}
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
  {:else if detailModId}
      {#if detailLoading && !detail}
        <div class="browser-status"><span class="spinner" style="width:16px;height:16px;"></span>{t("正在读取 Mod 详情…")}</div>
      {:else if detailError && !detail}
        <div class="notice-strip danger">
          <Icon name="alert" size={16} /><span>{detailError}</span>
          <button class="btn btn-sm btn-primary" onclick={() => { if (detailModId) void openModDetail(detailModId, detailSummary); }}>{t("重试")}</button>
          <button class="btn btn-sm" onclick={backToList}>{t("返回 Mod 列表")}</button>
        </div>
      {:else if detail}
        <div class="detail-top">
          <button class="btn btn-sm" onclick={() => void backFromDetail()}><Icon name="back" size={14} />{detailHistory.length > 0 ? t("返回上一页") : t("返回 Mod 列表")}</button>
        </div>

        {#if settings && !settings.hasNexusKey}
          <div class="notice-strip danger" style="margin-bottom: 12px;">
            <Icon name="alert" size={15} />
            <span>{t("请先在「Mod 浏览 → 设置」中填写 Nexus API Key，才能读取文件列表与前置 Mod。")}</span>
            <button class="btn btn-sm" onclick={() => (tab = "settings")}>{t("去填写 API Key")}</button>
          </div>
        {/if}

        <section class="panel panel-pad detail-hero">
          <div class="detail-hero-main">
            {#if detail.thumbnailUrl}
              <img class="detail-thumb" src={detail.thumbnailUrl} alt="" loading="lazy" />
            {:else}
              <div class="detail-thumb placeholder"><Icon name="package" size={26} /></div>
            {/if}
            <div class="detail-copy">
              <div class="detail-title-row">
                <div class="detail-title-text">
                  <h2>{detail.name}</h2>
                  {#if detailTranslation.name && detailTranslation.name !== detail.name}
                    <div class="translated-name">{detailTranslation.name}</div>
                  {/if}
                </div>
                <div class="detail-hero-actions">
                  <button
                    type="button"
                    class={`btn btn-sm favorite-btn${detailFavorite ? " active" : ""}`}
                    onclick={openFavoriteDialog}
                    title={detailFavorite ? t("管理收藏夹") : t("收藏这个 Mod")}
                  >
                    <Icon name="heart" size={14} filled={detailFavorite} />
                    {detailFavorite ? t("已收藏") : t("收藏")}
                  </button>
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
                  <button class="btn btn-sm" onclick={() => void openModWebsite()}>
                    <Icon name="globe" size={14} />{t("打开网址")}
                  </button>
                </div>
              </div>
              <div class="detail-meta">
                <span>{detail.author || t("未知作者")}</span>
                {#if detail.version}<span>v{detail.version}</span>{/if}
                {#if detail.category}<span class="tag category-tag">{nexusCategoryLabel(detail.category)}</span>{/if}
                <span>{t("{0} 次下载", [formatCount(detail.downloads)])}</span>
                <span>{t("{0} 个推荐", [formatCount(detail.endorsements)])}</span>
                {#if detail.adult}<span class="tag gold">{t("成人内容")}</span>{/if}
              </div>
              <div class="detail-tags">
                <span class="detail-tags-label">{t("标签")}</span>
                {#if detail.tags.length > 0}
                  {#each detail.tags as tag (tag)}
                    <span class="tag">{tag}</span>
                  {/each}
                {:else}
                  <span class="muted">{t("未标注")}</span>
                {/if}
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

        <section class="panel panel-pad language-panel">
          <div class="section-title">
            <div class="language-panel-title">
              <h3>{t("语言")}</h3>
              {#if detailLanguages.length > 0}
                <span class="tag">{t("{0} 种语言", [detailLanguages.length])}</span>
              {/if}
            </div>
          </div>
          {#if detailLanguages.length > 0}
            <div class="language-list">
              {#each detailLanguages as language (language)}
                <button
                  class="language-link"
                  type="button"
                  title={t("在启动器内搜索 {0} 翻译", [language])}
                  onclick={() => void openTranslationPicker(language)}
                >
                  <span>{language}</span>
                  <Icon name="arrowRight" size={13} />
                </button>
              {/each}
            </div>
          {:else}
            <p class="muted">{t("这个 Mod 没有标注支持语言。")}</p>
          {/if}
          <p class="hint" style="margin:9px 0 0;">
            {t("点击语言会在启动器内搜索该语言的翻译 Mod，选择结果即可查看详情。")}
          </p>
        </section>

        <div class="detail-grid">
          <div class="detail-col">
            <section class="panel panel-pad">
              <div class="section-title">
                <h3>{t("Mod 介绍")}</h3>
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
                      <span class="tag" class:success={row.imported} class:gold={!row.imported}>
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
                          <strong title={file.versionName || file.fileName}>{file.versionName || file.fileName}</strong>
                          {#if file.isPrimary}<span class="tag gold">{t("主文件")}</span>{/if}
                          {#if !file.fileActive}<span class="tag">{t("旧版文件")}</span>{/if}
                        </span>
                        <span class="file-meta">
                          {#if file.version}<span>v{file.version}</span>{/if}
                          <span>{formatBytes(file.sizeBytes)}</span>
                          {#if file.fileName && file.fileName !== (file.versionName || file.fileName)}<span>{file.fileName}</span>{/if}
                          {#if file.category}<span>{fileCategoryLabel(file.category)}</span>{/if}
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
              <div class="section-title"><h3>{t("下载与检测")}</h3></div>
              <div class="form-row">
                <label class="field-label" for="browser-instance">{t("选择实例")}</label>
                <Select
                  id="browser-instance"
                  variant="input"
                  ariaLabel={t("选择实例")}
                  value={instanceId}
                  onValueChange={(next) => void handleInstanceChange(next)}
                  options={instanceOptions}
                />
              </div>

              {#if instanceId}
                {#if instanceLoading}
                  <div class="browser-status"><span class="spinner" style="width:14px;height:14px;"></span>{t("正在读取实例 Mod 列表…")}</div>
                {:else if instanceError}
                  <div class="notice-strip danger"><Icon name="alert" size={15} /><span>{instanceError}</span></div>
                {:else}
                  <div class="detect-list">
                    <div class="detect-row">
                      <span>{t("当前 Mod")}</span>
                      <span class="tag" class:success={mainExisting} class:gold={!mainExisting}>
                        {!selectedFile ? t("先选择文件") : mainExisting ? t("已导入") : t("未导入")}
                      </span>
                    </div>
                    {#if dependenciesLoading}
                      <div class="browser-status"><span class="spinner" style="width:14px;height:14px;"></span>{t("正在解析前置 Mod…")}</div>
                    {:else if dependenciesError}
                      <div class="notice-strip danger">
                        <Icon name="alert" size={15} /><span>{dependenciesError}</span>
                        <button class="btn btn-sm" onclick={() => void loadDependencies()}>{t("重试")}</button>
                      </div>
                    {:else if depRows.length > 0}
                      <div class="detect-row">
                        <span>{t("前置 Mod")}</span>
                        <span class="tag" class:success={importedDepCount === depRows.length} class:gold={importedDepCount < depRows.length}>
                          {t("已导入 {0} / {1}", [importedDepCount, depRows.length])}
                        </span>
                      </div>
                      <div class="detect-deps">
                        {#each depRows as row (row.group.id)}
                          <div class="detect-dep-row">
                            <button
                              type="button"
                              class="prereq-name prereq-name-link"
                              onclick={() => void openPrereqDetail(row.candidate)}
                            >
                              {row.candidate.modName}
                            </button>
                            <span class="tag" class:success={row.imported} class:gold={!row.imported}>
                              {row.imported ? t("已导入") : t("未导入")}
                            </span>
                          </div>
                        {/each}
                      </div>
                    {:else if dependencies}
                      <p class="muted" style="font-size:11.5px;">{t("Nexus 没有为这个文件声明前置 Mod。")}</p>
                    {/if}
                  </div>
                {/if}
              {:else}
                <p class="hint">{t("选择实例后会自动检测当前 Mod 与 Nexus 声明的前置是否已导入；不选择实例也可以直接前往下载。")}</p>
              {/if}

              <div class="download-bar">
                <div class="download-summary">
                  {#if selectedFile}
                    <strong>{selectedFile.fileName || selectedFile.versionName}</strong>
                    <span class="muted">
                      {selectedFile.version ? `v${selectedFile.version} · ` : ""}{formatBytes(selectedFile.sizeBytes)}
                    </span>
                  {/if}
                </div>
                <button class="btn btn-primary" onclick={() => void openDownloadPage()}>
                  <Icon name="globe" size={15} />
                  {t("前往下载")}
                </button>
              </div>
              <p class="hint" style="margin:10px 0 0;">
                {t("会在浏览器打开所选文件的 Nexus 下载页面；下载后可在实例的「Mod」页导入。")}
              </p>
            </section>
          </div>
        </div>
      {/if}
  {:else if tab === "random"}
    <section class="panel panel-pad random-panel">
      <div class="random-copy">
        <div class="section-title">
          <h3>{t("随机探索")}</h3>
          <span class="tag">{t("每批 12 个")}</span>
        </div>
        <p class="random-hint">{t("从全部 Skyrim SE Mod 中随机抽取 12 个。点开卡片查看详情，或者点「换一批」再抽 12 个。")}</p>
      </div>
      <button class="btn btn-primary" type="button" onclick={() => void loadRandom()} disabled={randomLoading}>
        {#if randomLoading}
          <span class="spinner" style="width:13px;height:13px;"></span>
        {:else}
          <Icon name="shuffle" size={15} />
        {/if}
        {t("换一批")}
      </button>
    </section>

    {#if randomError}
      <div class="notice-strip danger" style="margin-top:12px;">
        <Icon name="alert" size={16} /><span>{randomError}</span>
        <button class="btn btn-sm" onclick={() => void loadRandom()}>{t("重试")}</button>
      </div>
    {:else if randomLoading && !randomResults}
      <div class="browser-status"><span class="spinner" style="width:16px;height:16px;"></span>{t("正在随机挑选 Mod…")}</div>
    {:else if randomResults && randomResults.mods.length === 0}
      <div class="empty-browser">
        <div class="empty-icon"><Icon name="shuffle" size={24} /></div>
        <h3>{t("没有随机到 Mod")}</h3>
        <p>{t("再点一次「换一批」试试。")}</p>
      </div>
    {:else if randomResults}
      <div class="results-head">
        <span class="muted">{t("本批随机 {0} 个 Mod", [randomResults.mods.length])}</span>
      </div>
      {@render modCards(randomResults.mods)}
    {/if}
  {:else if tab === "recommend"}
    <section class="panel panel-pad recommend-panel">
      <div class="section-title">
        <h3>{t("AI Mod 推荐")}</h3>
        <span class="tag"><Icon name="spark" size={12} />{t("基于已装 Mod 分析")}</span>
      </div>
      <p class="hint recommend-hint">
        {t("AI 会先读取所选实例的 Mod 列表与插件，分析你的偏好，再通过工具搜索真实的 Nexus Mods 候选并给出推荐理由；不会推荐已安装的 Mod。")}
      </p>
      <div class="recommend-form">
        <div class="recommend-field">
          <span class="field-label">{t("分析实例")}</span>
          <Select
            variant="input"
            ariaLabel={t("分析实例")}
            bind:value={instanceId}
            options={recommendInstanceOptions}
          />
        </div>
        <div class="recommend-field">
          <span class="field-label">{t("推荐模型")}</span>
          {#if recommendModelOptions.length > 0}
            <Select
              variant="input"
              ariaLabel={t("推荐模型")}
              bind:value={recommendModel}
              options={recommendModelOptions}
            />
          {:else}
            <div class="recommend-model-empty">
              <span class="hint">
                {aiSettingsLoading ? t("正在读取 AI 模型…") : t("还没有可用的 AI 模型。")}
              </span>
              <button
                class="btn btn-sm"
                type="button"
                onclick={() => aiAssistant.openDrawer("settings")}
              >
                <Icon name="spark" size={13} />{t("配置 AI 模型")}
              </button>
            </div>
          {/if}
        </div>
      </div>
      <div class="form-row recommend-request">
        <label class="field-label" for="recommend-request">{t("补充需求（可选）")}</label>
        <textarea
          id="recommend-request"
          class="input recommend-textarea"
          rows="2"
          placeholder={t("例如：想找画质提升、战斗手感或 UI 类 Mod；留空则完全由 AI 根据已装 Mod 自动判断。")}
          bind:value={recommendRequest}
          disabled={recommendLoading}
        ></textarea>
      </div>
      <div class="recommend-actions">
        <button
          class="btn btn-primary"
          type="button"
          onclick={() => void generateRecommendations()}
          disabled={recommendLoading}
        >
          {#if recommendLoading}
            <span class="spinner" style="width:14px;height:14px;"></span>
          {:else}
            <Icon name="spark" size={15} />
          {/if}
          {recommendLoading ? t("正在分析并搜索…") : t("生成推荐")}
        </button>
        {#if recommendResult}
          <span class="muted recommend-meta">
            {t("模型：{0}", [recommendResult.model.split("::").pop() ?? recommendResult.model])}
          </span>
        {/if}
      </div>

      {#if recommendError}
        <div class="notice-strip danger" style="margin-top:12px;">
          <Icon name="alert" size={16} /><span>{recommendError}</span>
          <button class="btn btn-sm" onclick={() => void generateRecommendations()}>{t("重试")}</button>
        </div>
      {:else if recommendLoading && !recommendResult}
        <div class="browser-status">
          <span class="spinner" style="width:16px;height:16px;"></span>
          {t("AI 正在分析已装 Mod 并搜索 Nexus Mods，这一步可能需要几十秒…")}
        </div>
      {:else if recommendResult}
        {#if recommendResult.profile || recommendResult.summary}
          <div class="recommend-analysis">
            {#if recommendResult.profile}
              <div class="recommend-analysis-block">
                <strong><Icon name="spark" size={13} />{t("偏好分析")}</strong>
                <p>{recommendResult.profile}</p>
              </div>
            {/if}
            {#if recommendResult.summary}
              <div class="recommend-analysis-block">
                <strong><Icon name="check" size={13} />{t("推荐思路")}</strong>
                <p>{recommendResult.summary}</p>
              </div>
            {/if}
          </div>
        {/if}
        {#if recommendResult.items.length === 0}
          <div class="empty-browser">
            <div class="empty-icon"><Icon name="spark" size={24} /></div>
            <h3>{t("这次没有拿到有效的推荐")}</h3>
            <p>{t("可以换一个模型或补充具体需求后重试。")}</p>
          </div>
        {:else}
          <div class="recommend-results-head">
            <span class="muted">{t("为你推荐 {0} 个 Mod", [recommendResult.items.length])}</span>
          </div>
          <div class="mod-grid recommend-grid">
            {#each recommendResult.items as item (item.mod.id)}
              <div class="mod-card recommend-card">
                <div class="mod-card-top">
                  {#if item.mod.thumbnailUrl}
                    <img class="mod-thumb" src={item.mod.thumbnailUrl} alt="" loading="lazy" />
                  {:else}
                    <div class="mod-thumb placeholder"><Icon name="package" size={22} /></div>
                  {/if}
                  <div class="mod-card-copy">
                    <div class="mod-title" title={item.mod.name}>{item.mod.name}</div>
                    <div class="mod-card-meta">
                      <span>{item.mod.author || t("未知作者")}</span>
                      {#if item.mod.version}<span>v{item.mod.version}</span>{/if}
                      {#if item.mod.category}
                        <span class="tag category-tag">{nexusCategoryLabel(item.mod.category)}</span>
                      {/if}
                    </div>
                  </div>
                </div>
                <p class="mod-summary">{item.mod.summary || t("暂无简介")}</p>
                <div class="recommend-reason">
                  <strong>{t("推荐理由")}</strong>
                  <p>{item.reason}</p>
                </div>
                <div class="mod-card-foot">
                  <div class="mod-stats">
                    <span><Icon name="download" size={12} />{formatCount(item.mod.downloads)}</span>
                    <span><Icon name="spark" size={12} />{formatCount(item.mod.endorsements)}</span>
                    {#if item.mod.adult}<span class="tag gold">{t("成人内容")}</span>{/if}
                  </div>
                  <div class="mod-card-actions">
                    <button class="btn btn-sm btn-primary" onclick={() => void openMod(item.mod)}>
                      {t("查看详情")}
                    </button>
                  </div>
                </div>
              </div>
            {/each}
          </div>
        {/if}
      {:else}
        <div class="empty-browser recommend-empty">
          <div class="empty-icon"><Icon name="spark" size={24} /></div>
          <h3>{t("让 AI 帮你挑下一批 Mod")}</h3>
          <p>
            {t("选择一个实例，AI 会读取其中已装的 Mod 与插件来分析你的偏好，再搜索真实的 Nexus Mods 给出推荐与理由。")}
          </p>
        </div>
      {/if}
    </section>
  {:else if tab === "favorites"}
    <section class="panel panel-pad favorites-panel">
      <div class="section-title favorites-title">
        <div class="favorites-heading">
          <h3>{t("我的收藏夹")}</h3>
          <span class="tag">{t("{0} 个收藏夹 · {1} 个 Mod", [favoriteCollections.length, allFavoriteMods.length])}</span>
        </div>
        <div class="favorite-tools">
          <button class="btn btn-sm" type="button" onclick={() => openFavoriteEditor("create")} disabled={favoriteActionBusy}>
            <Icon name="plus" size={14} />{t("新建收藏夹")}
          </button>
          {#if activeFavoriteCollection}
            <button class="btn btn-sm" type="button" onclick={() => openFavoriteEditor("rename")} disabled={favoriteActionBusy}>
              <Icon name="edit" size={14} />{t("重命名")}
            </button>
            <button class="btn btn-sm btn-danger" type="button" onclick={() => askDeleteFavorite(activeFavoriteCollection.id)} disabled={favoriteActionBusy}>
              <Icon name="trash" size={14} />{t("删除收藏夹")}
            </button>
          {/if}
          <button
            class={`btn btn-sm${favoriteSelectionMode ? " btn-primary" : ""}`}
            type="button"
            onclick={toggleFavoriteSelectionMode}
            disabled={visibleFavoriteMods.length === 0 || bulkRemoving}
          >
            <Icon name="check" size={14} />{favoriteSelectionMode ? t("退出批量管理") : t("批量管理")}
          </button>
        </div>
      </div>
      {#if favoriteCollections.length > 0}
        <div class="favorite-chips">
          <button
            type="button"
            class={`favorite-chip${favoriteCollectionId === "" ? " active" : ""}`}
            onclick={() => selectFavoriteCollection("")}
          >
            <Icon name="heart" size={13} />{t("全部收藏")}<span>{allFavoriteMods.length}</span>
          </button>
          {#each favoriteCollections as collection (collection.id)}
            <button
              type="button"
              class={`favorite-chip${favoriteCollectionId === collection.id ? " active" : ""}`}
              onclick={() => selectFavoriteCollection(collection.id)}
            >
              <Icon name="folder" size={13} />{collection.name}<span>{collection.mods.length}</span>
            </button>
          {/each}
        </div>
      {/if}
      {#if favoriteEditorMode}
        <form
          class="favorite-editor"
          onsubmit={(event) => {
            event.preventDefault();
            void submitFavoriteEditor();
          }}
        >
          <input
            class="input"
            type="text"
            maxlength="40"
            aria-label={favoriteEditorMode === "create" ? t("新建收藏夹") : t("重命名")}
            placeholder={favoriteEditorMode === "create" ? t("新收藏夹名称…") : t("收藏夹名称…")}
            bind:value={favoriteEditorName}
          />
          <button class="btn btn-sm btn-primary" type="submit" disabled={favoriteActionBusy || !favoriteEditorName.trim()}>
            {#if favoriteActionBusy}<span class="spinner" style="width:12px;height:12px;"></span>{/if}
            {favoriteEditorMode === "create" ? t("新建收藏夹") : t("保存名称")}
          </button>
          <button class="btn btn-sm" type="button" onclick={() => (favoriteEditorMode = null)} disabled={favoriteActionBusy}>
            {t("取消")}
          </button>
          {#if favoriteEditorError}<span class="favorite-editor-error">{favoriteEditorError}</span>{/if}
        </form>
      {/if}
      {#if favoriteDeleteTarget}
        <div class="favorite-delete-confirm">
          <span>{t("确定删除收藏夹「{0}」？只会移除收藏记录，不会删除 Mod 文件。", [favoriteDeleteTarget.name])}</span>
          <div class="favorite-delete-actions">
            <button class="btn btn-sm btn-danger" type="button" onclick={() => void confirmDeleteFavorite()} disabled={favoriteActionBusy}>
              {#if favoriteActionBusy}<span class="spinner" style="width:12px;height:12px;"></span>{/if}
              {t("确认删除")}
            </button>
            <button class="btn btn-sm" type="button" onclick={() => (favoriteDeleteId = null)} disabled={favoriteActionBusy}>
              {t("取消")}
            </button>
          </div>
        </div>
      {/if}
    </section>

    {#if favoriteSelectionMode && visibleFavoriteMods.length > 0}
      <div class="panel bulk-bar">
        <div class="bulk-copy">
          <strong>{t("已选 {0} 个 Mod", [selectedFavoriteIds.length])}</strong>
          <span class="muted">{favoriteCollectionId ? t("从当前收藏夹移出") : t("从全部收藏夹移出")}</span>
        </div>
        <div class="bulk-actions">
          <button class="btn btn-sm" type="button" onclick={toggleSelectAllFavorites}>
            {allVisibleFavoritesSelected ? t("取消全选") : t("全选")}
          </button>
          <button
            class="btn btn-sm btn-danger"
            type="button"
            onclick={() => void bulkRemoveFavorites()}
            disabled={selectedFavoriteIds.length === 0 || bulkRemoving}
          >
            {#if bulkRemoving}
              <span class="spinner" style="width:12px;height:12px;"></span>
            {:else}
              <Icon name="trash" size={14} />
            {/if}
            {t("移出收藏夹")}
          </button>
        </div>
      </div>
    {/if}

    {#if favoritesError}
      <div class="notice-strip danger" style="margin-top:12px;">
        <Icon name="alert" size={16} /><span>{favoritesError}</span>
        <button class="btn btn-sm" onclick={() => void loadFavorites()}>{t("重试")}</button>
      </div>
    {:else if favoritesLoading && favoriteCollections.length === 0}
      <div class="browser-status"><span class="spinner" style="width:16px;height:16px;"></span>{t("正在读取收藏夹…")}</div>
    {:else if favoriteCollections.length === 0}
      <div class="empty-browser">
        <div class="empty-icon"><Icon name="heart" size={24} /></div>
        <h3>{t("还没有收藏夹")}</h3>
        <p>{t("打开任意 Mod 详情页，点击翻译按钮左边的「收藏」，即可选择或新建收藏夹。")}</p>
      </div>
    {:else if visibleFavoriteMods.length === 0}
      <div class="empty-browser">
        <div class="empty-icon"><Icon name="folder" size={24} /></div>
        <h3>{t("这个收藏夹还是空的")}</h3>
        <p>{t("在 Mod 详情页点击「收藏」把这个 Mod 放进来。")}</p>
      </div>
    {:else}
      <div class="results-head">
        <span class="muted">{t("共 {0} 个收藏 Mod", [visibleFavoriteMods.length])}</span>
      </div>
      {@render modCards(visibleFavoriteMods, favoriteSelectionMode)}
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
          <div class="inline-field">
            <span>{t("排序")}</span>
            <Select
              variant="mini"
              ariaLabel={t("排序")}
              bind:value={sort}
              onValueChange={() => void search(1)}
              options={sortOptions}
            />
          </div>
          <div class="inline-field">
            <span>{t("分类")}</span>
            <MultiSelectFilter
              label={t("分类")}
              options={categoryOptions}
              selected={categoryFilters}
              onChange={setCategoryFilters}
            />
          </div>
          <div class="inline-field">
            <span>{t("标签")}</span>
            <MultiSelectFilter
              label={t("标签")}
              options={tagOptions}
              selected={tagFilters}
              onChange={setTagFilters}
            />
          </div>
          <div class="inline-field">
            <span>{t("语言")}</span>
            <MultiSelectFilter
              label={t("语言")}
              options={languageOptions}
              selected={languageFilters}
              onChange={setLanguageFilters}
            />
          </div>
          <label class="inline-check">
            <input
              type="checkbox"
              bind:checked={includeAdult}
              onchange={() => {
                void loadFilters();
                void search(1);
              }}
            />
            {t("包含成人内容")}
          </label>
          {#if settings && !settings.hasNexusKey}
            <span class="key-hint">
              <Icon name="info" size={13} />{t("未填写 Nexus API Key：可以搜索和看详情，但读取文件与前置检测前需要先到设置里填写。")}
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
            {#if categoryFilters.length}
              {" · "}{t("分类：{0}", [categoryFilters.map(nexusCategoryLabel).join(", ")])}
            {/if}
            {#if tagFilters.length}
              {" · "}{t("标签：{0}", [tagFilters.join(", ")])}
            {/if}
            {#if languageFilters.length}
              {" · "}{t("语言：{0}", [languageFilters.join(", ")])}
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
      {:else if results && visibleMods.length === 0}
        <div class="empty-browser">
          <div class="empty-icon"><Icon name="search" size={24} /></div>
          <h3>{t("没有找到匹配的 Mod")}</h3>
          <p>{categoryFilters.length || tagFilters.length || languageFilters.length ? t("试试其他分类、标签或语言，或换一个名称关键词。") : t("换一个名称关键词，或清空搜索框浏览推荐 Mod。")}</p>
        </div>
      {:else if results}
        {@render modCards(visibleMods)}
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
</div>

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

<Modal
  open={translationPickerOpen}
  title={t("翻译 Mod")}
  subtitle={`${detail?.name ?? ""} · ${translationPickerLanguage}`}
  width="760px"
  onClose={closeTranslationPicker}
>
  {#if translationPickerLoading}
    <div class="browser-status"><span class="spinner" style="width:14px;height:14px;"></span>{t("正在搜索翻译 Mod…")}</div>
  {:else if translationPickerError}
    <div class="notice-strip danger"><Icon name="alert" size={15} /><span>{translationPickerError}</span></div>
  {:else if translationPickerResult && translationPickerResult.mods.length > 0}
    <p class="hint" style="margin:0 0 10px;">{t("Nexus 没有原 Mod 与翻译 Mod 的直接关联，下列是相近的翻译 Mod，请确认后点击查看详情。")}</p>
    <div class="translation-results">
      {#each translationPickerResult.mods as mod (mod.id)}
        <button type="button" class="translation-result" onclick={() => void openTranslationResult(mod)}>
          {#if mod.thumbnailUrl}<img src={mod.thumbnailUrl} alt="" loading="lazy" />{/if}
          <span class="translation-result-copy">
            <strong>{mod.name}</strong>
            <span class="muted">{mod.author}{#if mod.version} · v{mod.version}{/if} · {t("{0} 次下载", [formatCount(mod.downloads)])}</span>
          </span>
          <Icon name="chevronRight" size={16} />
        </button>
      {/each}
    </div>
  {:else}
    <p class="muted">{t("没有找到该语言的翻译 Mod。")}</p>
  {/if}
</Modal>

<FavoritePickerModal
  open={favoriteDialogOpen}
  mod={favoriteDialogMod}
  collections={favoriteCollections}
  onClose={() => (favoriteDialogOpen = false)}
  onCollections={handleFavoriteCollections}
  onSaved={handleFavoritesSaved}
/>

<style>
  .browser-page {
    padding-bottom: 40px;
  }

  .browser-head {
    align-items: flex-start;
    flex-wrap: wrap;
  }

  .browser-tabs {
    display: inline-flex;
    flex-wrap: wrap;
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
    cursor: pointer;
    transition:
      background 0.16s ease,
      color 0.16s ease;
  }

  .browser-tab:hover {
    background: var(--surface-soft);
    color: var(--text);
  }

  .browser-tab.active {
    background: var(--gold);
    color: var(--on-accent);
    font-weight: 650;
    box-shadow: 0 2px 9px rgba(var(--gold-rgb), 0.3);
  }

  .tab-count {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 16px;
    height: 16px;
    padding: 0 4px;
    border-radius: 99px;
    background: rgba(0, 0, 0, 0.12);
    font-size: 9.5px;
    font-weight: 650;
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

  .random-panel {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 18px;
    margin-bottom: 12px;
  }

  .random-copy {
    min-width: 0;
  }

  .random-copy .section-title {
    justify-content: flex-start;
    margin-bottom: 5px;
  }

  .random-hint {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.5;
  }

  .favorites-panel {
    margin-bottom: 12px;
  }

  .favorites-title {
    align-items: flex-start;
    flex-wrap: wrap;
  }

  .favorites-heading {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }

  .favorite-tools {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .favorite-editor {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin-top: 12px;
    padding-top: 12px;
    border-top: 1px solid var(--border);
  }

  .favorite-editor .input {
    flex: 0 1 260px;
    min-width: 180px;
  }

  .favorite-editor-error {
    color: var(--danger);
    font-size: 11.5px;
  }

  .favorite-delete-confirm {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px;
    margin-top: 12px;
    padding: 10px 12px;
    border: 1px solid var(--danger);
    border-radius: 10px;
    background: var(--danger-soft);
    color: var(--text);
    font-size: 12px;
  }

  .favorite-delete-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .favorite-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 7px;
  }

  .favorite-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 5px 10px;
    border: 1px solid var(--border);
    border-radius: 99px;
    background: var(--surface-soft);
    color: var(--muted);
    font-size: 11.5px;
    cursor: pointer;
  }

  .favorite-chip:hover {
    border-color: var(--border-strong);
    color: var(--text);
  }

  .favorite-chip span {
    color: var(--muted-2);
    font-size: 10px;
  }

  .favorite-chip.active {
    border-color: var(--gold);
    background: var(--gold);
    color: var(--on-accent);
    font-weight: 600;
  }

  .favorite-chip.active span {
    color: inherit;
    opacity: 0.78;
  }

  .bulk-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 12px;
    margin-bottom: 12px;
    padding: 10px 14px;
  }

  .bulk-copy {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    font-size: 12px;
  }

  .bulk-copy strong {
    color: var(--text);
    font-weight: 600;
  }

  .bulk-actions {
    display: flex;
    align-items: center;
    gap: 6px;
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

  .mod-card.bulk-selected {
    border-color: var(--gold);
    background: rgba(var(--accent-rgb), 0.09);
    box-shadow: 0 0 0 1px rgba(var(--accent-rgb), 0.25);
  }

  .card-select-row {
    display: flex;
    justify-content: flex-end;
    margin: -2px -2px -3px;
  }

  .card-select {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 3px 8px;
    border: 1px solid var(--border);
    border-radius: 99px;
    background: var(--surface-soft);
    color: var(--muted);
    font-size: 10.5px;
    cursor: pointer;
  }

  .card-select:hover {
    border-color: var(--border-strong);
    color: var(--text);
  }

  .card-select.active {
    border-color: var(--gold);
    background: var(--gold);
    color: var(--on-accent);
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
    flex: 1 1 auto;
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
    flex: 1 1 auto;
  }

  .detail-title-row {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 12px;
  }

  .detail-title-text {
    flex: 1 1 auto;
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

  .detail-tags {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px 6px;
    margin-top: 8px;
    font-size: 11px;
  }

  .detail-tags-label {
    margin-right: 2px;
    color: var(--muted-2);
  }

  .favorite-btn.active {
    border-color: rgba(var(--accent-rgb), 0.46);
    background: rgba(var(--accent-rgb), 0.12);
    color: var(--accent-strong);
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

  .language-panel {
    margin-bottom: 12px;
  }

  .language-panel-title {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }

  .language-list {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .language-link {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 10px;
    border: 1px solid rgba(var(--accent-rgb), 0.28);
    border-radius: 99px;
    background: rgba(var(--accent-rgb), 0.08);
    color: var(--accent-strong);
    font-size: 11.5px;
    cursor: pointer;
    transition:
      border-color 0.16s ease,
      background 0.16s ease,
      color 0.16s ease;
  }

  .language-link:hover {
    border-color: var(--gold);
    background: var(--gold);
    color: var(--on-accent);
  }

  .translation-results {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 480px;
    overflow-y: auto;
  }

  .translation-result {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 10px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface-soft);
    color: var(--text);
    text-align: left;
    cursor: pointer;
  }

  .translation-result:hover {
    border-color: var(--accent);
  }

  .translation-result img {
    width: 44px;
    height: 44px;
    flex: 0 0 auto;
    border-radius: 8px;
    object-fit: cover;
  }

  .translation-result-copy {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .translation-result-copy strong {
    font-size: 12.5px;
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

  .prereq-preview {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-bottom: 10px;
    padding: 9px 10px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface-soft);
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

  .category-tag {
    cursor: pointer;
    color: var(--accent-strong);
  }

  .category-tag:hover {
    border-color: rgba(var(--accent-rgb), 0.45);
  }

  .detect-list {
    display: flex;
    flex-direction: column;
    gap: 7px;
    margin-bottom: 10px;
    padding: 9px 10px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface-soft);
  }

  .detect-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 11.5px;
  }

  .detect-deps {
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding-top: 5px;
    border-top: 1px dashed var(--border);
  }

  .detect-dep-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 11.5px;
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

  .recommend-panel {
    display: flex;
    flex-direction: column;
  }

  .recommend-hint {
    margin: 0 0 14px;
  }

  .recommend-form {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
  }

  .recommend-field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .recommend-field .field-label {
    margin-bottom: 0;
  }

  .recommend-model-empty {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-height: 42px;
    padding: 0 4px;
  }

  .recommend-request {
    margin: 12px 0 0;
  }

  .recommend-textarea {
    min-height: 70px;
    padding: 10px 12px;
    resize: vertical;
    font-size: 12.5px;
    line-height: 1.55;
  }

  .recommend-actions {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-top: 12px;
  }

  .recommend-meta {
    font-size: 11px;
  }

  .recommend-analysis {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
    margin-top: 16px;
  }

  .recommend-analysis-block {
    padding: 12px 14px;
    border: 1px solid var(--border);
    border-radius: 12px;
    background: var(--surface-soft);
  }

  .recommend-analysis-block strong {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--text);
    font-size: 12px;
    font-weight: 620;
  }

  .recommend-analysis-block p {
    margin: 6px 0 0;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.65;
    white-space: pre-wrap;
  }

  .recommend-results-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin: 16px 0 10px;
    font-size: 11.5px;
  }

  .recommend-reason {
    margin: 2px 0 8px;
    padding: 9px 11px;
    border: 1px solid rgba(var(--accent-rgb), 0.26);
    border-radius: 10px;
    background: rgba(var(--accent-rgb), 0.07);
  }

  .recommend-reason strong {
    display: block;
    margin-bottom: 3px;
    color: var(--accent);
    font-size: 10.5px;
    font-weight: 650;
    letter-spacing: 0.04em;
  }

  .recommend-reason p {
    margin: 0;
    color: var(--text);
    font-size: 12px;
    line-height: 1.6;
  }

  .recommend-empty {
    margin-top: 8px;
  }

  @media (max-width: 760px) {
    .recommend-form,
    .recommend-analysis {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
