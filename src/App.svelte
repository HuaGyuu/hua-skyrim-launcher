<script lang="ts">
  import { onMount } from "svelte";
  import type { BaseInfo, Dashboard, InstanceDetail } from "./lib/types";
  import { api, errorText } from "./lib/api";
  import { toast } from "./lib/toast.svelte";
  import { errorDialog } from "./lib/errorDialog.svelte";
  import { theme } from "./lib/theme.svelte";
  import TitleBar from "./lib/components/TitleBar.svelte";
  import SideRail from "./lib/components/SideRail.svelte";
  import Toasts from "./lib/components/Toasts.svelte";
  import BrandMark from "./lib/components/BrandMark.svelte";
  import HomeView from "./lib/components/HomeView.svelte";
  import SettingsView from "./lib/components/SettingsView.svelte";
  import InstanceView from "./lib/components/InstanceView.svelte";
  import CreateInstanceModal from "./lib/components/CreateInstanceModal.svelte";
  import ErrorDialog from "./lib/components/ErrorDialog.svelte";

  type View = "home" | "settings" | "instance";

  let dashboard = $state<Dashboard | null>(null);
  let view = $state<View>("home");
  let detail = $state<InstanceDetail | null>(null);
  let loading = $state(true);
  let loadError = $state("");
  let detailLoading = $state(false);
  let detailError = $state("");
  let showCreate = $state(false);
  let busyId = $state<string | null>(null);

  onMount(() => {
    void loadDashboard();
  });

  $effect(() => {
    if (typeof document !== "undefined") {
      document.documentElement.dataset.theme = theme.mode;
      document.documentElement.dataset.accent = theme.accent;
      const meta = document.querySelector('meta[name="theme-color"]');
      if (meta) meta.setAttribute("content", theme.mode === "light" ? "#eef3fb" : "#080b12");
    }
  });

  async function loadDashboard() {
    if (!dashboard) loading = true;
    try {
      dashboard = await api.getDashboard();
      loadError = "";
    } catch (error) {
      loadError = errorText(error);
      if (dashboard) toast.error(loadError, "读取数据失败");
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
      errorDialog.show({ title: "无法打开实例", message: detailError, instanceId: id });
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

  async function pickBase() {
    try {
      const path = await api.pickFolder();
      if (!path) return;
      const info = await api.registerBase(path);
      toast.success(`已登记游戏本体${info.gameVersion ? `（${info.gameVersion}）` : ""}`);
      await loadDashboard();
    } catch (error) {
      toast.error(errorText(error), "本体登记失败");
    }
  }

  function handleBaseRegistered(info: BaseInfo) {
    if (!info.valid) {
      toast.error(info.errors[0] ?? "所选目录不是有效的游戏本体目录。", "本体校验未通过");
      void loadDashboard();
      return;
    }
    toast.success(`已登记游戏本体${info.gameVersion ? `（${info.gameVersion}）` : ""}`);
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
    try {
      const result = await api.launchInstance(id);
      toast.success(`游戏已通过 SKSE 启动。日志：${result.logPath.split(/[\\/]/).pop()}`);
      if (view === "instance" && detail) {
        detail = await api.getInstance(id);
      } else {
        await loadDashboard();
      }
    } catch (error) {
      errorDialog.show({ title: "启动失败", message: errorText(error), instanceId: id });
    } finally {
      busyId = null;
    }
  }

  function handleCreated(created: InstanceDetail, steamSaves: boolean) {
    showCreate = false;
    detail = created;
    view = "instance";
    if (steamSaves) {
      const count = created.saves.length;
      if (count > 0) toast.success(`已沿用 ${count} 个 Steam 云存档`, "实例已创建");
      else toast.info("本机没有可沿用的 Steam 云存档，已从新存档开始", "实例已创建");
    }
    void loadDashboard();
  }

  function handleUpdate(updated: InstanceDetail) {
    detail = updated;
  }

  function handleDeleted() {
    detail = null;
    view = "home";
    toast.success("实例已删除");
    void loadDashboard();
  }
</script>

<TitleBar />

<div class="app-shell">
  <SideRail
    {view}
    onNavigate={(target) => (target === "home" ? backHome() : openSettings())}
    onOpenData={openData}
  />

  <main class="app-main">
    {#if loading && !dashboard}
      <div class="loading-screen">
        <div class="loading-brand">
          <span class="spin-ring"></span>
          <BrandMark size={54} />
        </div>
        <div class="loading-copy">正在唤醒天际…</div>
      </div>
    {:else if loadError && !dashboard}
      <div class="loading-screen">
        <div class="loading-error">
          <h2>启动器没能读取数据</h2>
          <p>{loadError}</p>
          <button class="btn btn-primary" onclick={() => void loadDashboard()}>重试</button>
        </div>
      </div>
    {:else if view === "instance"}
      {#if detailLoading}
        <div class="loading-screen">
          <div class="loading-brand">
            <span class="spin-ring"></span>
            <BrandMark size={48} />
          </div>
          <div class="loading-copy">正在读取实例…</div>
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
            <h2>无法打开这个实例</h2>
            <p>{detailError || "实例可能已经被删除。"}</p>
            <button class="btn" onclick={backHome}>返回实例列表</button>
          </div>
        </div>
      {/if}
    {:else if view === "settings" && dashboard}
      <SettingsView
        {dashboard}
        onBaseChanged={() => void loadDashboard()}
        onBaseRegistered={handleBaseRegistered}
      />
    {:else if dashboard}
      <HomeView
        {dashboard}
        {busyId}
        onOpenInstance={openInstance}
        onCreate={() => (showCreate = true)}
        onLaunch={launch}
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
