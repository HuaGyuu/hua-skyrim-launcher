<script lang="ts">
  import BrandMark from "./BrandMark.svelte";
  import Icon from "./Icon.svelte";
  import { t } from "../i18n.svelte";
  import { aiAssistant } from "../ai.svelte";

  type View = "dashboard" | "home" | "settings" | "instance" | "save" | "stats" | "browse" | "storage";
  let {
    view,
    onNavigate
  }: {
    view: View;
    onNavigate: (view: "dashboard" | "home" | "stats" | "settings" | "browse" | "storage") => void;
  } = $props();

  const active = $derived(view === "instance" || view === "save" ? "home" : view);
</script>

<nav class="side-rail" aria-label={t("主导航")}>
  <div class="rail-mark">
    <BrandMark size={28} />
  </div>
  <div class="rail-items">
    <button
      class={`rail-item${active === "dashboard" ? " active" : ""}`}
      onclick={() => onNavigate("dashboard")}
      title={t("主页")}
    >
      <Icon name="home" size={21} />
      <span>{t("主页")}</span>
    </button>
    <button
      class={`rail-item${active === "home" ? " active" : ""}`}
      onclick={() => onNavigate("home")}
      title={t("实例")}
    >
      <Icon name="package" size={21} />
      <span>{t("实例")}</span>
    </button>
    <button
      class={`rail-item${active === "browse" ? " active" : ""}`}
      onclick={() => onNavigate("browse")}
      title={t("Mods")}
    >
      <Icon name="globe" size={21} />
      <span>{t("Mods")}</span>
    </button>
    <button
      class={`rail-item${active === "stats" ? " active" : ""}`}
      onclick={() => onNavigate("stats")}
      title={t("游玩统计")}
    >
      <Icon name="chart" size={21} />
      <span>{t("统计")}</span>
    </button>
    <button
      class={`rail-item${aiAssistant.open ? " active" : ""}`}
      onclick={() => (aiAssistant.open ? aiAssistant.close() : aiAssistant.openDrawer("chat"))}
      title={t("AI 助手")}
    >
      <Icon name="spark" size={21} />
      <span>{t("AI")}</span>
    </button>
    <button
      class={`rail-item${active === "storage" ? " active" : ""}`}
      onclick={() => onNavigate("storage")}
      title={t("空间占用")}
    >
      <Icon name="database" size={21} />
      <span>{t("空间")}</span>
    </button>
    <button
      class={`rail-item${active === "settings" ? " active" : ""}`}
      onclick={() => onNavigate("settings")}
      title={t("设置")}
    >
      <Icon name="settings" size={21} />
      <span>{t("设置")}</span>
    </button>
  </div>
</nav>
