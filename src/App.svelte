<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import type { BaseInfo, Dashboard, InstanceDetail, PreflightReport } from "./lib/types";
  import { api, errorText } from "./lib/api";
  import { syncLocaleToBackend, t } from "./lib/i18n.svelte";
  import { toast } from "./lib/toast.svelte";
  import { errorDialog } from "./lib/errorDialog.svelte";
  import { theme } from "./lib/theme.svelte";
  import { runtime, refreshRuntime, startRuntimePolling } from "./lib/runtime.svelte";
  import TitleBar from "./lib/components/TitleBar.svelte";
  import SideRail from "./lib/components/SideRail.svelte";
  import Toasts from "./lib/components/Toasts.svelte";
  import BrandMark from "./lib/components/BrandMark.svelte";
  import HomeView from "./lib/components/HomeView.svelte";
  import SettingsView from "./lib/components/SettingsView.svelte";
  import InstanceView from "./lib/components/InstanceView.svelte";
  import StatsView from "./lib/components/StatsView.svelte";
  import CreateInstanceModal from "./lib/components/CreateInstanceModal.svelte";
  import ErrorDialog from "./lib/components/ErrorDialog.svelte";
  import PreflightModal from "./lib/components/PreflightModal.svelte";

  type View = "home" | "settings" | "instance" | "stats";

  let dashboard = $state<Dashboard | null>(null);
  let view = $state<View>("home");
  let detail = $state<InstanceDetail | null>(null);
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
  let windowShown = false;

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

    // 等首帧（两次 requestAnimationFrame）绘制完成后再显示窗口，避免 WebView
    // 首帧尚未绘制时先露出深色底造成“启动黑屏一下”；不等待 dashboard 加载完成。
    // 同时用定时器兜底，防止帧回调被挂起时窗口一直隐藏。
    const reveal = () => showMainWindow();
    requestAnimationFrame(() => {
      requestAnimationFrame(reveal);
    });
    const revealTimer = setTimeout(reveal, 1200);
    return () => clearTimeout(revealTimer);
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

  async function loadDashboard() {
    if (!dashboard) loading = true;
    try {
      dashboard = await api.getDashboard();
      loadError = "";
    } catch (error) {
      loadError = errorText(error);
      if (dashboard) toast.error(loadError, t("读取数据失败", "Failed to load data"));
    } finally {
      loading = false;
    }
  }

  async function openInstance(id: string) {
    view = "instance";
    detail = null;
    detailError = "";
    detailLoading = true;
    try {
      detail = await api.getInstance(id);
    } catch (error) {
      detailError = errorText(error);
      errorDialog.show({
        title: t("无法打开实例", "Cannot open instance"),
        message: detailError,
        instanceId: id
      });
    } finally {
      detailLoading = false;
    }
  }

  function backHome() {
    view = "home";
    detail = null;
    detailError = "";
    void loadDashboard();
  }

  function openSettings() {
    view = "settings";
    detail = null;
    detailError = "";
  }

  function openStats() {
    view = "stats";
    detail = null;
    detailError = "";
    void loadDashboard();
  }

  async function pickBase() {
    try {
      const path = await api.pickFolder();
      if (!path) return;
      const info = await api.registerBase(path);
      toast.success(
        info.gameVersion
          ? t(`已登记游戏本体（${info.gameVersion}）`, `Game base registered (${info.gameVersion})`)
          : t("已登记游戏本体", "Game base registered")
      );
      await loadDashboard();
    } catch (error) {
      toast.error(errorText(error), t("本体登记失败", "Failed to register game base"));
    }
  }

  function handleBaseRegistered(info: BaseInfo) {
    if (!info.valid) {
      toast.error(
        info.errors[0] ?? t("所选目录不是有效的游戏本体目录。", "The selected folder is not a valid game base."),
        t("本体校验未通过", "Game base check failed")
      );
      void loadDashboard();
      return;
    }
    toast.success(
      info.gameVersion
        ? t(`已登记游戏本体（${info.gameVersion}）`, `Game base registered (${info.gameVersion})`)
        : t("已登记游戏本体", "Game base registered")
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
      toast.error(errorText(error), t("兼容性预检失败", "Compatibility check failed"));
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
    try {
      const result = await api.launchInstance(id);
      const logName = result.logPath.split(/[\\/]/).pop();
      toast.success(
        t(`游戏已通过 SKSE 启动。日志：${logName}`, `Game launched through SKSE. Log: ${logName}`)
      );
      await refreshRuntime();
      if (view === "instance" && detail) {
        detail = await api.getInstance(id);
      } else {
        await loadDashboard();
      }
    } catch (error) {
      errorDialog.show({
        title: t("启动失败", "Launch failed"),
        message: errorText(error),
        instanceId: id
      });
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
      toast.success(t("已停止游戏", "Game stopped"));
      await refreshRuntime();
      await loadDashboard();
      if (view === "instance" && detail?.summary.id === id) {
        detail = await api.getInstance(id).catch(() => detail);
      }
    } catch (error) {
      toast.error(errorText(error), t("停止游戏失败", "Failed to stop the game"));
    } finally {
      stoppingId = null;
    }
  }

  function handleCreated(created: InstanceDetail, steamSaves: boolean) {
    showCreate = false;
    detail = created;
    view = "instance";
    if (steamSaves) {
      const count = created.saves.length;
      if (count > 0) {
        toast.success(
          t(`已沿用 ${count} 个 Steam 云存档`, `Reused ${count} Steam cloud saves`),
          t("实例已创建", "Instance created")
        );
      } else {
        toast.info(
          t(
            "本机没有可沿用的 Steam 云存档，已从新存档开始",
            "No Steam cloud saves were found on this PC; starting with a new save"
          ),
          t("实例已创建", "Instance created")
        );
      }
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
    toast.success(t("实例已删除", "Instance deleted"));
    void loadDashboard();
  }
</script>

<TitleBar />

<div class="app-shell">
  <SideRail
    {view}
    onNavigate={(target) => {
      if (target === "home") backHome();
      else if (target === "stats") openStats();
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
        <div class="loading-copy">{t("正在唤醒天际…", "Awakening Skyrim…")}</div>
      </div>
    {:else if loadError && !dashboard}
      <div class="loading-screen">
        <div class="loading-error">
          <h2>{t("启动器没能读取数据", "The launcher could not load data")}</h2>
          <p>{loadError}</p>
          <button class="btn btn-primary" onclick={() => void loadDashboard()}>
            {t("重试", "Retry")}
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
          <div class="loading-copy">{t("正在读取实例…", "Loading instance…")}</div>
        </div>
      {:else if detail}
        <InstanceView
          {detail}
          instances={dashboard?.instances ?? []}
          onBack={backHome}
          onUpdate={handleUpdate}
          onDeleted={handleDeleted}
        />
      {:else}
        <div class="loading-screen">
          <div class="loading-error">
            <h2>{t("无法打开这个实例", "Cannot open this instance")}</h2>
            <p>{detailError || t("实例可能已经被删除。", "The instance may have been deleted.")}</p>
            <button class="btn" onclick={backHome}>{t("返回实例列表", "Back to instances")}</button>
          </div>
        </div>
      {/if}
    {:else if view === "settings" && dashboard}
      <SettingsView
        {dashboard}
        onBaseChanged={() => void loadDashboard()}
        onBaseRegistered={handleBaseRegistered}
        onDataDirChanged={handleDataDirChanged}
      />
    {:else if view === "stats" && dashboard}
      <StatsView
        {dashboard}
        onOpenInstance={openInstance}
        running={runtime.status.running}
      />
    {:else if dashboard}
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
  </main>
</div>

<Toasts />
<ErrorDialog />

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
