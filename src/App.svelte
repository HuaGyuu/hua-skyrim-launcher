<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { listen } from "@tauri-apps/api/event";
  import type { BaseInfo, Dashboard, InstanceDetail, PlayStats, PreflightReport } from "./lib/types";
  import { api, errorText } from "./lib/api";
  import { syncLocaleToBackend, t } from "./lib/i18n.svelte";
  import { toast } from "./lib/toast.svelte";
  import { errorDialog } from "./lib/errorDialog.svelte";
  import { theme } from "./lib/theme.svelte";
  import { runtime, refreshRuntime, startRuntimePolling } from "./lib/runtime.svelte";
  import { launchFx } from "./lib/launchFx.svelte";
  import TitleBar from "./lib/components/TitleBar.svelte";
  import SideRail from "./lib/components/SideRail.svelte";
  import Toasts from "./lib/components/Toasts.svelte";
  import BrandMark from "./lib/components/BrandMark.svelte";
  import DashboardView from "./lib/components/DashboardView.svelte";
  import HomeView from "./lib/components/HomeView.svelte";
  import SettingsView from "./lib/components/SettingsView.svelte";
  import InstanceView from "./lib/components/InstanceView.svelte";
  import SaveDetailView from "./lib/components/SaveDetailView.svelte";
  import StatsView from "./lib/components/StatsView.svelte";
  import InstanceStatsView from "./lib/components/InstanceStatsView.svelte";
  import StorageView from "./lib/components/StorageView.svelte";
  import ModBrowserView from "./lib/components/ModBrowserView.svelte";
  import CreateInstanceModal from "./lib/components/CreateInstanceModal.svelte";
  import ErrorDialog from "./lib/components/ErrorDialog.svelte";
  import PreflightModal from "./lib/components/PreflightModal.svelte";
  import TooltipLayer from "./lib/components/TooltipLayer.svelte";
  import LaunchOverlay from "./lib/components/LaunchOverlay.svelte";
  import AiView from "./lib/components/AiView.svelte";
  import { aiAssistant } from "./lib/ai.svelte";

  type View = "dashboard" | "home" | "settings" | "instance" | "save" | "stats" | "browse" | "ai" | "storage";
  type InstanceTab = "overview" | "mods" | "tools" | "saves" | "settings";

  let dashboard = $state<Dashboard | null>(null);
  let view = $state<View>("dashboard");
  let detail = $state<InstanceDetail | null>(null);
  let instanceInitialTab = $state<InstanceTab>("overview");
  let saveTarget = $state<{
    instanceId: string;
    instanceName: string;
    accent: string;
    fileName: string;
    from: "instance" | "dashboard";
  } | null>(null);
  let playStats = $state<PlayStats | null>(null);
  let playStatsLoading = $state(false);
  let playStatsError = $state("");
  let statsInstanceId = $state<string | null>(null);
  let loading = $state(true);
  let loadError = $state("");
  let detailLoading = $state(false);
  let detailError = $state("");
  let showCreate = $state(false);
  let busyId = $state<string | null>(null);
  let stoppingId = $state<string | null>(null);
  let preflightReport = $state<PreflightReport | null>(null);
  let pendingLaunchId = $state<string | null>(null);
  let lastFinishedTick = 0;
  let lastAiMutationTick = 0;
  let lastAiNavigateTick = 0;
  let windowShown = false;

  const statsInstanceSummary = $derived(
    dashboard?.instances.find((item) => item.id === statsInstanceId) ?? null
  );

  function showMainWindow() {
    if (windowShown) return;
    windowShown = true;
    void getCurrentWindow()
      .show()
      .catch(() => {
        // 权限缺失或窗口尚未就绪时允许兜底定时器重试。
        windowShown = false;
      });
  }

  onMount(() => {
    // 禁用 WebView 的默认右键菜单（返回 / 刷新 / 另存为 / 打印…）。
    const suppressContextMenu = (event: MouseEvent) => event.preventDefault();
    window.addEventListener("contextmenu", suppressContextMenu);
    // 关闭 WebView2 的自动填充 / 已保存信息提示，新渲染的输入框也一并处理。
    const disableAutofill = (root: ParentNode) => {
      root.querySelectorAll<HTMLInputElement | HTMLTextAreaElement>("input, textarea").forEach((field) => {
        const type = field instanceof HTMLInputElement ? field.type : "textarea";
        if (["checkbox", "radio", "file", "range", "color", "hidden", "button", "submit"].includes(type)) {
          return;
        }
        field.setAttribute("autocomplete", type === "password" ? "new-password" : "off");
        field.setAttribute("autocorrect", "off");
        field.setAttribute("autocapitalize", "off");
        field.setAttribute("spellcheck", "false");
        field.setAttribute("data-lpignore", "true");
      });
    };
    disableAutofill(document);
    const autofillObserver = new MutationObserver((records) => {
      for (const record of records) {
        for (const node of record.addedNodes) {
          if (node instanceof Element) {
            if (node.matches("input, textarea")) disableAutofill(node.parentElement ?? document);
            else disableAutofill(node);
          }
        }
      }
    });
    autofillObserver.observe(document.body, { childList: true, subtree: true });
    // 先把当前语言同步给后端，保证首个后端报错就是当前语言；失败也继续启动。
    void (async () => {
      try {
        await syncLocaleToBackend();
      } catch {
        // 语言同步失败不阻塞界面，前端文案仍然可用。
      }
      await loadDashboard();
    })();
    startRuntimePolling();
    void listen<string>("nexus-instance-updated", (event) => {
      void loadDashboard();
      const id = event.payload;
      if (view === "instance" && detail?.summary.id === id) {
        api
          .getInstance(id)
          .then((fresh) => {
            if (view === "instance" && detail?.summary.id === id) detail = fresh;
          })
          .catch(() => {});
      }
    }).catch(() => {});
    // 等首帧（两次 requestAnimationFrame）绘制完成后再显示窗口，避免 WebView
    // 首帧尚未绘制时先露出深色底造成“启动黑屏一下”；不等待 dashboard 加载完成。
    // 同时用定时器兜底，防止帧回调被挂起时窗口一直隐藏。
    const reveal = () => showMainWindow();
    requestAnimationFrame(() => {
      requestAnimationFrame(reveal);
    });
    const revealTimer = setTimeout(reveal, 1200);
    return () => {
      clearTimeout(revealTimer);
      autofillObserver.disconnect();
      window.removeEventListener("contextmenu", suppressContextMenu);
    };
  });

  $effect(() => {
    if (typeof document !== "undefined") {
      document.documentElement.dataset.theme = theme.mode;
      document.documentElement.dataset.accent = theme.accent;
      const meta = document.querySelector('meta[name="theme-color"]');
      if (meta) meta.setAttribute("content", theme.mode === "light" ? "#eef3fb" : "#080b12");
    }
  });

  // 游戏会话结束时由运行时模块递增 finishedTick；此时刷新总览/实例数据，
  // 让游玩时长与“上次游玩”立即更新。
  $effect(() => {
    const tick = runtime.finishedTick;
    if (tick === lastFinishedTick) return;
    lastFinishedTick = tick;
    untrack(() => {
      void loadDashboard();
      if (view === "stats") void loadPlayStats();
      if (view === "instance" && detail) {
        const id = detail.summary.id;
        api
          .getInstance(id)
          .then((fresh) => {
            if (view === "instance" && detail?.summary.id === id) detail = fresh;
          })
          .catch(() => {
            // 游戏已经结束；读取失败只影响刷新后的显示，无需打断用户。
          });
      }
    });
  });

  // AI 助手可能通过工具修改了实例、Mod 或设置；每次回答结束后重新拉取数据。
  $effect(() => {
    const tick = aiAssistant.mutationTick;
    if (tick === lastAiMutationTick) return;
    lastAiMutationTick = tick;
    untrack(() => {
      void loadDashboard();
      if (view === "instance" && detail) {
        const id = detail.summary.id;
        api
          .getInstance(id)
          .then((fresh) => {
            if (view === "instance" && detail?.summary.id === id) detail = fresh;
          })
          .catch(() => {
            // 读取失败只影响刷新后的显示，不打断当前 AI 对话。
          });
      }
    });
  });

  // 报错弹窗、Mod 浏览设置等外部入口请求打开 AI 页面时切换主视图。
  $effect(() => {
    const tick = aiAssistant.navigateTick;
    if (tick === lastAiNavigateTick) return;
    lastAiNavigateTick = tick;
    untrack(() => {
      if (view !== "ai") openAi();
    });
  });

  async function loadDashboard() {
    if (!dashboard) loading = true;
    try {
      dashboard = await api.getDashboard();
      loadError = "";
    } catch (error) {
      loadError = errorText(error);
      if (dashboard) toast.error(loadError, t("读取数据失败"));
    } finally {
      loading = false;
    }
  }

  async function loadPlayStats() {
    playStatsLoading = true;
    try {
      playStats = await api.getPlayStats();
      playStatsError = "";
    } catch (error) {
      playStatsError = errorText(error);
    } finally {
      playStatsLoading = false;
    }
  }

  async function openInstance(id: string, tab: InstanceTab = "overview") {
    instanceInitialTab = tab;
    saveTarget = null;
    view = "instance";
    statsInstanceId = null;
    detail = null;
    detailError = "";
    detailLoading = true;
    try {
      detail = await api.getInstance(id);
    } catch (error) {
      detailError = errorText(error);
      errorDialog.show({
        title: t("无法打开实例"),
        message: detailError,
        instanceId: id
      });
    } finally {
      detailLoading = false;
    }
  }

  function openSaveDetail(instanceId: string, fileName: string, from: "instance" | "dashboard") {
    const source =
      detail?.summary.id === instanceId
        ? detail.summary
        : dashboard?.instances.find((item) => item.id === instanceId);
    saveTarget = {
      instanceId,
      instanceName: source?.name ?? "",
      accent: source?.accent ?? "frost",
      fileName,
      from
    };
    view = "save";
    statsInstanceId = null;
    detailError = "";
  }

  function backFromSaveDetail() {
    const target = saveTarget;
    saveTarget = null;
    if (!target || target.from === "dashboard") {
      instanceInitialTab = "overview";
      view = "dashboard";
      statsInstanceId = null;
      detailError = "";
      void loadDashboard();
      return;
    }
    if (detail?.summary.id === target.instanceId) {
      instanceInitialTab = "saves";
      view = "instance";
    } else {
      void openInstance(target.instanceId, "saves");
    }
  }

  function backHome() {
    saveTarget = null;
    instanceInitialTab = "overview";
    view = "home";
    statsInstanceId = null;
    detail = null;
    detailError = "";
    void loadDashboard();
  }

  function openDashboard() {
    saveTarget = null;
    instanceInitialTab = "overview";
    view = "dashboard";
    statsInstanceId = null;
    detail = null;
    detailError = "";
    void loadDashboard();
  }

  function openSettings() {
    saveTarget = null;
    instanceInitialTab = "overview";
    view = "settings";
    statsInstanceId = null;
    detail = null;
    detailError = "";
  }

  function openStats() {
    saveTarget = null;
    instanceInitialTab = "overview";
    view = "stats";
    statsInstanceId = null;
    detail = null;
    detailError = "";
    void loadDashboard();
    void loadPlayStats();
  }

  function openInstanceStats(id: string) {
    saveTarget = null;
    instanceInitialTab = "overview";
    view = "stats";
    statsInstanceId = id;
    detail = null;
    detailError = "";
    void loadDashboard();
    void loadPlayStats();
  }

  function openBrowse() {
    saveTarget = null;
    instanceInitialTab = "overview";
    view = "browse";
    statsInstanceId = null;
    detail = null;
    detailError = "";
  }

  function openStorage() {
    saveTarget = null;
    instanceInitialTab = "overview";
    view = "storage";
    statsInstanceId = null;
    detail = null;
    detailError = "";
  }

  function openAi() {
    saveTarget = null;
    instanceInitialTab = "overview";
    view = "ai";
    statsInstanceId = null;
    detail = null;
    detailError = "";
  }

  async function pickBase() {
    try {
      const path = await api.pickFolder();
      if (!path) return;
      const info = await api.registerBase(path);
      toast.success(
        info.gameVersion
          ? t("已登记游戏本体（{0}）", [info.gameVersion])
          : t("已登记游戏本体")
      );
      await loadDashboard();
    } catch (error) {
      toast.error(errorText(error), t("本体登记失败"));
    }
  }

  function handleBaseRegistered(info: BaseInfo) {
    if (!info.valid) {
      toast.error(
        info.errors[0] ?? t("所选目录不是有效的游戏本体目录。"),
        t("本体校验未通过")
      );
      void loadDashboard();
      return;
    }
    toast.success(
      info.gameVersion
        ? t("已登记游戏本体（{0}）", [info.gameVersion])
        : t("已登记游戏本体")
    );
    void loadDashboard();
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

  async function launch(id: string) {
    busyId = id;
    let report: PreflightReport | null = null;
    try {
      report = await api.preflightInstance(id);
    } catch (error) {
      toast.error(errorText(error), t("兼容性预检失败"));
    }
    if (report && report.errorCount + report.warningCount > 0) {
      preflightReport = report;
      pendingLaunchId = id;
      busyId = null;
      return;
    }
    await doLaunch(id);
  }

  async function doLaunch(id: string) {
    busyId = id;
    const target = dashboard?.instances.find((item) => item.id === id);
    launchFx.begin({
      name: target?.name ?? (detail?.summary.id === id ? detail.summary.name : id),
      accent: target?.accent ?? (detail?.summary.id === id ? detail.summary.accent : undefined)
    });
    try {
      const result = await api.launchInstance(id);
      launchFx.succeed();
      const logName = result.logPath.split(/[\\/]/).pop() ?? result.logPath;
      toast.success(
        t("游戏已通过 SKSE 启动。日志：{0}", [logName])
      );
      await refreshRuntime();
      if (view === "instance" && detail) {
        detail = await api.getInstance(id);
      } else {
        await loadDashboard();
      }
    } catch (error) {
      launchFx.fail();
      const message = errorText(error);
      window.setTimeout(() => {
        errorDialog.show({
          title: t("启动失败"),
          message,
          instanceId: id
        });
      }, 260);
    } finally {
      busyId = null;
    }
  }

  function cancelPreflight() {
    if (pendingLaunchId !== null && busyId === pendingLaunchId) return;
    preflightReport = null;
    pendingLaunchId = null;
  }

  async function confirmPreflight() {
    const id = pendingLaunchId;
    if (!id) return;
    if (busyId === id) return;
    await doLaunch(id);
    preflightReport = null;
    pendingLaunchId = null;
  }

  async function stop(id: string) {
    if (stoppingId) return;
    stoppingId = id;
    try {
      await api.stopGame(id);
      toast.success(t("已停止游戏"));
      await refreshRuntime();
      await loadDashboard();
      if (view === "instance" && detail?.summary.id === id) {
        detail = await api.getInstance(id).catch(() => detail);
      }
    } catch (error) {
      toast.error(errorText(error), t("停止游戏失败"));
    } finally {
      stoppingId = null;
    }
  }

  function handleCreated(created: InstanceDetail, saveMode: string) {
    showCreate = false;
    detail = created;
    view = "instance";
    if (saveMode === "copy") {
      const count = created.saves.length;
      if (count > 0) {
        toast.success(
          t("已沿用 {0} 个 Steam 云存档", [count]),
          t("实例已创建")
        );
      } else {
        toast.info(
          t("本机没有可沿用的 Steam 云存档，已从新存档开始"),
          t("实例已创建")
        );
      }
    } else if (saveMode === "mirror") {
      toast.info(
        t("已启用 Steam 云同步：启动前拉取云存档，退出后写回 Steam 云存档目录"),
        t("实例已创建")
      );
    }
    void loadDashboard();
  }

  function handleUpdate(updated: InstanceDetail) {
    detail = updated;
  }

  function handleDataDirChanged(next: Dashboard) {
    dashboard = next;
    detail = null;
  }

  function handleDeleted() {
    detail = null;
    view = "home";
    toast.success(t("实例已删除"));
    void loadDashboard();
  }
</script>

<TitleBar />

<div class="app-shell">
  <SideRail
    {view}
    onNavigate={(target) => {
      if (target === "dashboard") openDashboard();
      else if (target === "home") backHome();
      else if (target === "stats") openStats();
      else if (target === "browse") openBrowse();
      else if (target === "ai") openAi();
      else if (target === "storage") openStorage();
      else openSettings();
    }}
  />

  <main class="app-main">
    {#if loading && !dashboard}
      <div class="loading-screen">
        <div class="loading-brand">
          <span class="spin-ring"></span>
          <BrandMark size={54} />
        </div>
        <div class="loading-copy">{t("正在唤醒天际…")}</div>
      </div>
    {:else if loadError && !dashboard}
      <div class="loading-screen">
        <div class="loading-error">
          <h2>{t("启动器没能读取数据")}</h2>
          <p>{loadError}</p>
          <button class="btn btn-primary" onclick={() => void loadDashboard()}>
            {t("重试")}
          </button>
        </div>
      </div>
    {:else if view === "instance"}
      {#if detailLoading}
        <div class="loading-screen">
          <div class="loading-brand">
            <span class="spin-ring"></span>
            <BrandMark size={48} />
          </div>
          <div class="loading-copy">{t("正在读取实例…")}</div>
        </div>
      {:else if detail}
        <InstanceView
          {detail}
          instances={dashboard?.instances ?? []}
          initialTab={instanceInitialTab}
          onBack={backHome}
          onUpdate={handleUpdate}
          onDeleted={handleDeleted}
          onOpenInstance={openInstance}
          onOpenSave={(instanceId, fileName) => openSaveDetail(instanceId, fileName, "instance")}
        />
      {:else}
        <div class="loading-screen">
          <div class="loading-error">
            <h2>{t("无法打开这个实例")}</h2>
            <p>{detailError || t("实例可能已经被删除。")}</p>
            <button class="btn" onclick={backHome}>{t("返回实例列表")}</button>
          </div>
        </div>
      {/if}
    {:else if view === "save" && saveTarget}
      <SaveDetailView
        instanceId={saveTarget.instanceId}
        instanceName={saveTarget.instanceName}
        accent={saveTarget.accent}
        fileName={saveTarget.fileName}
        onBack={backFromSaveDetail}
      />
    {:else if view === "settings" && dashboard}
      <SettingsView
        {dashboard}
        onBaseChanged={() => void loadDashboard()}
        onBaseRegistered={handleBaseRegistered}
        onDataDirChanged={handleDataDirChanged}
      />
    {:else if view === "browse" && dashboard}
  <ModBrowserView
    {dashboard}
  />
    {:else if view === "stats" && dashboard}
      {#if statsInstanceId}
        {#if statsInstanceSummary}
          <InstanceStatsView
            instance={statsInstanceSummary}
            stats={playStats}
            loading={playStatsLoading}
            error={playStatsError}
            onBack={openStats}
            onOpenInstance={openInstance}
          />
        {:else}
          <StatsView
            {dashboard}
            stats={playStats}
            statsLoading={playStatsLoading}
            statsError={playStatsError}
            onOpenInstanceStats={openInstanceStats}
            running={runtime.status.running}
          />
        {/if}
      {:else}
        <StatsView
          {dashboard}
          stats={playStats}
          statsLoading={playStatsLoading}
          statsError={playStatsError}
          onOpenInstanceStats={openInstanceStats}
          running={runtime.status.running}
        />
      {/if}
    {:else if view === "storage"}
      <StorageView onOpenInstance={openInstance} />
    {:else if view === "dashboard" && dashboard}
      {#if dashboard.base}
        <DashboardView
          {dashboard}
          {busyId}
          {stoppingId}
          running={runtime.status.running}
          onOpenInstance={openInstance}
          onOpenSaveDetail={(instanceId, fileName) =>
            openSaveDetail(instanceId, fileName, "dashboard")}
          onLaunch={launch}
          onStop={stop}
        />
      {:else}
        <HomeView
          {dashboard}
          {busyId}
          {stoppingId}
          running={runtime.status.running}
          onOpenInstance={openInstance}
          onCreate={() => (showCreate = true)}
          onLaunch={launch}
          onStop={stop}
          onPickBase={pickBase}
          onOpenBase={openBase}
          onOpenData={openData}
          onBaseRegistered={handleBaseRegistered}
        />
      {/if}
    {:else if view !== "ai" && dashboard}
      <HomeView
        {dashboard}
        {busyId}
        {stoppingId}
        running={runtime.status.running}
        onOpenInstance={openInstance}
        onCreate={() => (showCreate = true)}
        onLaunch={launch}
        onStop={stop}
        onPickBase={pickBase}
        onOpenBase={openBase}
        onOpenData={openData}
        onBaseRegistered={handleBaseRegistered}
      />
    {/if}
    <AiView active={view === "ai"} />
  </main>
</div>

<LaunchOverlay />
<Toasts />
<ErrorDialog />
<TooltipLayer />

<CreateInstanceModal
  open={showCreate}
  onClose={() => (showCreate = false)}
  onCreated={handleCreated}
/>

<PreflightModal
  open={preflightReport !== null}
  report={preflightReport}
  busy={pendingLaunchId !== null && busyId === pendingLaunchId}
  onCancel={cancelPreflight}
  onConfirm={confirmPreflight}
/>
