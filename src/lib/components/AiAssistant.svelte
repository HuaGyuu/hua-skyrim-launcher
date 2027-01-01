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
  import { toast } from "../toast.svelte";
  import Icon from "./Icon.svelte";
  import Select from "./Select.svelte";

  let settings = $state<AiSettingsView | null>(null);
  let settingsLoading = $state(true);
  let settingsError = $state("");

  let conversations = $state<AiConversationSummary[]>([]);
  let conversation = $state<AiConversation | null>(null);
  let showHistory = $state(false);

  let sending = $state(false);
  let pendingText = $state("");
  let chatError = $state("");
  let lastPrefillTick = 0;
  let messagesEl: HTMLDivElement | undefined = $state();
  let inputEl: HTMLTextAreaElement | undefined = $state();

  // ---------- 供应商编辑 ----------
  let formOpen = $state(false);
  let formId = $state<string | null>(null);
  let formName = $state("");
  let formBaseUrl = $state("");
  let formKey = $state("");
  let formError = $state("");
  let savingProvider = $state(false);
  let deletingProviderId = $state<string | null>(null);

  // ---------- 模型拉取与选择 ----------
  let modelProviderId = $state<string | null>(null);
  let fetchedModels = $state<AiModelInfo[]>([]);
  let selectedModels = $state<Record<string, boolean>>({});
  let modelSearch = $state("");
  let modelsLoading = $state(false);
  let modelsError = $state("");
  let savingModels = $state(false);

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

  const activeModelLabel = $derived(
    settings?.activeModel
      ? allModels.find((item) => item.value === settings?.activeModel)?.label ??
        settings.activeModel
      : t("当前模型")
  );

  const filteredModels = $derived.by(() => {
    const keyword = modelSearch.trim().toLowerCase();
    if (!keyword) return fetchedModels;
    return fetchedModels.filter(
      (model) =>
        model.id.toLowerCase().includes(keyword) || model.name.toLowerCase().includes(keyword)
    );
  });

  const selectedCount = $derived(
    fetchedModels.filter((model) => selectedModels[model.id]).length
  );

  const suggestions = $derived([
    t("帮我总结一下当前所有实例的 Mod 与存档情况"),
    t("看看我的游玩统计，并给我一些建议"),
    t("检查最近一次启动日志有没有错误"),
    t("帮我给最新的实例开启自动存档备份")
  ]);

  onMount(() => {
    void loadSettings();
    void loadConversations();
  });

  async function loadSettings(showSpinner = true) {
    if (showSpinner) settingsLoading = true;
    try {
      settings = await api.aiGetSettings();
      settingsError = "";
    } catch (error) {
      settingsError = errorText(error);
    } finally {
      settingsLoading = false;
    }
  }

  async function loadConversations() {
    try {
      conversations = await api.aiListConversations();
    } catch {
      // 历史列表读取失败不影响当前对话。
    }
  }

  function formatContext(value: number): string {
    if (value >= 1_000_000) return `${(value / 1_000_000).toFixed(value % 1_000_000 === 0 ? 0 : 1)}M`;
    if (value >= 1000) return `${Math.round(value / 1000)}K`;
    return String(value);
  }

  // ---------- 供应商 ----------
  function openForm(provider?: AiProviderView) {
    formOpen = true;
    formError = "";
    formId = provider?.id ?? null;
    formName = provider?.name ?? "";
    formBaseUrl = provider?.baseUrl ?? "";
    formKey = "";
  }

  function closeForm() {
    formOpen = false;
    formError = "";
  }

  async function saveProvider() {
    if (savingProvider) return;
    formError = "";
    savingProvider = true;
    const knownIds = new Set((settings?.providers ?? []).map((provider) => provider.id));
    try {
      const next = await api.aiSaveProvider({
        id: formId,
        name: formName.trim(),
        baseUrl: formBaseUrl.trim(),
        apiKey: formId ? (formKey.trim() ? formKey.trim() : null) : formKey.trim() || null
      });
      settings = next;
      formOpen = false;
      aiAssistant.notifySettingsChanged();
      toast.success(t("AI 供应商已保存"));
      if (!formId) {
        const created = next.providers.find((provider) => !knownIds.has(provider.id));
        if (created) openModelManager(created);
      }
      void loadSettings(false);
    } catch (error) {
      formError = errorText(error);
    } finally {
      savingProvider = false;
    }
  }

  async function removeProvider(provider: AiProviderView) {
    if (deletingProviderId) return;
    if (!window.confirm(t("确定删除供应商「{0}」？它的 API Key 也会一起删除。", [provider.name]))) {
      return;
    }
    deletingProviderId = provider.id;
    try {
      settings = await api.aiDeleteProvider(provider.id);
      if (modelProviderId === provider.id) modelProviderId = null;
      if (formOpen && formId === provider.id) formOpen = false;
      aiAssistant.notifySettingsChanged();
      toast.success(t("AI 供应商已删除"));
    } catch (error) {
      toast.error(errorText(error), t("删除失败"));
    } finally {
      deletingProviderId = null;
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

  // ---------- 模型列表 ----------
  function openModelManager(provider: AiProviderView) {
    modelProviderId = provider.id;
    fetchedModels = [];
    modelSearch = "";
    modelsError = "";
    selectedModels = Object.fromEntries(provider.models.map((model) => [model.id, true]));
    void fetchProviderModels(provider.id, false);
  }

  async function fetchProviderModels(providerId: string, initial: boolean) {
    modelsLoading = true;
    modelsError = "";
    if (initial) fetchedModels = [];
    try {
      const list = await api.aiFetchModels(providerId);
      if (modelProviderId !== providerId) return;
      fetchedModels = list;
    } catch (error) {
      if (modelProviderId === providerId) modelsError = errorText(error);
    } finally {
      if (modelProviderId === providerId) modelsLoading = false;
    }
  }

  function toggleAllVisible(flag: boolean) {
    const next = { ...selectedModels };
    for (const model of flag ? filteredModels : fetchedModels) {
      next[model.id] = flag;
    }
    selectedModels = next;
  }

  async function saveProviderModels() {
    if (!modelProviderId || savingModels) return;
    if (fetchedModels.length === 0) {
      modelsError = t("模型列表为空，无法保存");
      return;
    }
    savingModels = true;
    modelsError = "";
    const providerId = modelProviderId;
    try {
      const models = fetchedModels.filter((model) => selectedModels[model.id]);
      const next = await api.aiSaveModels(providerId, models);
      settings = next;
      const provider = next.providers.find((item) => item.id === providerId);
      if (provider) {
        toast.success(t("已为「{0}」保存 {1} 个模型", [provider.name, provider.models.length]));
      }
      aiAssistant.notifySettingsChanged();
      modelProviderId = null;
    } catch (error) {
      modelsError = errorText(error);
    } finally {
      savingModels = false;
    }
  }

  // ---------- 对话 ----------
  function startNewConversation() {
    conversation = null;
    chatError = "";
    showHistory = false;
    aiAssistant.tab = "chat";
    void focusInput();
  }

  async function focusInput() {
    await tick();
    if (aiAssistant.open && aiAssistant.tab === "chat" && inputEl) {
      inputEl.focus({ preventScroll: true });
      inputEl.setSelectionRange(inputEl.value.length, inputEl.value.length);
    }
  }

  async function send(textOverride?: string) {
    const text = (textOverride ?? aiAssistant.draft).trim();
    if (!text || sending) return;
    if (!settings?.activeModel) {
      chatError = t("请先在「模型与设置」中填写供应商、拉取模型并选择一个模型。");
      aiAssistant.tab = "settings";
      return;
    }
    sending = true;
    pendingText = text;
    chatError = "";
    aiAssistant.draft = "";
    try {
      const result = await api.aiSendMessage({
        conversationId: conversation?.id ?? null,
        model: settings.activeModel,
        text
      });
      conversation = result.conversation;
      aiAssistant.notifyMutated();
      void loadConversations();
      void loadSettings(false);
    } catch (error) {
      chatError = errorText(error);
      aiAssistant.draft = text;
    } finally {
      sending = false;
      pendingText = "";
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
      showHistory = false;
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
      if (conversation?.id === id) conversation = null;
      toast.success(t("对话已删除"));
    } catch (error) {
      toast.error(errorText(error), t("删除失败"));
    }
  }

  function useSuggestion(text: string) {
    aiAssistant.draft = text;
    void focusInput();
  }

  $effect(() => {
    const tickValue = aiAssistant.prefillTick;
    if (tickValue === lastPrefillTick) return;
    lastPrefillTick = tickValue;
    if (!aiAssistant.open) return;
    untrack(() => {
      aiAssistant.tab = "chat";
      showHistory = false;
      chatError = "";
      void focusInput();
    });
  });

  $effect(() => {
    const count = conversation?.messages.length ?? 0;
    const pending = sending;
    if (!aiAssistant.open || aiAssistant.tab !== "chat") return;
    if (count === 0 && !pending && !showHistory) {
      // 打开空对话时只聚焦输入框，不滚动消息区。
    }
    untrack(() => {
      void tick().then(() => {
        if (messagesEl) messagesEl.scrollTop = messagesEl.scrollHeight;
      });
    });
  });

  function handleWindowKeydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || !aiAssistant.open) return;
    const modalOpen =
      typeof document !== "undefined" && document.querySelector(".modal-layer") !== null;
    if (!modalOpen) aiAssistant.close();
  }
