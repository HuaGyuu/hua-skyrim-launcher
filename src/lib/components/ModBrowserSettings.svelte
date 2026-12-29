<script lang="ts">
  import type { ModBrowserSettings } from "../types";
  import { api, errorText } from "../api";
  import { i18n, t } from "../i18n.svelte";
  import { toast } from "../toast.svelte";
  import Icon from "./Icon.svelte";
  import Select from "./Select.svelte";

  type Props = {
    settings: ModBrowserSettings;
    onSaved: (settings: ModBrowserSettings) => void;
  };
  let { settings, onSaved }: Props = $props();

  let translationEnabled = $state(true);
  let translationEngine = $state("microsoft");
  let translationTarget = $state("app");
  let autoTranslateList = $state(false);
  let autoTranslateDetail = $state(false);
  let microsoftRegion = $state("");
  let nexusKey = $state("");
  let microsoftKey = $state("");
  let deeplKey = $state("");
  let saving = $state(false);
  let testingTranslation = $state(false);
  let clearingCache = $state(false);
  let current = $state<ModBrowserSettings>(settings);

  $effect(() => {
    current = settings;
    translationEnabled = settings.translationEnabled;
    translationEngine = settings.translationEngine;
    translationTarget = settings.translationTarget;
    autoTranslateList = settings.autoTranslateList;
    autoTranslateDetail = settings.autoTranslateDetail;
    microsoftRegion = settings.microsoftRegion;
  });

  function effectiveTarget(): string {
    if (translationTarget !== "app") return translationTarget;
    return i18n.locale === "zh" ? "zh-Hans" : "en-US";
  }

  async function save(showToast = true): Promise<boolean> {
    if (saving) return false;
    saving = true;
    try {
      const updated = await api.saveModBrowserSettings({
        downloadDir: current.downloadDir ?? null,
        autoEnable: current.autoEnable,
        translationEnabled,
        translationEngine,
        translationTarget,
        autoTranslateList,
        autoTranslateDetail,
        nexusApiKey: nexusKey.trim() || null,
        microsoftApiKey: microsoftKey.trim() || null,
        microsoftRegion,
        deeplApiKey: deeplKey.trim() || null
      });
      nexusKey = "";
      microsoftKey = "";
      deeplKey = "";
      current = updated;
      onSaved(updated);
      if (showToast) toast.success(t("Mod 浏览设置已保存"));
      return true;
    } catch (error) {
      toast.error(errorText(error), t("保存失败"));
      return false;
    } finally {
      saving = false;
    }
  }

  async function testTranslation() {
    if (testingTranslation) return;
    const ok = await save(false);
    if (!ok) return;
    testingTranslation = true;
    try {
      const result = await api.translateTest(translationEngine, effectiveTarget());
      toast.success(
        t("测试译文：{0}", [result || "—"]),
        t("翻译连接成功")
      );
    } catch (error) {
      toast.error(errorText(error), t("翻译连接失败"));
    } finally {
      testingTranslation = false;
    }
  }

  async function clearSecret(kind: "nexus" | "microsoft" | "microsoft_region" | "deepl") {
    try {
      const updated = await api.clearModBrowserSecret(kind);
      current = updated;
      if (kind === "nexus") nexusKey = "";
      onSaved(updated);
      toast.success(t("已清除保存的密钥"));
    } catch (error) {
      toast.error(errorText(error), t("清除失败"));
    }
  }

  async function openApiKeyPage() {
    try {
      await api.nexusOpenApiKeyPage();
    } catch (error) {
      toast.error(errorText(error), t("无法打开浏览器"));
    }
  }

  async function clearCache() {
    if (clearingCache) return;
    clearingCache = true;
    try {
      await api.clearTranslationCache();
      toast.success(t("翻译缓存已清除"));
    } catch (error) {
      toast.error(errorText(error), t("清除失败"));
    } finally {
      clearingCache = false;
    }
  }
</script>

