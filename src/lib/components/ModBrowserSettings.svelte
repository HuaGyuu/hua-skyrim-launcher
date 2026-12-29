<script lang="ts">
  import type { ModBrowserSettings } from "../types";
  import { api, errorText } from "../api";
  import { i18n, t } from "../i18n.svelte";
  import { toast } from "../toast.svelte";
  import Icon from "./Icon.svelte";

  type Props = {
    settings: ModBrowserSettings;
    onSaved: (settings: ModBrowserSettings) => void;
  };
  let { settings, onSaved }: Props = $props();

  let downloadDir = $state("");
  let autoEnable = $state(true);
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
  let testingNexus = $state(false);
  let testingTranslation = $state(false);
  let registeringNxm = $state(false);
  let clearingCache = $state(false);
  let current = $state<ModBrowserSettings>(settings);

  $effect(() => {
    current = settings;
    downloadDir = settings.downloadDir ?? "";
    autoEnable = settings.autoEnable;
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
        downloadDir: downloadDir.trim() || null,
        autoEnable,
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

  async function testNexus() {
    if (testingNexus) return;
    if (nexusKey.trim()) {
      const ok = await save(false);
      if (!ok) return;
    }
    if (!current.hasNexusKey) {
      toast.error(t("请先填写并保存 Nexus API Key"));
      return;
    }
    testingNexus = true;
    try {
      const message = await api.nexusTestKey();
      toast.success(message, t("Nexus 连接成功"));
    } catch (error) {
      toast.error(errorText(error), t("Nexus 连接失败"));
    } finally {
      testingNexus = false;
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
      onSaved(updated);
      toast.success(t("已清除保存的密钥"));
    } catch (error) {
      toast.error(errorText(error), t("清除失败"));
    }
  }

  async function pickDownloadDir() {
    try {
      const picked = await api.pickNexusDownloadDir();
      if (picked) downloadDir = picked;
    } catch (error) {
      toast.error(errorText(error));
    }
  }

  async function registerNxm() {
    if (registeringNxm) return;
    registeringNxm = true;
    try {
      const registered = await api.nexusRegisterNxm();
      current = { ...current, nxmRegistered: registered };
      onSaved(current);
      if (registered) {
        toast.success(t("nxm 协议已注册到当前启动器"));
      } else {
        toast.error(t("nxm 协议注册后仍未生效，请检查系统注册表权限"));
      }
    } catch (error) {
      toast.error(errorText(error), t("注册 nxm 协议失败"));
    } finally {
      registeringNxm = false;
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
      <h3>{t("Nexus 账号")}</h3>
      <span class="tag" class:success={current.hasNexusKey} class:gold={!current.hasNexusKey}>
        {current.hasNexusKey ? t("已保存 API Key") : t("未配置")}
      </span>
    </div>
    <p class="hint">
      {t("在 Nexus Mods 的个人设置里生成 Personal API Key，用于搜索之外的文件列表、前置解析和下载授权。免费账号下载文件时还需要在浏览器页面顶部 Download 区点一次「Vortex」按钮（不要点 Slow download）。")}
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
    <div class="row-actions">
      <button class="btn btn-sm" onclick={() => void testNexus()} disabled={testingNexus || saving}>
        {#if testingNexus}<span class="spinner" style="width:12px;height:12px;"></span>{/if}
        <Icon name="shield" size={14} />{t("测试连接")}
      </button>
      <button class="btn btn-sm" onclick={() => void api.nexusOpenUrl("https://www.nexusmods.com/settings/api-keys").catch(() => {})}>
        <Icon name="globe" size={14} />{t("打开 API Key 页面")}
      </button>
      {#if current.hasNexusKey}
        <button class="btn btn-sm" onclick={() => void clearSecret("nexus")}>{t("清除 Key")}</button>
      {/if}
    </div>
  </section>

  <section class="panel panel-pad">
    <div class="section-title"><h3>{t("下载与安装")}</h3></div>
    <div class="form-row">
      <label class="field-label" for="nexus-download-dir">{t("无实例时的下载位置")}</label>
      <div class="path-row">
        <input
          id="nexus-download-dir"
          class="input"
          type="text"
          placeholder={current.defaultDownloadDir || t("选择一个文件夹")}
          bind:value={downloadDir}
        />
        <button class="btn btn-sm" onclick={() => void pickDownloadDir()}>
          <Icon name="folder" size={14} />{t("选择文件夹")}
        </button>
        {#if downloadDir}
          <button class="btn btn-sm" onclick={() => (downloadDir = "")}>{t("清空")}</button>
        {/if}
      </div>
      <p class="hint">
        {t("没有选择实例时，下载的压缩包会保存到这里，不自动删除；选择实例时会先下载到临时目录，导入成功后自动删除。")}
      </p>
    </div>
    <label class="check-row">
      <input type="checkbox" bind:checked={autoEnable} />
      <span>
        <strong>{t("下载并导入后自动启用新 Mod")}</strong>
        <small>{t("关闭后，新下载并导入的 Mod 会保持停用，需要你到 Mod 页手动启用。主 Mod 已存在但你选择「仍然下载」时，新副本始终停用。")}</small>
      </span>
    </label>
  </section>

  <section class="panel panel-pad">
    <div class="section-title">
      <h3>{t("浏览器下载接力（nxm 协议）")}</h3>
      <span class="tag" class:success={current.nxmRegistered} class:gold={!current.nxmRegistered}>
        {current.nxmRegistered ? t("已注册") : t("未注册")}
      </span>
    </div>
    <p class="hint">
      {t("免费账号下载文件时，启动器会打开系统浏览器到对应 Mod 文件页；你在网页顶部 Download 区点击「Vortex」按钮（不要点 Slow download），浏览器把 nxm:// 链接交给启动器，启动器再换取下载链接。注册 nxm 协议会接管系统中所有 nxm 链接（如果装过 Vortex / MO2 会改由本启动器处理）。")}
    </p>
    <div class="row-actions">
      <button class="btn btn-sm btn-primary" onclick={() => void registerNxm()} disabled={registeringNxm}>
        {#if registeringNxm}<span class="spinner" style="width:12px;height:12px;"></span>{/if}
        <Icon name="link" size={14} />{t("注册 nxm 协议")}
      </button>
      <button class="btn btn-sm" onclick={() => void api.nexusOpenUrl("https://www.nexusmods.com/skyrimspecialedition/mods/12604?tab=files").catch(() => {})}>
        <Icon name="globe" size={14} />{t("打开示例 Mod 页面")}
      </button>
    </div>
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
        <select id="translate-engine" class="input" bind:value={translationEngine}>
          <option value="microsoft">{t("Microsoft 翻译（免登录免费，推荐）")}</option>
          <option value="deepl">{t("DeepL API（Free 50 万字符/月）")}</option>
        </select>
      </div>
      <div class="form-row">
        <label class="field-label" for="translate-target">{t("目标语言")}</label>
        <select id="translate-target" class="input" bind:value={translationTarget}>
          <option value="app">{t("跟随软件语言")}</option>
          <option value="zh-Hans">{t("简体中文")}</option>
          <option value="en-US">English</option>
          <option value="ja">日本語</option>
          <option value="ko">한국어</option>
        </select>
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

  .path-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }

  .path-row .input {
    flex: 1 1 320px;
    min-width: 0;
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

  select.input {
    appearance: auto;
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
