<script lang="ts">
  import BrandMark from "./BrandMark.svelte";
  import Icon from "./Icon.svelte";
  import { t } from "../i18n.svelte";

  type View = "home" | "settings" | "instance" | "stats";
  let {
    view,
    onNavigate
  }: {
    view: View;
    onNavigate: (view: "home" | "stats" | "settings") => void;
  } = $props();

  const active = $derived(view === "instance" ? "home" : view);
</script>

<nav class="side-rail" aria-label={t("主导航", "Main navigation")}>
  <div class="rail-mark">
    <BrandMark size={28} />
  </div>
  <div class="rail-items">
    <button
      class={`rail-item${active === "home" ? " active" : ""}`}
      onclick={() => onNavigate("home")}
      title={t("实例", "Instances")}
    >
      <Icon name="home" size={21} />
      <span>{t("实例", "Instances")}</span>
    </button>
    <button
      class={`rail-item${active === "stats" ? " active" : ""}`}
      onclick={() => onNavigate("stats")}
      title={t("游玩统计", "Playtime")}
    >
      <Icon name="chart" size={21} />
      <span>{t("统计", "Stats")}</span>
    </button>
    <button
      class={`rail-item${active === "settings" ? " active" : ""}`}
      onclick={() => onNavigate("settings")}
      title={t("设置", "Settings")}
    >
      <Icon name="settings" size={21} />
      <span>{t("设置", "Settings")}</span>
    </button>
  </div>
</nav>
