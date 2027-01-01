<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import type {
    AiConversation,
    AiConversationSummary,
    AiModelInfo,
    AiProviderView,
    AiSettingsView
  } from "../types";
  import { api, errorText } from "../api";
  import { aiAssistant } from "../ai.svelte";
  import { t } from "../i18n.svelte";
  import { relativeTime } from "../format";
  import { renderMarkdown } from "../markdown";
  import { toast } from "../toast.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";
  import Select from "./Select.svelte";

  let { active }: { active: boolean } = $props();

  type PendingImage = { id: string; mediaType: string; data: string };

  let settings = $state<AiSettingsView | null>(null);
  let settingsLoading = $state(true);
  let settingsError = $state("");

  let conversations = $state<AiConversationSummary[]>([]);
  let conversation = $state<AiConversation | null>(null);

  let sending = $state(false);
  let pendingText = $state("");
  let pendingImages = $state<PendingImage[]>([]);
  let attachments = $state<PendingImage[]>([]);
  let previewImage = $state<string | null>(null);
  let streamingContent = $state("");
  let streamingReasoning = $state("");
  let streamingTools = $state<string[]>([]);
  let chatError = $state("");
  let lastPrefillTick = 0;
  let pendingFocus = false;
  let messagesEl: HTMLDivElement | undefined = $state();
  let inputEl: HTMLTextAreaElement | undefined = $state();
  let quickEl: HTMLDivElement | undefined = $state();

  // ---------- 供应商编辑 ----------
  let formOpen = $state(false);
  let formId = $state<string | null>(null);
  let formProviderId = $state("");
  let formName = $state("");
  let formProtocol = $state("openai");
  let formBaseUrl = $state("");
  let formKey = $state("");
  let formModels = $state<AiModelInfo[]>([]);
  let formError = $state("");
  let savingProvider = $state(false);
  let deletingProviderId = $state<string | null>(null);
  let deleteTarget = $state<AiProviderView | null>(null);
  let deleteBusy = $state(false);

  // ---------- 获取可用模型 ----------
  let fetchedModels = $state<AiModelInfo[]>([]);
  let selectedFetched = $state<Record<string, boolean>>({});
  let fetchingModels = $state(false);
  let fetchError = $state("");
  let showFetched = $state(false);
  let modelSearch = $state("");
  const refreshedProviders = new Set<string>();

  const protocolOptions = [
    { value: "openai", label: "OpenAI Chat Completions" },
    { value: "anthropic", label: "Anthropic Messages" },
    { value: "gemini", label: "Google Gemini" }
  ];

  function effortLabel(level: string): string {
    switch (level) {
      case "none":
        return t("关闭");
      case "minimal":
        return t("最低");
      case "low":
        return t("低");
      case "medium":
        return t("中");
      case "high":
        return t("高");
      case "xhigh":
        return t("超高");
      case "max":
        return t("最高");
      default:
        return level;
    }
  }

  const allModels = $derived.by(() => {
    const list: Array<{ value: string; label: string }> = [];
    for (const provider of settings?.providers ?? []) {
      for (const model of provider.models) {
        list.push({
          value: `${provider.id}::${model.id}`,
          label: `${model.name || model.id} · ${provider.name}`
        });
      }
    }
    return list;
  });

  const activeModelOptions = $derived([
    { value: "", label: t("选择模型") },
    ...allModels
  ]);

  const activeModelInfo = $derived.by(() => {
    const reference = settings?.activeModel;
    if (!reference) return null;
    for (const provider of settings?.providers ?? []) {
      for (const model of provider.models) {
        if (`${provider.id}::${model.id}` === reference) return { provider, model };
      }
    }
    return null;
  });

  const reasoningLevels = $derived.by(() => {
    const declared = activeModelInfo?.model.reasoningEfforts ?? [];
    return declared.length > 0 ? declared : ["low", "medium", "high"];
  });

  const hasDeclaredReasoning = $derived((activeModelInfo?.model.reasoningEfforts?.length ?? 0) > 0);

  const thinkingOptions = $derived([
    { value: "auto", label: t("自动") },
    ...reasoningLevels.map((level) => ({ value: level, label: effortLabel(level) }))
  ]);

  const lastUsage = $derived.by(() => {
    const messages = conversation?.messages ?? [];
    for (let index = messages.length - 1; index >= 0; index -= 1) {
      const message = messages[index];
      if (message?.role === "assistant" && message.usage) return message.usage;
    }
    return null;
  });

  const contextLength = $derived(activeModelInfo?.model.contextLength ?? null);
  const contextPercent = $derived(
    lastUsage && contextLength ? Math.min(100, (lastUsage.promptTokens / contextLength) * 100) : null
  );
  const cacheRate = $derived(
    lastUsage && lastUsage.promptTokens > 0
      ? (lastUsage.cachedTokens / lastUsage.promptTokens) * 100
      : null
  );

  const thinkingEffort = $derived(settings?.thinkingEffort ?? "auto");
  const effectiveThinkingEffort = $derived(
    thinkingOptions.some((option) => option.value === thinkingEffort) ? thinkingEffort : "auto"
  );

  const contextTooltip = $derived.by(() => {
    if (!lastUsage) return t("发送一条消息后显示上下文占用");
    if (!contextLength) {
      return t("本次请求输入 {0} tokens；模型未提供上下文长度", [lastUsage.promptTokens.toLocaleString()]);
    }
    const percent = ((lastUsage.promptTokens / contextLength) * 100).toFixed(1);
    const remaining = Math.max(0, contextLength - lastUsage.promptTokens);
    return t("上下文占用：{0} / {1} tokens（{2}%）\n剩余可用：{3} tokens\n按最近一次请求的输入 Token 计算", [
      lastUsage.promptTokens.toLocaleString(),
      contextLength.toLocaleString(),
      percent,
      remaining.toLocaleString()
    ]);
  });

  const tokenTooltip = $derived.by(() => {
    if (!lastUsage) return t("发送一条消息后显示 Token 用量");
    return t("输入（提示）：{0} tokens\n输出（回复）：{1} tokens\n总计：{2} tokens\n其中缓存命中：{3} tokens", [
      lastUsage.promptTokens.toLocaleString(),
      lastUsage.completionTokens.toLocaleString(),
      lastUsage.totalTokens.toLocaleString(),
      lastUsage.cachedTokens.toLocaleString()
    ]);
  });

  const cacheTooltip = $derived.by(() => {
    if (!lastUsage || lastUsage.promptTokens <= 0) return t("发送一条消息后显示缓存命中率");
    return t("缓存命中率：{0}%\n命中缓存：{1} tokens\n输入 Token：{2} tokens\n命中缓存可减少重复计费与等待", [
      (cacheRate ?? 0).toFixed(1),
      lastUsage.cachedTokens.toLocaleString(),
      lastUsage.promptTokens.toLocaleString()
    ]);
  });

  const suggestions = $derived([
    t("帮我总结一下当前所有实例的 Mod 与存档情况"),
    t("看看我的游玩统计，并给我一些建议"),
    t("检查最近一次启动日志有没有错误"),
    t("帮我给最新的实例开启自动存档备份")
  ]);

  const filteredFetched = $derived.by(() => {
    const keyword = modelSearch.trim().toLowerCase();
    if (!keyword) return fetchedModels;
    return fetchedModels.filter(
      (model) => model.id.toLowerCase().includes(keyword) || model.name.toLowerCase().includes(keyword)
    );
  });

  const selectedFetchedCount = $derived(
    fetchedModels.filter((model) => selectedFetched[model.id]).length
  );

  onMount(() => {
    void loadSettings();
    void loadConversations();
  });

  function formatTokenCount(value: number): string {
    if (!Number.isFinite(value) || value <= 0) return "0";
    if (value >= 1_000_000) {
      return `${(value / 1_000_000).toFixed(value % 1_000_000 === 0 ? 0 : 1)}M`;
    }
    if (value >= 10_000) return `${Math.round(value / 1000)}K`;
    if (value >= 1000) return `${(value / 1000).toFixed(1)}K`;
    return String(Math.round(value));
  }

  function protocolLabel(value: string): string {
    return protocolOptions.find((option) => option.value === value)?.label ?? value;
  }

  async function loadSettings(showSpinner = true) {
    if (showSpinner) settingsLoading = true;
    try {
      settings = await api.aiGetSettings();
      settingsError = "";
      void refreshMissingModelMetadata();
    } catch (error) {
      settingsError = errorText(error);
    } finally {
      settingsLoading = false;
    }
  }

  /** 旧配置里没有保存思考档位；从供应商模型列表补拉一次并写回。 */
  async function refreshMissingModelMetadata() {
    const current = settings;
    if (!current) return;
    const pending = current.providers.filter(
      (provider) =>
        !refreshedProviders.has(provider.id) &&
        provider.models.some((model) => (model.reasoningEfforts?.length ?? 0) === 0)
    );
    for (const provider of pending) {
      refreshedProviders.add(provider.id);
      try {
        await api.aiFetchModels(provider.id);
        settings = await api.aiGetSettings();
      } catch {
        // 离线或供应商未提供档位信息时保留通用档位。
      }
    }
  }

  async function loadConversations() {
    try {
      conversations = await api.aiListConversations();
    } catch {
      // 历史列表读取失败不影响当前对话。
    }
  }

  async function setActiveModel(value: string) {
    try {
      settings = await api.aiSetActiveModel(value || null);
      aiAssistant.notifySettingsChanged();
      chatError = "";
    } catch (error) {
      toast.error(errorText(error), t("设置模型失败"));
    }
  }

  async function setThinkingEffort(value: string) {
    try {
      settings = await api.aiSetThinkingEffort(value || "auto");
      aiAssistant.notifySettingsChanged();
    } catch (error) {
      toast.error(errorText(error), t("设置思考强度失败"));
    }
  }

  // ---------- 对话 ----------
  function startNewConversation() {
    if (sending) return;
    conversation = null;
    aiAssistant.conversationId = null;
    chatError = "";
    aiAssistant.tab = "chat";
    void focusInput();
  }

  async function focusInput() {
    await tick();
    if (active && aiAssistant.tab === "chat" && inputEl) {
      inputEl.focus({ preventScroll: true });
      inputEl.setSelectionRange(inputEl.value.length, inputEl.value.length);
    }
  }

  const MAX_ATTACHMENTS = 4;
  const MAX_IMAGE_EDGE = 1568;
  const MAX_IMAGE_BYTES = 8 * 1024 * 1024;

  function imageSrc(image: { mediaType: string; data: string }): string {
    return `data:${image.mediaType};base64,${image.data}`;
  }

  function newImageId(): string {
    return typeof crypto !== "undefined" && "randomUUID" in crypto
      ? crypto.randomUUID()
      : `${Date.now()}-${Math.random().toString(36).slice(2)}`;
  }

  function readImageFile(file: File): Promise<PendingImage> {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onerror = () => reject(new Error("read"));
      reader.onload = () => {
        const result = String(reader.result ?? "");
        const comma = result.indexOf(",");
        if (!result.startsWith("data:") || comma < 0) {
          reject(new Error("read"));
          return;
        }
        const mediaType = result.slice(5, comma).split(";")[0].toLowerCase();
        resolve({ id: newImageId(), mediaType, data: result.slice(comma + 1) });
      };
      reader.readAsDataURL(file);
    });
  }

  function loadImageElement(src: string): Promise<HTMLImageElement> {
    return new Promise((resolve, reject) => {
      const image = new Image();
      image.onload = () => resolve(image);
      image.onerror = () => reject(new Error("decode"));
      image.src = src;
    });
  }

  /** 过大的截图先缩到最长边 1568px，避免单张图片超过供应商限制。 */
  async function prepareImage(file: File): Promise<PendingImage> {
    const original = await readImageFile(file);
    if (file.type === "image/gif") return original;
    try {
      const image = await loadImageElement(imageSrc(original));
      const longest = Math.max(image.naturalWidth, image.naturalHeight);
      if (longest <= MAX_IMAGE_EDGE && file.size <= 2 * 1024 * 1024) return original;
      const scale = Math.min(1, MAX_IMAGE_EDGE / longest);
      const width = Math.max(1, Math.round(image.naturalWidth * scale));
      const height = Math.max(1, Math.round(image.naturalHeight * scale));
      const canvas = document.createElement("canvas");
      canvas.width = width;
      canvas.height = height;
      const context = canvas.getContext("2d");
      if (!context) return original;
      context.drawImage(image, 0, 0, width, height);
      const outputType = original.mediaType === "image/png" ? "image/png" : "image/jpeg";
      const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, outputType, 0.9));
      if (!blob) return original;
      return await readImageFile(new File([blob], file.name || "image", { type: outputType }));
    } catch {
      return original;
    }
  }

  async function handlePaste(event: ClipboardEvent) {
    if (sending) return;
    const items = Array.from(event.clipboardData?.items ?? []);
    const files = items
      .filter((item) => item.kind === "file" && item.type.startsWith("image/"))
      .map((item) => item.getAsFile())
      .filter((file): file is File => file !== null);
    if (files.length === 0) return;
    event.preventDefault();
    const room = MAX_ATTACHMENTS - attachments.length;
    if (room <= 0) {
      toast.error(t("最多只能附加 {0} 张图片", [MAX_ATTACHMENTS]), t("无法粘贴图片"));
      return;
    }
    if (files.length > room) {
      toast.error(t("最多只能附加 {0} 张图片", [MAX_ATTACHMENTS]), t("无法粘贴图片"));
    }
    for (const file of files.slice(0, room)) {
      if (file.size > MAX_IMAGE_BYTES) {
        toast.error(t("图片过大，单张图片不能超过 {0} MB", [MAX_IMAGE_BYTES / (1024 * 1024)]), t("无法粘贴图片"));
        continue;
      }
      try {
        const image = await prepareImage(file);
        attachments = [...attachments, image];
      } catch {
        toast.error(t("无法读取粘贴的图片"), t("无法粘贴图片"));
      }
    }
    await focusInput();
  }

  function removeAttachment(id: string) {
    attachments = attachments.filter((image) => image.id !== id);
  }

  async function send(textOverride?: string) {
    const text = (textOverride ?? aiAssistant.draft).trim();
    if ((!text && attachments.length === 0) || sending) return;
    if (!settings?.activeModel) {
      chatError = t("请先选择 AI 模型");
      aiAssistant.tab = "settings";
      return;
    }
    const outgoing = attachments;
    const imagePayload = outgoing.map((image) => imageSrc(image));
    sending = true;
    pendingText = text;
    pendingImages = outgoing;
    streamingContent = "";
    streamingReasoning = "";
    streamingTools = [];
    chatError = "";
    aiAssistant.draft = "";
    attachments = [];
    try {
      const result = await api.aiSendMessageStream({
        conversationId: conversation?.id ?? null,
        model: settings.activeModel,
        text,
        images: imagePayload,
        onEvent: (event) => {
          if (event.kind === "content") {
            streamingContent += event.delta ?? "";
          } else if (event.kind === "reasoning") {
            streamingReasoning += event.delta ?? "";
          } else if (event.kind === "reset") {
            streamingContent = "";
            streamingTools = [];
            if (streamingReasoning.trim()) streamingReasoning += "\n\n";
          } else if (event.kind === "tool" && event.label) {
            streamingTools = [...streamingTools, event.label];
          }
        }
      });
      conversation = result.conversation;
      aiAssistant.conversationId = result.conversation.id;
      aiAssistant.notifyMutated();
      void loadConversations();
      void loadSettings(false);
    } catch (error) {
      chatError = errorText(error);
      aiAssistant.draft = text;
      if (attachments.length === 0) attachments = outgoing;
    } finally {
      sending = false;
      pendingText = "";
      pendingImages = [];
      streamingContent = "";
      streamingReasoning = "";
      streamingTools = [];
    }
  }

  function handleKeydown(event: KeyboardEvent) {
    if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      void send();
    }
  }

  async function openConversation(id: string) {
    try {
      conversation = await api.aiGetConversation(id);
      aiAssistant.conversationId = id;
      chatError = "";
      aiAssistant.tab = "chat";
    } catch (error) {
      toast.error(errorText(error), t("无法打开对话"));
    }
  }

  async function removeConversation(id: string, event: MouseEvent) {
    event.stopPropagation();
    try {
      await api.aiDeleteConversation(id);
      conversations = conversations.filter((item) => item.id !== id);
      if (conversation?.id === id) {
        conversation = null;
        aiAssistant.conversationId = null;
      }
    } catch (error) {
      toast.error(errorText(error), t("删除失败"));
    }
  }

  function useSuggestion(text: string) {
    aiAssistant.draft = text;
    void focusInput();
  }

  // ---------- 供应商表单 ----------
  function openForm(provider?: AiProviderView) {
    formOpen = true;
    formError = "";
    fetchedModels = [];
    selectedFetched = {};
    fetchError = "";
    modelSearch = "";
    showFetched = false;
    if (provider) {
      formId = provider.id;
      formProviderId = provider.id;
      formName = provider.name;
      formProtocol = provider.protocol || "openai";
      formBaseUrl = provider.baseUrl;
      formKey = "";
      formModels = provider.models.map((model) => ({ ...model }));
    } else {
      formId = null;
      formProviderId = "";
      formName = "";
      formProtocol = "openai";
      formBaseUrl = "";
      formKey = "";
      formModels = [];
    }
  }

  function closeForm() {
    formOpen = false;
    formError = "";
  }

  function addManualModel() {
    formModels = [
      ...formModels,
      { id: "", name: "", contextLength: null, maxOutput: null, reasoningEfforts: [] }
    ];
  }

  function updateModel(index: number, patch: Partial<AiModelInfo>) {
    formModels = formModels.map((model, current) =>
      current === index ? { ...model, ...patch } : model
    );
  }

  function removeModel(index: number) {
    formModels = formModels.filter((_, current) => current !== index);
  }

  function parseTokenLimit(value: string): number | null {
    const digits = value.replace(/[^0-9]/g, "");
    if (!digits) return null;
    const number = Number(digits);
    return Number.isFinite(number) && number > 0 ? number : null;
  }

  async function fetchAvailableModels() {
    if (fetchingModels) return;
    if (!formBaseUrl.trim()) {
      fetchError = t("请填写 API 地址");
      return;
    }
    fetchingModels = true;
    fetchError = "";
    showFetched = true;
    try {
      const list = await api.aiFetchModelsPreview({
        id: formId,
        providerId: formId ? null : formProviderId.trim() || null,
        name: formName.trim(),
        baseUrl: formBaseUrl.trim(),
        protocol: formProtocol,
        apiKey: formKey.trim() || null
      });
      fetchedModels = list;
      const existing = new Set(formModels.map((model) => model.id));
      const next: Record<string, boolean> = {};
      for (const model of list) next[model.id] = existing.has(model.id);
      selectedFetched = next;
    } catch (error) {
      fetchError = errorText(error);
      fetchedModels = [];
    } finally {
      fetchingModels = false;
    }
  }

  function toggleAllFetched(flag: boolean) {
    const next = { ...selectedFetched };
    for (const model of flag ? filteredFetched : fetchedModels) {
      next[model.id] = flag;
    }
    selectedFetched = next;
  }

  function addSelectedModels() {
    const merged = new Map(formModels.map((model) => [model.id, model]));
    for (const model of fetchedModels) {
      if (!selectedFetched[model.id]) continue;
      const current = merged.get(model.id);
      merged.set(model.id, {
        id: model.id,
        name: model.name || current?.name || model.id,
        contextLength: model.contextLength ?? current?.contextLength ?? null,
        maxOutput: model.maxOutput ?? current?.maxOutput ?? null,
        reasoningEfforts: model.reasoningEfforts ?? current?.reasoningEfforts ?? []
      });
    }
    formModels = Array.from(merged.values());
    toast.success(t("已添加 {0} 个模型", [selectedFetchedCount]));
  }

  async function saveProvider() {
    if (savingProvider) return;
    formError = "";
    const models: AiModelInfo[] = [];
    for (const model of formModels) {
      const id = model.id.trim();
      if (!id) {
        if (model.name.trim() || model.contextLength || model.maxOutput) {
          formError = t("请填写模型 ID");
          return;
        }
        continue;
      }
      models.push({
        id,
        name: model.name.trim() || id,
        contextLength: model.contextLength ?? null,
        maxOutput: model.maxOutput ?? null,
        reasoningEfforts: model.reasoningEfforts ?? []
      });
    }
    savingProvider = true;
    const knownIds = new Set((settings?.providers ?? []).map((provider) => provider.id));
    try {
      const next = await api.aiSaveProvider({
        id: formId,
        providerId: formId ? null : formProviderId.trim() || null,
        name: formName.trim(),
        baseUrl: formBaseUrl.trim(),
        protocol: formProtocol,
        models,
        apiKey: formKey.trim() || null
      });
      settings = next;
      if (!formId) {
        const created = next.providers.find((provider) => !knownIds.has(provider.id));
        if (created && created.models.length > 0 && !next.activeModel) {
          try {
            settings = await api.aiSetActiveModel(`${created.id}::${created.models[0].id}`);
          } catch {
            // 自动选择失败不影响供应商保存；用户可以在输入框右下角手动选择。
          }
        }
      }
      formOpen = false;
      aiAssistant.notifySettingsChanged();
      toast.success(t("AI 供应商已保存"));
    } catch (error) {
      formError = errorText(error);
    } finally {
      savingProvider = false;
    }
  }

  function askRemoveProvider(provider: AiProviderView) {
    if (deletingProviderId) return;
    deleteTarget = provider;
  }

  async function confirmRemoveProvider() {
    const provider = deleteTarget;
    if (!provider || deleteBusy) return;
    deleteBusy = true;
    deletingProviderId = provider.id;
    try {
      settings = await api.aiDeleteProvider(provider.id);
      if (formOpen && formId === provider.id) formOpen = false;
      deleteTarget = null;
      aiAssistant.notifySettingsChanged();
      toast.success(t("AI 供应商已删除"));
    } catch (error) {
      toast.error(errorText(error), t("删除失败"));
    } finally {
      deletingProviderId = null;
      deleteBusy = false;
    }
  }

  // ---------- 外部预填与滚动 ----------
  $effect(() => {
    const tickValue = aiAssistant.prefillTick;
    if (tickValue === lastPrefillTick) return;
    lastPrefillTick = tickValue;
    untrack(() => {
      conversation = null;
      aiAssistant.conversationId = null;
      aiAssistant.tab = "chat";
      chatError = "";
      pendingFocus = true;
      void focusInput();
    });
  });

  $effect(() => {
    if (!active) return;
    if (pendingFocus) {
      untrack(() => {
        pendingFocus = false;
        void focusInput();
      });
    }
  });

  $effect(() => {
    const count = conversation?.messages.length ?? 0;
    const pending = sending;
    if (!active || aiAssistant.tab !== "chat") return;
    untrack(() => {
      void tick().then(() => {
        if (messagesEl) messagesEl.scrollTop = messagesEl.scrollHeight;
      });
    });
  });

  // 快捷输入横向滚动：鼠标滚轮上下滚动时转换为左右滚动。
  $effect(() => {
    const element = quickEl;
    if (!element) return;
    const onWheel = (event: WheelEvent) => {
      if (Math.abs(event.deltaY) <= Math.abs(event.deltaX)) return;
      element.scrollLeft += event.deltaY;
      event.preventDefault();
    };
    element.addEventListener("wheel", onWheel, { passive: false });
    return () => element.removeEventListener("wheel", onWheel);
  });