<div class="browser-settings">
  <section class="panel panel-pad">
    <div class="section-title">
      <h3>{t("Nexus API Key")}</h3>
      <div class="section-actions">
        <button
          class="btn btn-sm"
          onclick={() => void openApiKeyPage()}
          title={t("在浏览器打开 Nexus 的 API Keys 设置页（查看或申请个人 API Key）")}
        >
          <Icon name="globe" size={14} />{t("前往申请 API Key")}
        </button>
        <span class="tag" class:success={current.hasNexusKey} class:gold={!current.hasNexusKey}>
          {current.hasNexusKey ? t("已保存") : t("未配置")}
        </span>
      </div>
    </div>
    <p class="hint">
      {t("用于读取 Mod 文件列表和 Nexus 声明的前置依赖，以便检测实例中是否已导入；搜索与详情可以匿名使用。密钥会使用 Windows 凭据保护保存在本机。")}
    </p>
    <div class="form-row">
      <label class="field-label" for="nexus-api-key">{t("Nexus API Key")}</label>
      <input
        id="nexus-api-key"
        class="input"
        type="password"
        autocomplete="off"
        placeholder={current.hasNexusKey
          ? t("已保存 {0}，留空保持不变", [current.nexusKeyHint ?? ""])
          : t("粘贴你的 Personal API Key")}
        bind:value={nexusKey}
      />
    </div>
    {#if current.hasNexusKey}
      <div class="row-actions" style="margin-top: 10px;">
        <button class="btn btn-sm" onclick={() => void clearSecret("nexus")}>
          {t("清除 Nexus API Key")}
        </button>
      </div>
    {/if}
  </section>

  <section class="panel panel-pad">
    <div class="section-title">
      <h3>{t("翻译")}</h3>
      <span class="tag" class:success={current.translationUsage.microsoft + current.translationUsage.deepl > 0}>
        {t("本月已翻译 {0} 字符", [
          (current.translationUsage.microsoft + current.translationUsage.deepl).toLocaleString()
        ])}
      </span>
    </div>
    <label class="check-row">
      <input type="checkbox" bind:checked={translationEnabled} />
      <span><strong>{t("启用翻译")}</strong></span>
    </label>
    <div class="two-cols">
      <div class="form-row">
        <label class="field-label" for="translate-engine">{t("翻译引擎")}</label>
        <Select
          id="translate-engine"
          variant="input"
          ariaLabel={t("翻译引擎")}
          bind:value={translationEngine}
          options={[
            { value: "microsoft", label: t("Microsoft 翻译（免登录免费，推荐）") },
            { value: "deepl", label: t("DeepL API（Free 50 万字符/月）") }
          ]}
        />
      </div>
      <div class="form-row">
        <label class="field-label" for="translate-target">{t("目标语言")}</label>
        <Select
          id="translate-target"
          variant="input"
          ariaLabel={t("目标语言")}
          bind:value={translationTarget}
          options={[
            { value: "app", label: t("跟随软件语言") },
            { value: "zh-Hans", label: t("简体中文") },
            { value: "en-US", label: "English" },
            { value: "ja", label: "日本語" },
            { value: "ko", label: "한국어" }
          ]}
        />
      </div>
    </div>

    {#if translationEngine === "microsoft"}
      <div class="two-cols">
        <div class="form-row">
          <label class="field-label" for="ms-key">{t("微软翻译 API Key（可选）")}</label>
          <input
            id="ms-key"
            class="input"
            type="password"
            autocomplete="off"
            placeholder={current.hasMicrosoftKey
              ? t("已保存 {0}，留空保持不变", [current.microsoftKeyHint ?? ""])
              : t("Azure Translator 资源的 Key")}
            bind:value={microsoftKey}
          />
        </div>
        <div class="form-row">
          <label class="field-label" for="ms-region">{t("Azure 区域（Region，可选）")}</label>
          <input
            id="ms-region"
            class="input"
            type="text"
            placeholder="eastasia"
            bind:value={microsoftRegion}
          />
        </div>
      </div>
      <p class="hint">
        {t("Microsoft 翻译免登录即可使用（使用 Microsoft Edge 的网页翻译端点，免费但不保证额度）；填写了 Azure Translator 的 API Key 和 Region 时会优先使用 Azure 官方 F0 免费档（200 万字符/月）。也可以改用 DeepL API Free。")}
      </p>
    {:else}
      <div class="form-row">
        <label class="field-label" for="deepl-key">{t("DeepL API Key")}</label>
        <input
          id="deepl-key"
          class="input"
          type="password"
          autocomplete="off"
          placeholder={current.hasDeeplKey
            ? t("已保存 {0}，留空保持不变", [current.deeplKeyHint ?? ""])
            : t("粘贴 DeepL API Key（Free 账号的 Key 通常以 :fx 结尾）")}
          bind:value={deeplKey}
        />
      </div>
      <p class="hint">
        {t("DeepL API Free 每月可免费翻译 50 万字符，注册账号后即可在 DeepL 控制台生成 API Key，不需要绑定信用卡。")}
      </p>
    {/if}

    <label class="check-row">
      <input type="checkbox" bind:checked={autoTranslateList} />
      <span>
        <strong>{t("自动翻译 Mod 列表中的名称与简介")}</strong>
        <small>{t("进入或刷新 Mod 列表时自动翻译当前页；名称仍保留原文，简介可在原文与译文间切换。")}</small>
      </span>
    </label>
    <label class="check-row">
      <input type="checkbox" bind:checked={autoTranslateDetail} />
      <span>
        <strong>{t("打开 Mod 详情时自动翻译名称与介绍")}</strong>
        <small>{t("介绍通常较长，关闭时只在点击「翻译」按钮后才发送给翻译引擎。")}</small>
      </span>
    </label>
    <div class="row-actions">
      <button class="btn btn-sm" onclick={() => void testTranslation()} disabled={testingTranslation || saving}>
        {#if testingTranslation}<span class="spinner" style="width:12px;height:12px;"></span>{/if}
        <Icon name="spark" size={14} />{t("测试翻译")}
      </button>
      <button class="btn btn-sm" onclick={() => void clearCache()} disabled={clearingCache}>
        {t("清除翻译缓存")}
      </button>
      {#if translationEngine === "microsoft" && current.hasMicrosoftKey}
        <button class="btn btn-sm" onclick={() => void clearSecret("microsoft")}>{t("清除微软 Key")}</button>
      {/if}
      {#if translationEngine === "deepl" && current.hasDeeplKey}
        <button class="btn btn-sm" onclick={() => void clearSecret("deepl")}>{t("清除 DeepL Key")}</button>
      {/if}
    </div>
  </section>

  <div class="save-bar">
    <span class="muted">{t("密钥会使用 Windows 凭据保护加密保存在本机，不会写入日志。")}</span>
    <button class="btn btn-primary" onclick={() => void save()} disabled={saving}>
      {#if saving}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
      <Icon name="save" size={15} />{t("保存 Mod 浏览设置")}
    </button>
  </div>
</div>

<style>
  .browser-settings {
    display: flex;
    flex-direction: column;
    gap: 16px;
    max-width: 980px;
  }

  .hint {
    margin: -2px 0 12px;
    color: var(--muted-2);
    font-size: 11.5px;
    line-height: 1.65;
  }

  .row-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .section-actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }

  .check-row {
    display: flex;
    align-items: flex-start;
    gap: 9px;
    margin: 8px 0 12px;
    color: var(--text);
    font-size: 12.5px;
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
    margin-top: 3px;
    color: var(--muted-2);
    font-size: 11px;
    line-height: 1.6;
  }

  .two-cols {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 14px;
  }

  .two-cols .form-row {
    margin-bottom: 10px;
  }

  .save-bar {
    position: sticky;
    bottom: 0;
    z-index: 2;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    padding: 12px 14px;
    border: 1px solid var(--border);
    border-radius: 14px;
    background: var(--surface-solid);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.16);
  }

  .save-bar .muted {
    font-size: 11px;
    line-height: 1.5;
  }

  @media (max-width: 900px) {
    .two-cols {
      grid-template-columns: 1fr;
    }
  }
</style>