</script>

<svelte:window onkeydown={handleWindowKeydown} />

{#if aiAssistant.open}
  <div class="ai-layer" role="presentation">
    <button
      class="ai-backdrop"
      aria-label={t("关闭")}
      onclick={() => aiAssistant.close()}
    ></button>
    <div class="ai-drawer" role="dialog" aria-modal="true" aria-label={t("AI 助手")}>
      <header class="ai-head">
        <div class="ai-head-title">
          <span class="ai-badge"><Icon name="spark" size={17} /></span>
          <div>
            <h2>{t("AI 助手")}</h2>
            <p>{t("读取启动器数据、修改配置、搜索与推荐 Mod")}</p>
          </div>
        </div>
        <button
          class="btn-icon"
          onclick={() => aiAssistant.close()}
          title={t("关闭")}
          aria-label={t("关闭")}
        >
          <Icon name="x" size={18} />
        </button>
      </header>

      <div class="ai-tabs" role="tablist" aria-label={t("AI 助手页面")}>
        <button
          class={`ai-tab${aiAssistant.tab === "chat" ? " active" : ""}`}
          role="tab"
          aria-selected={aiAssistant.tab === "chat"}
          onclick={() => (aiAssistant.tab = "chat")}
        >
          <Icon name="spark" size={14} />{t("对话")}
        </button>
        <button
          class={`ai-tab${aiAssistant.tab === "settings" ? " active" : ""}`}
          role="tab"
          aria-selected={aiAssistant.tab === "settings"}
          onclick={() => (aiAssistant.tab = "settings")}
        >
          <Icon name="settings" size={14} />{t("模型与设置")}
        </button>
        <button class="btn btn-sm ai-new" onclick={startNewConversation} title={t("新对话")}>
          <Icon name="plus" size={14} />{t("新对话")}
        </button>
      </div>

      {#if aiAssistant.tab === "chat"}
        <div class="ai-chat">
          {#if settingsLoading && !settings}
            <div class="ai-status">
              <span class="spinner" style="width:16px;height:16px;"></span>{t("正在读取 AI 设置…")}
            </div>
          {:else if settingsError && !settings}
            <div class="notice-strip danger">
              <Icon name="alert" size={16} /><span>{settingsError}</span>
              <button class="btn btn-sm" onclick={() => void loadSettings()}>{t("重试")}</button>
            </div>
          {:else if !settings}
            <div class="ai-empty">
              <div class="empty-icon"><Icon name="spark" size={24} /></div>
              <h3>{t("AI 设置暂时不可用")}</h3>
              <button class="btn btn-primary" onclick={() => void loadSettings()}>
                {t("重试")}
              </button>
            </div>
          {:else}
            <div class="ai-chat-toolbar">
              {#if allModels.length > 0}
                <div class="ai-model-select">
                  <Select
                    variant="mini"
                    ariaLabel={t("当前模型")}
                    value={settings.activeModel ?? ""}
                    options={activeModelOptions}
                    onValueChange={(value) => void setActiveModel(value)}
                  />
                </div>
              {:else}
                <button
                  class="btn btn-sm btn-primary"
                  type="button"
                  onclick={() => (aiAssistant.tab = "settings")}
                >
                  <Icon name="settings" size={14} />{t("配置 AI 模型")}
                </button>
              {/if}
              <button
                class={`btn btn-sm${showHistory ? " active" : ""}`}
                type="button"
                onclick={() => (showHistory = !showHistory)}
                title={t("历史对话")}
              >
                <Icon name="clock" size={14} />{t("历史")}
                {#if conversations.length > 0}<span class="tag">{conversations.length}</span>{/if}
              </button>
            </div>
            {#if allModels.length === 0}
              <div class="notice-strip" style="margin:0;">
                <Icon name="info" size={15} />
                <span>{t("还没有可用的模型，请先点击「配置 AI 模型」添加供应商并保存模型；输入框里的内容会保留。")}</span>
              </div>
            {/if}

            {#if showHistory}
              <div class="ai-history">
                {#if conversations.length === 0}
                  <p class="ai-muted">{t("还没有历史对话。")}</p>
                {:else}
                  {#each conversations as item (item.id)}
                    <div class={`ai-history-row${conversation?.id === item.id ? " active" : ""}`}>
                      <button class="ai-history-open" onclick={() => void openConversation(item.id)}>
                        <strong>{item.title}</strong>
                        <small>{relativeTime(item.updatedAt)} · {t("{0} 条消息", [item.messageCount])}</small>
                      </button>
                      <button
                        class="btn-icon danger"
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
            {:else}
              <div class="ai-messages" bind:this={messagesEl}>
                {#if !conversation || conversation.messages.length === 0}
                  <div class="ai-welcome">
                    <div class="ai-greeting">
                      <span class="ai-badge small"><Icon name="spark" size={14} /></span>
                      <div>
                        <strong>{t("你好，我是花际启动器的 AI 助手")}</strong>
                        <p>{t("我能读取实例、Mod、存档、统计与日志，也能按你的要求修改启动器设置。")}</p>
                      </div>
                    </div>
                    <div class="ai-suggestions">
                      {#each suggestions as suggestion (suggestion)}
                        <button type="button" class="ai-suggestion" onclick={() => useSuggestion(suggestion)}>
                          {suggestion}
                        </button>
                      {/each}
                    </div>
                    <p class="ai-muted small">
                      {t("当前模型：{0}", [activeModelLabel])}
                    </p>
                  </div>
                {/if}
                {#each conversation?.messages ?? [] as message (message.id)}
                  {#if message.role === "user"}
                    <div class="ai-msg user">
                      <div class="ai-bubble">{message.content}</div>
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
                        <div class="ai-bubble">{message.content}</div>
                      </div>
                    </div>
                  {/if}
                {/each}
                {#if sending}
                  <div class="ai-msg user">
                    <div class="ai-bubble">{pendingText}</div>
                  </div>
                  <div class="ai-msg assistant">
                    <div class="ai-avatar"><Icon name="spark" size={13} /></div>
                    <div class="ai-msg-body">
                      <div class="ai-bubble ai-typing">
                        <span class="spinner" style="width:13px;height:13px;"></span>
                        {t("AI 正在思考并调用工具…")}
                      </div>
                    </div>
                  </div>
                {/if}
              </div>
              {#if chatError}
                <div class="notice-strip danger ai-chat-error">
                  <Icon name="alert" size={15} /><span>{chatError}</span>
                  {#if aiAssistant.draft.trim()}
                    <button class="btn btn-sm" onclick={() => void send()} disabled={sending}>
                      {t("重试")}
                    </button>
                  {/if}
                </div>
              {/if}
              <div class="ai-composer">
                <textarea
                  class="input ai-input"
                  rows="2"
                  placeholder={t("问问 AI…（Enter 发送，Shift+Enter 换行）")}
                  aria-label={t("发送给 AI 的内容")}
                  bind:value={aiAssistant.draft}
                  bind:this={inputEl}
                  onkeydown={handleKeydown}
                  disabled={sending}
                ></textarea>
                <button
                  class="btn btn-primary ai-send"
                  onclick={() => void send()}
                  disabled={sending || !aiAssistant.draft.trim()}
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
            {/if}
          {/if}
        </div>
      {:else}
        <div class="ai-settings">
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
            <section class="ai-section">
              <div class="ai-section-head">
                <div>
                  <h3>{t("当前模型")}</h3>
                  <p>{t("对话、Mod 推荐与 AI 翻译都会默认使用这个模型。")}</p>
                </div>
              </div>
              <Select
                ariaLabel={t("当前模型")}
                value={settings.activeModel ?? ""}
                options={activeModelOptions}
                onValueChange={(value) => void setActiveModel(value)}
              />
              {#if chatError && !settings.activeModel}
                <p class="ai-warning">{chatError}</p>
              {/if}
            </section>

            <section class="ai-section">
              <div class="ai-section-head">
                <div>
                  <h3>{t("AI 供应商")}</h3>
                  <p>{t("支持兼容 OpenAI 的接口：接口地址以 /v1 结尾，例如本地网关 http://127.0.0.1:3425/v1。")}</p>
                </div>
                <button class="btn btn-sm btn-primary" onclick={() => openForm()}>
                  <Icon name="plus" size={14} />{t("添加供应商")}
                </button>
              </div>

              {#if formOpen}
                <div class="ai-form">
                  <label class="field-label" for="ai-provider-name">{t("名称")}</label>
                  <input
                    id="ai-provider-name"
                    class="input"
                    type="text"
                    placeholder={t("例如：本地网关、在线供应商")}
                    bind:value={formName}
                  />
                  <label class="field-label" for="ai-provider-url">{t("接口地址（Base URL）")}</label>
                  <input
                    id="ai-provider-url"
                    class="input"
                    type="text"
                    placeholder="http://127.0.0.1:3425/v1"
                    bind:value={formBaseUrl}
                  />
                  <label class="field-label" for="ai-provider-key">{t("API Key")}</label>
                  <input
                    id="ai-provider-key"
                    class="input"
                    type="password"
                    autocomplete="off"
                    placeholder={formId ? t("留空保持不变") : t("本地网关没有密钥时留空即可")}
                    bind:value={formKey}
                  />
                  {#if formError}
                    <div class="notice-strip danger" style="margin-top:10px;">
                      <Icon name="alert" size={15} /><span>{formError}</span>
                    </div>
                  {/if}
                  <div class="ai-form-actions">
                    <button class="btn btn-sm" onclick={closeForm} disabled={savingProvider}>
                      {t("取消")}
                    </button>
                    <button
                      class="btn btn-sm btn-primary"
                      onclick={() => void saveProvider()}
                      disabled={savingProvider}
                    >
                      {#if savingProvider}<span class="spinner" style="width:12px;height:12px;"></span>{/if}
                      <Icon name="save" size={14} />{t("保存供应商")}
                    </button>
                  </div>
                </div>
              {/if}

              {#if settings.providers.length === 0}
                <p class="ai-muted">
                  {t("还没有供应商。点击「添加供应商」开始配置；保存后会自动拉取可用模型。")}
                </p>
              {:else}
                {#each settings.providers as provider (provider.id)}
                  <div class="ai-provider">
                    <div class="ai-provider-main">
                      <div class="ai-provider-title">
                        <strong>{provider.name}</strong>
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
                      <button class="btn btn-sm" onclick={() => openModelManager(provider)}>
                        <Icon name="refresh" size={13} />{t("拉取与选择模型")}
                      </button>
                      <button class="btn btn-sm" onclick={() => openForm(provider)}>
                        <Icon name="edit" size={13} />{t("编辑")}
                      </button>
                      <button
                        class="btn btn-sm btn-danger"
                        onclick={() => void removeProvider(provider)}
                        disabled={deletingProviderId === provider.id}
                      >
                        {t("删除")}
                      </button>
                    </div>
                    {#if provider.models.length > 0}
                      <div class="ai-model-chips">
                        {#each provider.models as model (model.id)}
                          <span class="tag" title={model.id}>
                            {model.name || model.id}
                            {#if model.contextLength}<small> · {formatContext(model.contextLength)}</small>{/if}
                          </span>
                        {/each}
                      </div>
                    {/if}

                    {#if modelProviderId === provider.id}
                      <div class="ai-model-manager">
                        <div class="ai-model-head">
                          <span class="muted">{t("勾选要保存的模型；对话、推荐与翻译只能使用已保存的模型。")}</span>
                          <div class="ai-model-actions">
                            <button
                              class="btn btn-sm"
                              onclick={() => toggleAllVisible(true)}
                              disabled={modelsLoading || filteredModels.length === 0}
                            >{t("全选当前")}</button>
                            <button
                              class="btn btn-sm"
                              onclick={() => toggleAllVisible(false)}
                              disabled={modelsLoading || fetchedModels.length === 0}
                            >{t("清空")}</button>
                            <button
                              class="btn btn-sm btn-primary"
                              onclick={() => void saveProviderModels()}
                              disabled={modelsLoading || savingModels || fetchedModels.length === 0}
                            >
                              {#if savingModels}<span class="spinner" style="width:12px;height:12px;"></span>{/if}
                              {t("保存所选（{0}）", [selectedCount])}
                            </button>
                            <button
                              class="btn btn-sm"
                              onclick={() => (modelProviderId = null)}
                              disabled={savingModels}
                            >{t("收起")}</button>
                          </div>
                        </div>
                        <div class="ai-model-search">
                          <div class="ai-search-wrap">
                            <Icon name="search" size={14} />
                            <input
                              class="input"
                              type="search"
                              placeholder={t("搜索模型 ID 或名称…")}
                              aria-label={t("搜索模型")}
                              bind:value={modelSearch}
                            />
                          </div>
                          <button
                            class="btn btn-sm"
                            onclick={() => void fetchProviderModels(provider.id, false)}
                            disabled={modelsLoading}
                          >
                            {modelsLoading ? t("正在获取…") : t("重新获取")}
                          </button>
                        </div>
                        {#if modelsError}
                          <div class="notice-strip danger" style="margin-top:8px;">
                            <Icon name="alert" size={15} /><span>{modelsError}</span>
                          </div>
                        {/if}
                        {#if modelsLoading && fetchedModels.length === 0}
                          <div class="ai-status">
                            <span class="spinner" style="width:14px;height:14px;"></span>{t("正在从供应商拉取模型列表…")}
                          </div>
                        {:else if fetchedModels.length === 0}
                          <p class="ai-muted">
                            {t("没有获取到模型。检查接口地址与 API Key 后重新获取。")}
                          </p>
                        {:else}
                          <div class="ai-model-list">
                            {#each filteredModels as model (model.id)}
                              <label class="ai-model-row">
                                <input
                                  type="checkbox"
                                  checked={Boolean(selectedModels[model.id])}
                                  onchange={() =>
                                    (selectedModels = {
                                      ...selectedModels,
                                      [model.id]: !selectedModels[model.id]
                                    })}
                                />
                                <span class="ai-model-name">
                                  <strong>{model.name || model.id}</strong>
                                  {#if model.name && model.name !== model.id}<small>{model.id}</small>{/if}
                                </span>
                                {#if model.contextLength}
                                  <span class="tag">{formatContext(model.contextLength)}</span>
                                {/if}
                              </label>
                            {/each}
                            {#if filteredModels.length === 0}
                              <p class="ai-muted">{t("没有匹配「{0}」的模型。", [modelSearch])}</p>
                            {/if}
                          </div>
                        {/if}
                      </div>
                    {/if}
                  </div>
                {/each}
              {/if}
            </section>

            <p class="ai-footnote">
              <Icon name="lock" size={13} />
              {t("API Key 使用 Windows 凭据保护（DPAPI）加密保存在本机，不会写入日志或显示在界面。")}
            </p>
          {/if}
        </div>
      {/if}
    </div>
  </div>
{/if}

<style>
  .ai-layer {
    position: fixed;
    inset: 0;
    z-index: 120;
    pointer-events: none;
  }

  .ai-backdrop {
    position: absolute;
    inset: 0;
    border: none;
    background: rgba(4, 7, 13, 0.42);
    backdrop-filter: blur(2px);
    pointer-events: auto;
    animation: ai-fade 0.18s ease both;
  }

  .ai-drawer {
    position: absolute;
    top: 40px;
    right: 0;
    bottom: 0;
    display: flex;
    flex-direction: column;
    width: min(470px, 100vw);
    border-left: 1px solid var(--border);
    background:
      radial-gradient(ellipse 90% 30% at 100% 0%, rgba(var(--accent-rgb), 0.1), transparent 70%),
      linear-gradient(165deg, #131b28, #0e141e 62%, #0b1017);
    box-shadow: -22px 0 60px rgba(0, 0, 0, 0.45);
    pointer-events: auto;
    animation: ai-slide 0.24s var(--ease-out) both;
  }

  :global(html[data-theme="light"]) .ai-drawer {
    background:
      radial-gradient(ellipse 90% 30% at 100% 0%, rgba(var(--accent-rgb), 0.1), transparent 70%),
      linear-gradient(165deg, #ffffff, #f4f7fc 62%, #eef2f9);
  }

  @keyframes ai-fade {
    from {
      opacity: 0;
    }
    to {
      opacity: 1;
    }
  }

  @keyframes ai-slide {
    from {
      transform: translateX(24px);
      opacity: 0;
    }
    to {
      transform: translateX(0);
      opacity: 1;
    }
  }

  .ai-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 14px;
    padding: 18px 18px 12px;
  }

  .ai-head-title {
    display: flex;
    align-items: center;
    gap: 11px;
    min-width: 0;
  }

  .ai-badge {
    display: grid;
    flex: 0 0 auto;
    place-items: center;
    width: 36px;
    height: 36px;
    border: 1px solid rgba(var(--accent-rgb), 0.35);
    border-radius: 11px;
    background: rgba(var(--accent-rgb), 0.12);
    color: var(--accent);
  }

  .ai-badge.small {
    width: 30px;
    height: 30px;
    border-radius: 9px;
  }

  .ai-head h2 {
    margin: 0;
    font-size: 17px;
    font-weight: 650;
    letter-spacing: -0.02em;
  }

  .ai-head p {
    margin: 3px 0 0;
    color: var(--muted);
    font-size: 11.5px;
  }

  .ai-tabs {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 0 18px 12px;
    border-bottom: 1px solid var(--border);
  }

  .ai-tab {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 7px 12px;
    border: 1px solid transparent;
    border-radius: 9px;
    background: transparent;
    color: var(--muted);
    font-size: 12.5px;
    cursor: pointer;
  }

  .ai-tab:hover {
    color: var(--text);
    background: rgba(255, 255, 255, 0.05);
  }

  .ai-tab.active {
    border-color: rgba(var(--accent-rgb), 0.32);
    background: rgba(var(--accent-rgb), 0.12);
    color: var(--text);
    font-weight: 620;
  }

  .ai-new {
    margin-left: auto;
  }

  .ai-chat {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    padding: 12px 16px 16px;
    gap: 10px;
  }

  .ai-chat-toolbar {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .ai-model-select {
    flex: 1;
    min-width: 0;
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

  .ai-empty {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 24px 18px;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.6;
    text-align: center;
  }

  .ai-empty h3 {
    margin: 4px 0 0;
    color: var(--text);
    font-size: 15px;
    font-weight: 620;
  }

  .ai-empty p {
    max-width: 340px;
    margin: 0 0 8px;
  }

  .ai-messages {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 12px;
    min-height: 0;
    overflow-y: auto;
    padding: 4px 4px 8px 0;
  }

  .ai-welcome {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 10px 2px;
  }

  .ai-greeting {
    display: flex;
    align-items: flex-start;
    gap: 9px;
  }

  .ai-greeting strong {
    color: var(--text);
    font-size: 13.5px;
    font-weight: 620;
  }

  .ai-greeting p {
    margin: 4px 0 0;
    color: var(--muted);
    font-size: 11.5px;
    line-height: 1.6;
  }

  .ai-suggestions {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .ai-suggestion {
    padding: 8px 11px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface-soft);
    color: var(--muted);
    font-size: 12px;
    text-align: left;
    cursor: pointer;
    transition: border-color 0.16s ease, color 0.16s ease, background 0.16s ease;
  }

  .ai-suggestion:hover {
    border-color: rgba(var(--accent-rgb), 0.36);
    background: rgba(var(--accent-rgb), 0.07);
    color: var(--text);
  }

  .ai-msg {
    display: flex;
    gap: 8px;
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
    width: 26px;
    height: 26px;
    margin-top: 2px;
    border: 1px solid rgba(var(--accent-rgb), 0.3);
    border-radius: 8px;
    background: rgba(var(--accent-rgb), 0.1);
    color: var(--accent);
  }

  .ai-msg-body {
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-width: 0;
    max-width: calc(100% - 34px);
  }

  .ai-bubble {
    padding: 9px 12px;
    border: 1px solid var(--border);
    border-radius: 12px;
    background: var(--surface-soft);
    color: var(--text);
    font-size: 12.5px;
    line-height: 1.65;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
  }

  .ai-msg.user .ai-bubble {
    max-width: 88%;
    border-color: rgba(var(--accent-rgb), 0.3);
    background: rgba(var(--accent-rgb), 0.14);
  }

  .ai-typing {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    color: var(--muted);
  }

  .ai-tools {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }

  .ai-tools .tag {
    gap: 4px;
    font-size: 10.5px;
  }

  .ai-chat-error {
    margin: 0;
    flex-wrap: wrap;
  }

  .ai-composer {
    display: flex;
    align-items: flex-end;
    gap: 8px;
  }

  .ai-input {
    flex: 1;
    min-height: 62px;
    max-height: 150px;
    padding: 10px 12px;
    resize: vertical;
    font-size: 12.5px;
    line-height: 1.55;
  }

  .ai-send {
    flex: 0 0 auto;
    min-height: 40px;
  }

  .ai-history {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 7px;
    min-height: 0;
    overflow-y: auto;
    padding-right: 2px;
  }

  .ai-history-row {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px;
    border: 1px solid var(--border);
    border-radius: 11px;
    background: var(--surface-soft);
  }

  .ai-history-row.active {
    border-color: rgba(var(--accent-rgb), 0.4);
    background: rgba(var(--accent-rgb), 0.08);
  }

  .ai-history-open {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
    padding: 6px 8px;
    border: none;
    background: transparent;
    color: inherit;
    text-align: left;
    cursor: pointer;
  }

  .ai-history-open strong {
    overflow: hidden;
    color: var(--text);
    font-size: 12.5px;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .ai-history-open small {
    color: var(--muted-2);
    font-size: 10.5px;
  }

  .ai-settings {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 16px;
    min-height: 0;
    overflow-y: auto;
    padding: 14px 16px 18px;
  }

  .ai-section {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .ai-section-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 10px;
  }

  .ai-section-head h3 {
    margin: 0;
    color: var(--text);
    font-size: 13px;
    font-weight: 620;
  }

  .ai-section-head p {
    margin: 3px 0 0;
    color: var(--muted);
    font-size: 11px;
    line-height: 1.55;
  }

  .ai-form {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 12px;
    border: 1px solid var(--border);
    border-radius: 12px;
    background: var(--surface-soft);
  }

  .ai-form .input {
    min-height: 38px;
    margin-bottom: 8px;
    font-size: 12.5px;
  }

  .ai-form-actions {
    display: flex;
    justify-content: flex-end;
    gap: 7px;
    margin-top: 4px;
  }

  .ai-provider {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    border: 1px solid var(--border);
    border-radius: 12px;
    background: var(--surface-soft);
  }

  .ai-provider-main {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .ai-provider-title {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 7px;
  }

  .ai-provider-title strong {
    color: var(--text);
    font-size: 13px;
    font-weight: 620;
  }

  .ai-provider code {
    overflow: hidden;
    color: var(--muted);
    font-size: 11px;
    text-overflow: ellipsis;
    white-space: nowrap;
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
  }

  .ai-model-chips .tag {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .ai-model-manager {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-top: 2px;
    padding-top: 10px;
    border-top: 1px solid var(--border);
  }

  .ai-model-head {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .ai-model-head .muted {
    font-size: 11px;
    line-height: 1.5;
  }

  .ai-model-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .ai-model-search {
    display: flex;
    gap: 6px;
  }

  .ai-search-wrap {
    position: relative;
    display: flex;
    flex: 1;
    align-items: center;
    min-width: 0;
  }

  .ai-search-wrap :global(svg) {
    position: absolute;
    left: 10px;
    color: var(--muted-2);
    pointer-events: none;
  }

  .ai-search-wrap .input {
    min-height: 34px;
    padding-left: 30px;
    font-size: 12px;
  }

  .ai-model-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: 240px;
    overflow-y: auto;
    padding: 4px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: rgba(5, 8, 14, 0.28);
  }

  .ai-model-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 7px;
    border-radius: 7px;
    cursor: pointer;
  }

  .ai-model-row:hover {
    background: rgba(var(--accent-rgb), 0.08);
  }

  .ai-model-row input[type="checkbox"] {
    flex: 0 0 auto;
    accent-color: var(--accent);
  }

  .ai-model-name {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  .ai-model-name strong {
    overflow: hidden;
    color: var(--text);
    font-size: 12px;
    font-weight: 550;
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

  .ai-muted {
    margin: 0;
    color: var(--muted);
    font-size: 11.5px;
    line-height: 1.55;
  }

  .ai-muted.small {
    font-size: 10.5px;
    color: var(--muted-2);
  }

  .ai-warning {
    margin: 2px 0 0;
    color: var(--danger, #e37c7c);
    font-size: 11.5px;
    line-height: 1.5;
  }

  .ai-footnote {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    margin: 0;
    color: var(--muted-2);
    font-size: 10.5px;
    line-height: 1.5;
  }

  .ai-footnote :global(svg) {
    flex: 0 0 auto;
    margin-top: 1px;
  }
</style>