</script>

<div class={`ai-page${active ? " active" : ""}`}>
  <header class="ai-top">
    <div class="ai-top-title">
      <span class="ai-mark"><Icon name="spark" size={19} /></span>
      <h1>{t("AI 助手")}</h1>
    </div>
    <div class="ai-top-actions">
      <button class="btn btn-sm" type="button" onclick={startNewConversation} disabled={sending}>
        <Icon name="plus" size={14} />{t("新对话")}
      </button>
      <button
        class={`btn-icon ai-side-toggle${aiAssistant.sidebarOpen ? " active" : ""}`}
        type="button"
        onclick={() => (aiAssistant.sidebarOpen = !aiAssistant.sidebarOpen)}
        title={t("侧边栏")}
        aria-label={t("侧边栏")}
        aria-pressed={aiAssistant.sidebarOpen}
      >
        <Icon name="panel" size={18} />
      </button>
    </div>
  </header>

  <div class="ai-layout">
    <div class="ai-content">
      {#if aiAssistant.tab === "chat"}
        <div class="ai-chat">
          <div class="ai-messages" bind:this={messagesEl}>
            <div class="ai-messages-inner">
              {#if (!conversation || conversation.messages.length === 0) && !sending}
                <div class="ai-welcome">
                  <span class="ai-welcome-mark"><Icon name="spark" size={26} /></span>
                  <h2>{t("有什么可以帮你？")}</h2>
                  <p>{t("可以读取启动器数据，也可以修改设置。")}</p>
                </div>
              {/if}
              {#each conversation?.messages ?? [] as message, messageIndex (message.id)}
                {#if message.role === "user"}
                  <div class="ai-msg user">
                    <div class="ai-bubble">
                      {#if message.images?.length}
                        <div class="ai-bubble-images">
                          {#each message.images as image, imageIndex (imageIndex)}
                            <button
                              type="button"
                              class="ai-bubble-image"
                              onclick={() => (previewImage = imageSrc(image))}
                              title={t("查看大图")}
                              aria-label={t("查看大图")}
                            >
                              <img src={imageSrc(image)} alt={t("粘贴的图片")} />
                            </button>
                          {/each}
                        </div>
                      {/if}
                      {#if message.content.trim()}
                        <div class="ai-bubble-text">{message.content}</div>
                      {/if}
                    </div>
                  </div>
                {:else if message.role === "assistant"}
                  <div class="ai-msg assistant">
                    <div class="ai-avatar"><Icon name="spark" size={13} /></div>
                    <div class="ai-msg-body">
                      {#if message.toolSummary?.length}
                        <div class="ai-tools">
                          {#each message.toolSummary as tool, index (index)}
                            <span class="tag"><Icon name="check" size={11} />{tool}</span>
                          {/each}
                        </div>
                      {/if}
                      {#if message.reasoning?.trim()}
                        <details
                          class="ai-thinking"
                          open={messageIndex === (conversation?.messages.length ?? 0) - 1}
                        >
                          <summary><Icon name="spark" size={12} />{t("思考过程")}</summary>
                          <div class="ai-thinking-body">{message.reasoning}</div>
                        </details>
                      {/if}
                      <div class="ai-bubble ai-markdown">{@html renderMarkdown(message.content)}</div>
                    </div>
                  </div>
                {/if}
              {/each}
              {#if sending}
                <div class="ai-msg user">
                  <div class="ai-bubble">
                    {#if pendingImages.length}
                      <div class="ai-bubble-images">
                        {#each pendingImages as image (image.id)}
                          <button
                            type="button"
                            class="ai-bubble-image"
                            onclick={() => (previewImage = imageSrc(image))}
                            title={t("查看大图")}
                            aria-label={t("查看大图")}
                          >
                            <img src={imageSrc(image)} alt={t("粘贴的图片")} />
                          </button>
                        {/each}
                      </div>
                    {/if}
                    {#if pendingText}
                      <div class="ai-bubble-text">{pendingText}</div>
                    {/if}
                  </div>
                </div>
                <div class="ai-msg assistant">
                  <div class="ai-avatar"><Icon name="spark" size={13} /></div>
                  <div class="ai-msg-body">
                    {#if streamingTools.length}
                      <div class="ai-tools">
                        {#each streamingTools as tool, index (index)}
                          <span class="tag"><Icon name="check" size={11} />{tool}</span>
                        {/each}
                      </div>
                    {/if}
                    {#if streamingReasoning.trim()}
                      <details class="ai-thinking" open>
                        <summary><Icon name="spark" size={12} />{t("思考过程")}</summary>
                        <div class="ai-thinking-body">{streamingReasoning}</div>
                      </details>
                    {/if}
                    {#if streamingContent.trim()}
                      <div class="ai-bubble ai-markdown">{@html renderMarkdown(streamingContent)}</div>
                    {:else}
                      <div class="ai-bubble ai-typing">
                        <span class="spinner" style="width:13px;height:13px;"></span>
                        {streamingReasoning.trim() || streamingTools.length
                          ? t("AI 正在思考…")
                          : t("AI 正在思考并调用工具…")}
                      </div>
                    {/if}
                  </div>
                </div>
              {/if}
            </div>
          </div>

          {#if chatError}
            <div class="ai-error">
              <div class="notice-strip danger">
                <Icon name="alert" size={15} /><span>{chatError}</span>
                {#if aiAssistant.draft.trim() || attachments.length > 0}
                  <button class="btn btn-sm" type="button" onclick={() => void send()} disabled={sending}>
                    {t("重试")}
                  </button>
                {/if}
              </div>
            </div>
          {/if}

          <div class="ai-composer-wrap">
            <div class="ai-quick" aria-label={t("快捷输入")} bind:this={quickEl}>
              {#each suggestions as suggestion (suggestion)}
                <button class="ai-chip" type="button" onclick={() => useSuggestion(suggestion)} disabled={sending}>
                  {suggestion}
                </button>
              {/each}
            </div>
            <div class="ai-composer">
              {#if attachments.length > 0}
                <div class="ai-attachments" aria-label={t("已附加的图片")}>
                  {#each attachments as image (image.id)}
                    <div class="ai-attachment">
                      <button
                        type="button"
                        class="ai-attachment-open"
                        onclick={() => (previewImage = imageSrc(image))}
                        title={t("查看大图")}
                        aria-label={t("查看大图")}
                      >
                        <img src={imageSrc(image)} alt={t("粘贴的图片")} />
                      </button>
                      <button
                        type="button"
                        class="ai-attachment-remove"
                        onclick={() => removeAttachment(image.id)}
                        aria-label={t("移除图片")}
                        title={t("移除图片")}
                      >
                        <Icon name="x" size={11} />
                      </button>
                    </div>
                  {/each}
                </div>
              {/if}
              <textarea
                class="ai-input"
                rows="2"
                placeholder={t("问问 AI…（Enter 发送，Shift+Enter 换行，可粘贴图片）")}
                aria-label={t("发送给 AI 的内容")}
                bind:value={aiAssistant.draft}
                bind:this={inputEl}
                onkeydown={handleKeydown}
                onpaste={handlePaste}
                disabled={sending}
              ></textarea>
              <div class="ai-composer-foot">
                {#if allModels.length > 0}
                  <div class="ai-composer-selects">
                    <div class="ai-model-select">
                      <Select
                        variant="mini"
                        ariaLabel={t("当前模型")}
                        value={settings?.activeModel ?? ""}
                        options={activeModelOptions}
                        onValueChange={(value) => void setActiveModel(value)}
                      />
                    </div>
                    <div class="ai-thinking-select">
                      <Select
                        variant="mini"
                        ariaLabel={t("思考强度")}
                        value={effectiveThinkingEffort}
                        options={thinkingOptions}
                        onValueChange={(value) => void setThinkingEffort(value)}
                      />
                    </div>
                  </div>
                {:else}
                  <button class="btn btn-sm btn-primary" type="button" onclick={() => (aiAssistant.tab = "settings")}>
                    <Icon name="settings" size={14} />{t("配置 AI 模型")}
                  </button>
                {/if}
                <button
                  class="btn btn-primary ai-send"
                  type="button"
                  onclick={() => void send()}
                  disabled={sending || (!aiAssistant.draft.trim() && attachments.length === 0)}
                  title={t("发送")}
                >
                  {#if sending}
                    <span class="spinner" style="width:14px;height:14px;"></span>
                  {:else}
                    <Icon name="arrowRight" size={16} />
                  {/if}
                  {t("发送")}
                </button>
              </div>
            </div>
            <div class="ai-stats">
              <span title={contextTooltip}>
                {t("上下文")}
                {lastUsage
                  ? contextLength
                    ? `${formatTokenCount(lastUsage.promptTokens)} / ${formatTokenCount(contextLength)} (${contextPercent?.toFixed(0) ?? "0"}%)`
                    : formatTokenCount(lastUsage.promptTokens)
                  : "—"}
              </span>
              <span title={tokenTooltip}>
                Token
                {lastUsage
                  ? t("输入 {0} · 输出 {1} · 总计 {2}", [
                      formatTokenCount(lastUsage.promptTokens),
                      formatTokenCount(lastUsage.completionTokens),
                      formatTokenCount(lastUsage.totalTokens)
                    ])
                  : "—"}
              </span>
              <span title={cacheTooltip}>
                {t("缓存命中")}
                {lastUsage && lastUsage.promptTokens > 0 ? `${cacheRate?.toFixed(0) ?? "0"}%` : "—"}
              </span>
            </div>
          </div>
        </div>
      {:else}
        <div class="ai-settings-view">
          <div class="ai-settings-inner">
            <section class="ai-section ai-usage-section">
              <div class="ai-section-head">
                <h2>{t("模型调用")}</h2>
              </div>
              <div class="ai-effort-row">
                <div>
                  <span class="field-label">{t("思考强度")}</span>
                  <p class="ai-muted">{t("聊天、AI 推荐与 AI 翻译共用此设置。")}</p>
                  <p class="ai-muted">
                    {hasDeclaredReasoning
                      ? t("档位来自供应商返回的模型信息。")
                      : t("当前模型未声明可选档位，暂用通用档位。")}
                  </p>
                </div>
                <div class="ai-effort-select">
                  <Select
                    variant="input"
                    ariaLabel={t("思考强度")}
                    value={effectiveThinkingEffort}
                    options={thinkingOptions}
                    onValueChange={(value) => void setThinkingEffort(value)}
                  />
                </div>
              </div>
            </section>
            <section class="ai-section">
              <div class="ai-section-head">
                <h2>{t("AI 供应商")}</h2>
                <button class="btn btn-primary" type="button" onclick={() => openForm()} disabled={savingProvider}>
                  <Icon name="plus" size={15} />{t("添加供应商")}
                </button>
              </div>

              {#if settingsLoading && !settings}
                <div class="ai-status">
                  <span class="spinner" style="width:16px;height:16px;"></span>{t("正在读取 AI 设置…")}
                </div>
              {:else if settingsError && !settings}
                <div class="notice-strip danger">
                  <Icon name="alert" size={16} /><span>{settingsError}</span>
                  <button class="btn btn-sm" onclick={() => void loadSettings()}>{t("重试")}</button>
                </div>
              {:else if settings}
                {#if formOpen}
                  <div class="ai-provider-form">
                    <div class="ai-form-grid">
                      <div class="form-row">
                        <label class="field-label" for="ai-provider-id">Provider ID</label>
                        <input
                          id="ai-provider-id"
                          class="input"
                          type="text"
                          placeholder="siliconflow"
                          bind:value={formProviderId}
                          disabled={Boolean(formId)}
                        />
                      </div>
                      <div class="form-row">
                        <label class="field-label" for="ai-provider-name">{t("显示名称")}</label>
                        <input id="ai-provider-name" class="input" type="text" placeholder={t("硅基流动")} bind:value={formName} />
                      </div>
                      <div class="form-row">
                        <label class="field-label" for="ai-provider-protocol">{t("API 协议")}</label>
                        <Select
                          id="ai-provider-protocol"
                          variant="input"
                          ariaLabel={t("API 协议")}
                          bind:value={formProtocol}
                          options={protocolOptions}
                        />
                      </div>
                      <div class="form-row">
                        <label class="field-label" for="ai-provider-url">{t("API 地址")}</label>
                        <input
                          id="ai-provider-url"
                          class="input"
                          type="text"
                          placeholder="https://api.siliconflow.cn/v1"
                          bind:value={formBaseUrl}
                        />
                      </div>
                    </div>
                    <div class="form-row">
                      <label class="field-label" for="ai-provider-key">{t("API 密钥")}</label>
                      <input
                        id="ai-provider-key"
                        class="input"
                        type="password"
                        autocomplete="off"
                        placeholder={formId ? t("留空保持不变") : t("可留空")}
                        bind:value={formKey}
                      />
                    </div>

                    <div class="ai-model-editor">
                      <div class="ai-model-editor-head">
                        <strong>{t("模型")}</strong>
                        <div class="ai-model-editor-actions">
                          <button class="btn btn-sm" type="button" onclick={() => void fetchAvailableModels()} disabled={fetchingModels}>
                            {#if fetchingModels}<span class="spinner" style="width:12px;height:12px;"></span>{/if}
                            {fetchingModels ? t("正在获取…") : t("获取可用模型")}
                          </button>
                          <button class="btn btn-sm" type="button" onclick={addManualModel}>
                            <Icon name="plus" size={13} />{t("添加模型")}
                          </button>
                        </div>
                      </div>

                      {#if formModels.length === 0}
                        <p class="ai-muted">{t("还没有模型。可以获取可用模型，或手动添加。")}</p>
                      {:else}
                        <div class="ai-model-rows">
                          {#each formModels as model, index (index)}
                            <div class="ai-model-row-edit">
                              <input
                                class="input"
                                type="text"
                                placeholder={t("模型 ID")}
                                aria-label={t("模型 ID")}
                                value={model.id}
                                oninput={(event) => updateModel(index, { id: event.currentTarget.value })}
                              />
                              <input
                                class="input"
                                type="text"
                                placeholder={t("显示名称（可选）")}
                                aria-label={t("显示名称")}
                                value={model.name}
                                oninput={(event) => updateModel(index, { name: event.currentTarget.value })}
                              />
                              <input
                                class="input"
                                type="number"
                                min="0"
                                placeholder={t("上下文")}
                                aria-label={t("上下文长度")}
                                value={model.contextLength ?? ""}
                                oninput={(event) => updateModel(index, { contextLength: parseTokenLimit(event.currentTarget.value) })}
                              />
                              <input
                                class="input"
                                type="number"
                                min="0"
                                placeholder={t("最大输出")}
                                aria-label={t("最大输出")}
                                value={model.maxOutput ?? ""}
                                oninput={(event) => updateModel(index, { maxOutput: parseTokenLimit(event.currentTarget.value) })}
                              />
                              <button class="btn-icon danger" type="button" onclick={() => removeModel(index)} title={t("删除模型")} aria-label={t("删除模型")}>
                                <Icon name="trash" size={14} />
                              </button>
                            </div>
                          {/each}
                        </div>
                      {/if}

                      {#if fetchError}
                        <div class="notice-strip danger" style="margin-top:8px;">
                          <Icon name="alert" size={15} /><span>{fetchError}</span>
                        </div>
                      {/if}

                      {#if showFetched && fetchedModels.length > 0}
                        <div class="ai-fetched">
                          <div class="ai-fetched-head">
                            <span class="muted">{t("可用模型（{0}）", [fetchedModels.length])}</span>
                            <div class="ai-fetched-actions">
                              <button class="btn btn-sm" type="button" onclick={() => toggleAllFetched(true)}>{t("全选")}</button>
                              <button class="btn btn-sm" type="button" onclick={() => toggleAllFetched(false)}>{t("清空")}</button>
                              <button class="btn btn-sm btn-primary" type="button" onclick={addSelectedModels} disabled={selectedFetchedCount === 0}>
                                {t("添加所选（{0}）", [selectedFetchedCount])}
                              </button>
                            </div>
                          </div>
                          <div class="ai-search-wrap">
                            <Icon name="search" size={14} />
                            <input
                              class="input"
                              type="search"
                              placeholder={t("搜索模型…")}
                              aria-label={t("搜索模型")}
                              bind:value={modelSearch}
                            />
                          </div>
                          <div class="ai-fetched-list">
                            {#each filteredFetched as model (model.id)}
                              <label class="ai-fetched-row">
                                <input
                                  type="checkbox"
                                  checked={Boolean(selectedFetched[model.id])}
                                  onchange={() =>
                                    (selectedFetched = {
                                      ...selectedFetched,
                                      [model.id]: !selectedFetched[model.id]
                                    })}
                                />
                                <span class="ai-model-name">
                                  <strong>{model.name || model.id}</strong>
                                  {#if model.name && model.name !== model.id}<small>{model.id}</small>{/if}
                                </span>
                                {#if model.contextLength}
                                  <span class="tag">{formatTokenCount(model.contextLength)}</span>
                                {/if}
                              </label>
                            {/each}
                            {#if filteredFetched.length === 0}
                              <p class="ai-muted">{t("没有匹配「{0}」的模型。", [modelSearch])}</p>
                            {/if}
                          </div>
                        </div>
                      {/if}
                    </div>

                    {#if formError}
                      <div class="notice-strip danger" style="margin-top:10px;">
                        <Icon name="alert" size={15} /><span>{formError}</span>
                      </div>
                    {/if}
                    <div class="ai-form-actions">
                      <button class="btn" type="button" onclick={closeForm} disabled={savingProvider}>{t("取消")}</button>
                      <button class="btn btn-primary" type="button" onclick={() => void saveProvider()} disabled={savingProvider}>
                        {#if savingProvider}<span class="spinner" style="width:13px;height:13px;"></span>{/if}
                        {formId ? t("保存供应商") : t("创建供应商")}
                      </button>
                    </div>
                  </div>
                {/if}

                {#if settings.providers.length === 0}
                  <div class="ai-empty-box">
                    <Icon name="spark" size={22} />
                    <p>{t("还没有供应商。")}</p>
                  </div>
                {:else}
                  <div class="ai-providers">
                    {#each settings.providers as provider (provider.id)}
                      <div class="ai-provider">
                        <div class="ai-provider-main">
                          <div class="ai-provider-title">
                            <strong>{provider.name}</strong>
                            <span class="tag">{protocolLabel(provider.protocol)}</span>
                            {#if provider.hasKey}
                              <span class="tag success">{t("Key {0}", [provider.keyHint ?? ""])}</span>
                            {:else}
                              <span class="tag">{t("无密钥")}</span>
                            {/if}
                          </div>
                          <code>{provider.baseUrl}</code>
                          <span class="ai-muted">{t("已保存 {0} 个模型", [provider.models.length])}</span>
                        </div>
                        <div class="ai-provider-actions">
                          <button class="btn btn-sm" type="button" onclick={() => openForm(provider)}>
                            <Icon name="edit" size={13} />{t("编辑")}
                          </button>
                          <button
                            class="btn btn-sm btn-danger"
                            type="button"
                            onclick={() => askRemoveProvider(provider)}
                            disabled={deletingProviderId === provider.id}
                          >
                            <Icon name="trash" size={13} />{t("删除")}
                          </button>
                        </div>
                        {#if provider.models.length > 0}
                          <div class="ai-model-chips">
                            {#each provider.models as model (model.id)}
                              <span class="tag" title={model.id}>
                                {model.name || model.id}
                                {#if model.contextLength}<small> · {formatTokenCount(model.contextLength)}</small>{/if}
                              </span>
                            {/each}
                          </div>
                        {/if}
                      </div>
                    {/each}
                  </div>
                {/if}
              {/if}
            </section>
          </div>
        </div>
      {/if}
    </div>

    {#if aiAssistant.sidebarOpen}
      <aside class="ai-side">
        <div class="ai-side-head">
          <strong>{t("历史对话")}</strong>
          <span class="tag">{conversations.length}</span>
        </div>
        <div class="ai-side-list">
          {#if conversations.length === 0}
            <p class="ai-side-empty">{t("还没有历史对话。")}</p>
          {:else}
            {#each conversations as item (item.id)}
              <div class={`ai-history-row${conversation?.id === item.id && aiAssistant.tab === "chat" ? " active" : ""}`}>
                <button class="ai-history-open" type="button" onclick={() => void openConversation(item.id)}>
                  <span class="ai-history-title">{item.title}</span>
                  <small>{relativeTime(item.updatedAt)} · {t("{0} 条消息", [item.messageCount])}</small>
                </button>
                <button
                  class="btn-icon danger"
                  type="button"
                  onclick={(event) => void removeConversation(item.id, event)}
                  title={t("删除对话")}
                  aria-label={t("删除对话")}
                >
                  <Icon name="trash" size={14} />
                </button>
              </div>
            {/each}
          {/if}
        </div>
        <button
          class={`ai-settings-btn${aiAssistant.tab === "settings" ? " active" : ""}`}
          type="button"
          onclick={() => (aiAssistant.tab = "settings")}
        >
          <Icon name="settings" size={16} /><span>{t("设置")}</span>
        </button>
      </aside>
    {/if}
  </div>

  <Modal
    open={deleteTarget !== null}
    title={t("删除供应商")}
    width="420px"
    onClose={() => {
      if (!deleteBusy) deleteTarget = null;
    }}
  >
    <p class="ai-confirm-text">
      {t("确定删除供应商「{0}」？它的 API Key 也会一起删除。", [deleteTarget?.name ?? ""])}
    </p>
    {#snippet footer()}
      <button class="btn" type="button" onclick={() => (deleteTarget = null)} disabled={deleteBusy}>
        {t("取消")}
      </button>
      <button class="btn btn-danger" type="button" onclick={() => void confirmRemoveProvider()} disabled={deleteBusy}>
        {#if deleteBusy}<span class="spinner" style="width:13px;height:13px;"></span>{/if}
        <Icon name="trash" size={14} />{t("删除")}
      </button>
    {/snippet}
  </Modal>

  <Modal
    open={previewImage !== null}
    title={t("图片预览")}
    width="min(960px, calc(100vw - 64px))"
    onClose={() => (previewImage = null)}
  >
    {#if previewImage}
      <img class="ai-preview-image" src={previewImage} alt={t("图片预览")} />
    {/if}
  </Modal>
</div>

<style>
  .ai-page {
    display: none;
    flex-direction: column;
    width: min(1140px, calc(100% - 72px));
    height: 100%;
    min-height: 0;
    margin: 0 auto;
    padding: 34px 0 20px;
    box-sizing: border-box;
  }

  .ai-page.active {
    display: flex;
  }

  .ai-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    flex: 0 0 auto;
    margin-bottom: 12px;
  }

  .ai-top-title {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .ai-mark {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border: 1px solid rgba(var(--accent-rgb), 0.35);
    border-radius: 10px;
    background: rgba(var(--accent-rgb), 0.12);
    color: var(--accent);
  }

  .ai-top h1 {
    margin: 0;
    font-size: 18px;
    font-weight: 650;
    letter-spacing: -0.02em;
  }

  .ai-top-actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .ai-side-toggle.active {
    border-color: rgba(var(--accent-rgb), 0.35);
    background: rgba(var(--accent-rgb), 0.12);
    color: var(--accent);
  }

  .ai-layout {
    display: flex;
    flex: 1;
    gap: 16px;
    min-height: 0;
  }

  .ai-content {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }

  .ai-chat {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }

  .ai-messages {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 6px 4px 12px 0;
  }

  .ai-messages-inner {
    display: flex;
    flex-direction: column;
    gap: 16px;
    width: min(860px, 100%);
    margin: 0 auto;
  }

  .ai-welcome {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 12vh 16px 20px;
    color: var(--muted);
    text-align: center;
  }

  .ai-welcome-mark {
    display: grid;
    place-items: center;
    width: 52px;
    height: 52px;
    border: 1px solid rgba(var(--accent-rgb), 0.3);
    border-radius: 16px;
    background: rgba(var(--accent-rgb), 0.1);
    color: var(--accent);
  }

  .ai-welcome h2 {
    margin: 6px 0 0;
    color: var(--text);
    font-size: 20px;
    font-weight: 650;
  }

  .ai-welcome p {
    margin: 0;
    font-size: 12.5px;
  }

  .ai-msg {
    display: flex;
    gap: 10px;
    max-width: 100%;
  }

  .ai-msg.user {
    justify-content: flex-end;
  }

  .ai-msg.assistant {
    align-items: flex-start;
  }

  .ai-avatar {
    display: grid;
    flex: 0 0 auto;
    place-items: center;
    width: 28px;
    height: 28px;
    border: 1px solid rgba(var(--accent-rgb), 0.3);
    border-radius: 9px;
    background: rgba(var(--accent-rgb), 0.1);
    color: var(--accent);
  }

  .ai-msg-body {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    max-width: min(720px, calc(100% - 40px));
  }

  .ai-bubble {
    padding: 10px 14px;
    border: 1px solid var(--border);
    border-radius: 14px;
    background: var(--surface-solid);
    color: var(--text);
    font-size: 13px;
    line-height: 1.7;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .ai-msg.user .ai-bubble {
    border-color: rgba(var(--accent-rgb), 0.35);
    border-bottom-right-radius: 5px;
    background: rgba(var(--accent-rgb), 0.16);
    max-width: min(620px, 82%);
  }

  .ai-bubble-images {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-bottom: 6px;
  }

  .ai-bubble-images:last-child {
    margin-bottom: 0;
  }

  .ai-bubble-image {
    display: inline-flex;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: 9px;
    background: var(--surface-soft);
    overflow: hidden;
    line-height: 0;
    cursor: zoom-in;
    transition: border-color 0.15s ease;
  }

  .ai-bubble-image:hover {
    border-color: rgba(var(--accent-rgb), 0.55);
  }

  .ai-bubble-image img {
    display: block;
    max-width: min(200px, 100%);
    max-height: 150px;
    width: auto;
    height: auto;
    object-fit: cover;
  }

  .ai-bubble-text {
    white-space: pre-wrap;
  }

  .ai-msg.assistant .ai-bubble {
    border-bottom-left-radius: 5px;
  }

  .ai-markdown {
    white-space: normal;
  }

  .ai-markdown :global(p) {
    margin: 0 0 8px;
  }

  .ai-markdown :global(p:last-child) {
    margin-bottom: 0;
  }

  .ai-markdown :global(h1),
  .ai-markdown :global(h2),
  .ai-markdown :global(h3),
  .ai-markdown :global(h4) {
    margin: 12px 0 6px;
    color: var(--text);
    font-weight: 650;
    line-height: 1.4;
  }

  .ai-markdown :global(h1) {
    font-size: 17px;
  }

  .ai-markdown :global(h2) {
    font-size: 15px;
  }

  .ai-markdown :global(h3),
  .ai-markdown :global(h4) {
    font-size: 13.5px;
  }

  .ai-markdown :global(ul),
  .ai-markdown :global(ol) {
    margin: 4px 0 8px;
    padding-left: 20px;
  }

  .ai-markdown :global(li) {
    margin: 3px 0;
  }

  .ai-markdown :global(code) {
    padding: 1px 5px;
    border-radius: 5px;
    background: rgba(127, 146, 178, 0.16);
    font-family: "Cascadia Code", Consolas, monospace;
    font-size: 12px;
  }

  .ai-markdown :global(pre) {
    margin: 8px 0;
    padding: 10px 12px;
    overflow-x: auto;
    border: 1px solid var(--border);
    border-radius: 9px;
    background: rgba(4, 8, 16, 0.35);
  }

  .ai-markdown :global(pre code) {
    padding: 0;
    background: transparent;
    font-size: 12px;
    line-height: 1.6;
    white-space: pre;
  }

  .ai-markdown :global(blockquote) {
    margin: 8px 0;
    padding: 2px 0 2px 11px;
    border-left: 3px solid rgba(var(--accent-rgb), 0.5);
    color: var(--muted);
  }

  .ai-markdown :global(hr) {
    margin: 12px 0;
    border: none;
    border-top: 1px solid var(--border);
  }

  .ai-markdown :global(a),
  .ai-markdown :global(.md-link) {
    color: var(--accent);
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  .ai-markdown :global(.md-table-wrap) {
    margin: 8px 0;
    overflow-x: auto;
  }

  .ai-markdown :global(table) {
    width: 100%;
    border-collapse: collapse;
    font-size: 12px;
  }

  .ai-markdown :global(th),
  .ai-markdown :global(td) {
    padding: 6px 8px;
    border: 1px solid var(--border);
    text-align: left;
    vertical-align: top;
  }

  .ai-markdown :global(th) {
    background: var(--surface-soft);
    font-weight: 600;
  }

  .ai-thinking {
    width: 100%;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface-soft);
    color: var(--muted);
    font-size: 11.5px;
  }

  .ai-thinking summary {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 7px 10px;
    cursor: pointer;
    list-style: none;
    user-select: none;
  }

  .ai-thinking summary::-webkit-details-marker {
    display: none;
  }

  .ai-thinking summary::before {
    content: "▸";
    color: var(--muted-2);
    font-size: 10px;
    transition: transform 0.16s ease;
  }

  .ai-thinking[open] summary::before {
    transform: rotate(90deg);
  }

  .ai-thinking-body {
    max-height: 260px;
    margin: 0;
    padding: 0 11px 9px 24px;
    overflow-y: auto;
    color: var(--muted);
    line-height: 1.65;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .ai-typing {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: var(--muted);
  }

  .ai-tools {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }

  .ai-tools .tag {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .ai-error {
    width: min(860px, 100%);
    margin: 0 auto 8px;
  }

  .ai-composer-wrap {
    flex: 0 0 auto;
    width: min(860px, 100%);
    margin: 0 auto;
  }

  .ai-quick {
    display: flex;
    gap: 7px;
    margin-bottom: 8px;
    overflow-x: auto;
    scrollbar-width: none;
    overscroll-behavior-x: contain;
    cursor: grab;
  }

  .ai-quick::-webkit-scrollbar {
    display: none;
  }

  .ai-chip {
    flex: 0 0 auto;
    padding: 6px 11px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--surface-soft);
    color: var(--muted);
    font-size: 11.5px;
    white-space: nowrap;
    cursor: pointer;
    transition: color 0.16s ease, border-color 0.16s ease, background 0.16s ease;
  }

  .ai-chip:hover:not(:disabled) {
    border-color: rgba(var(--accent-rgb), 0.35);
    background: rgba(var(--accent-rgb), 0.1);
    color: var(--text);
  }

  .ai-chip:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .ai-composer {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 12px 12px 10px 14px;
    border: 1px solid var(--border);
    border-radius: 18px;
    background: var(--surface-solid);
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.14);
    transition: border-color 0.16s ease, box-shadow 0.16s ease;
  }

  .ai-composer:focus-within {
    border-color: rgba(var(--accent-rgb), 0.45);
    box-shadow: 0 0 0 3px rgba(var(--accent-rgb), 0.08), 0 12px 32px rgba(0, 0, 0, 0.14);
  }

  .ai-attachments {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    padding: 2px 2px 4px;
  }

  .ai-attachment {
    position: relative;
    width: 56px;
    height: 56px;
    flex: 0 0 auto;
    border: 1px solid var(--border);
    border-radius: 12px;
    background: var(--surface-soft);
  }

  .ai-attachment-open {
    display: block;
    width: 100%;
    height: 100%;
    padding: 0;
    border: none;
    border-radius: 11px;
    background: transparent;
    overflow: hidden;
    line-height: 0;
    cursor: zoom-in;
  }

  .ai-attachment img {
    display: block;
    width: 100%;
    height: 100%;
    border-radius: 11px;
    object-fit: cover;
    transition: transform 0.15s var(--ease-out);
  }

  .ai-attachment-open:hover img {
    transform: scale(1.05);
  }

  .ai-attachment-remove {
    position: absolute;
    top: -7px;
    right: -7px;
    display: grid;
    place-items: center;
    width: 19px;
    height: 19px;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: 50%;
    background: var(--surface-solid);
    color: var(--muted);
    cursor: pointer;
    box-shadow: 0 2px 6px rgba(0, 0, 0, 0.18);
  }

  .ai-attachment-remove:hover {
    border-color: rgba(var(--accent-rgb), 0.45);
    color: var(--text);
  }

  .ai-preview-image {
    display: block;
    max-width: 100%;
    max-height: calc(100vh - 220px);
    margin: 0 auto;
    border-radius: 8px;
    object-fit: contain;
  }

  .ai-input {
    width: 100%;
    min-height: 56px;
    padding: 0;
    border: none;
    outline: none;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: 13px;
    line-height: 1.65;
    resize: none;
    box-sizing: border-box;
  }

  .ai-input::placeholder {
    color: var(--muted-2);
  }

  .ai-composer-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }

  .ai-composer-selects {
    display: flex;
    flex: 1;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .ai-model-select {
    flex: 0 1 auto;
    min-width: 0;
    max-width: 300px;
  }

  .ai-thinking-select {
    flex: 0 0 auto;
    width: 112px;
  }

  .ai-thinking-select :global(.hsl-select) {
    width: 100%;
  }

  .ai-send {
    flex: 0 0 auto;
  }

  .ai-stats {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 4px 16px;
    padding: 8px 4px 0;
    color: var(--muted-2);
    font-size: 11px;
    line-height: 1.5;
  }

  .ai-stats span {
    white-space: nowrap;
  }

  .ai-side {
    display: flex;
    flex: 0 0 280px;
    flex-direction: column;
    min-height: 0;
    padding: 14px 12px 12px;
    border: 1px solid var(--border);
    border-radius: 18px;
    background: var(--surface);
  }

  .ai-side-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 0 4px 10px;
    border-bottom: 1px solid var(--border);
  }

  .ai-side-head strong {
    font-size: 13px;
    font-weight: 620;
  }

  .ai-side-list {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 3px;
    min-height: 0;
    overflow-y: auto;
    padding: 8px 0;
  }

  .ai-side-empty {
    margin: 12px 4px;
    color: var(--muted-2);
    font-size: 12px;
  }

  .ai-history-row {
    display: flex;
    align-items: center;
    gap: 4px;
    border: 1px solid transparent;
    border-radius: 10px;
    transition: background 0.16s ease, border-color 0.16s ease;
  }

  .ai-history-row:hover {
    background: var(--surface-soft);
  }

  .ai-history-row.active {
    border-color: rgba(var(--accent-rgb), 0.28);
    background: rgba(var(--accent-rgb), 0.1);
  }

  .ai-history-open {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
    padding: 9px 8px 9px 10px;
    border: none;
    background: transparent;
    color: inherit;
    text-align: left;
    cursor: pointer;
  }

  .ai-history-title {
    overflow: hidden;
    color: var(--text);
    font-size: 12.5px;
    font-weight: 560;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .ai-history-open small {
    color: var(--muted-2);
    font-size: 10.5px;
  }

  .ai-settings-btn {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: 11px;
    background: var(--surface-soft);
    color: var(--muted);
    font-size: 12.5px;
    cursor: pointer;
    transition: color 0.16s ease, border-color 0.16s ease, background 0.16s ease;
  }

  .ai-settings-btn:hover,
  .ai-settings-btn.active {
    border-color: rgba(var(--accent-rgb), 0.32);
    background: rgba(var(--accent-rgb), 0.1);
    color: var(--text);
  }

  .ai-settings-view {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 4px 4px 20px 0;
  }

  .ai-settings-inner {
    width: min(900px, 100%);
    margin: 0 auto;
  }

  .ai-section {
    padding: 18px;
    border: 1px solid var(--border);
    border-radius: 18px;
    background: var(--surface);
  }

  .ai-section + .ai-section {
    margin-top: 14px;
  }

  .ai-effort-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }

  .ai-effort-row p {
    margin: 4px 0 0;
  }

  .ai-effort-select {
    flex: 0 0 180px;
  }

  .ai-confirm-text {
    margin: 0;
    color: var(--text);
    font-size: 13px;
    line-height: 1.7;
  }

  .ai-section-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 14px;
  }

  .ai-section-head h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 650;
  }

  .ai-provider-form {
    margin-bottom: 16px;
    padding: 14px;
    border: 1px solid var(--border);
    border-radius: 14px;
    background: var(--surface-solid);
  }

  .ai-form-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px 14px;
  }

  .ai-form-grid .form-row {
    margin-bottom: 0;
  }

  .ai-provider-form > .form-row {
    margin: 10px 0 0;
  }

  .ai-model-editor {
    margin-top: 14px;
    padding-top: 12px;
    border-top: 1px solid var(--border);
  }

  .ai-model-editor-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    margin-bottom: 10px;
  }

  .ai-model-editor-head strong {
    font-size: 12.5px;
    font-weight: 620;
  }

  .ai-model-editor-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .ai-model-rows {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .ai-model-row-edit {
    display: grid;
    grid-template-columns: 1.5fr 1.2fr 0.7fr 0.7fr auto;
    gap: 6px;
    align-items: center;
  }

  .ai-model-row-edit .input {
    min-width: 0;
    padding: 7px 9px;
    font-size: 12px;
  }

  .ai-fetched {
    margin-top: 12px;
    padding: 10px;
    border: 1px solid var(--border);
    border-radius: 11px;
    background: var(--surface-soft);
  }

  .ai-fetched-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 8px;
  }

  .ai-fetched-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }

  .ai-search-wrap {
    position: relative;
    margin-bottom: 8px;
  }

  .ai-search-wrap :global(svg) {
    position: absolute;
    top: 50%;
    left: 10px;
    color: var(--muted-2);
    transform: translateY(-50%);
    pointer-events: none;
  }

  .ai-search-wrap .input {
    padding-left: 30px;
    font-size: 12px;
  }

  .ai-fetched-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: 220px;
    overflow-y: auto;
  }

  .ai-fetched-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 4px;
    border-radius: 7px;
    cursor: pointer;
  }

  .ai-fetched-row:hover {
    background: var(--surface-soft);
  }

  .ai-fetched-row input {
    accent-color: var(--gold-strong);
  }

  .ai-model-name {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }

  .ai-model-name strong {
    overflow: hidden;
    font-size: 12px;
    font-weight: 560;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .ai-model-name small {
    overflow: hidden;
    color: var(--muted-2);
    font-size: 10.5px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .ai-form-actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 14px;
  }

  .ai-empty-box {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 24px 12px;
    border: 1px dashed var(--border);
    border-radius: 12px;
    color: var(--muted-2);
    font-size: 12px;
  }

  .ai-empty-box p {
    margin: 0;
  }

  .ai-providers {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .ai-provider {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: 10px;
    padding: 12px;
    border: 1px solid var(--border);
    border-radius: 12px;
    background: var(--surface-solid);
  }

  .ai-provider-main {
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-width: 0;
  }

  .ai-provider-title {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .ai-provider-title strong {
    font-size: 13px;
    font-weight: 620;
  }

  .ai-provider code {
    color: var(--muted);
    font-size: 11.5px;
    word-break: break-all;
  }

  .ai-muted {
    color: var(--muted-2);
    font-size: 11.5px;
  }

  .ai-provider-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .ai-model-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    width: 100%;
  }

  .ai-model-chips .tag {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .ai-status {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 22px 8px;
    color: var(--muted);
    font-size: 12px;
  }

  @media (max-width: 980px) {
    .ai-side {
      flex-basis: 240px;
    }
  }

  @media (max-width: 820px) {
    .ai-page {
      width: calc(100% - 32px);
      padding: 18px 0 12px;
    }

    .ai-side {
      display: none;
    }

    .ai-form-grid,
    .ai-model-row-edit {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
