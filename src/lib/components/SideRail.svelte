<script lang="ts">
  import BrandMark from "./BrandMark.svelte";
  import Icon from "./Icon.svelte";
  import { t } from "../i18n.svelte";

  type View = "home" | "settings" | "instance" | "stats" | "browse";
  let {
    view,
    onNavigate
  }: {
    view: View;
    onNavigate: (view: "home" | "stats" | "settings" | "browse") => void;
  } = $props();

  const active = $derived(view === "instance" ? "home" : view);
</script>

<nav class="side-rail" aria-label={t("主导航")}>
  <div class="rail-mark">
    <BrandMark size={28} />
  </div>
  <div class="rail-items">
    <button
      class={`rail-item${active === "home" ? " active" : ""}`}
      onclick={() => onNavigate("home")}
      title={t("实例")}
    >
      <Icon name="home" size={21} />
      <span>{t("实例")}</span>
    </button>
    <button
      class={`rail-item${active === "browse" ? " active" : ""}`}
      onclick={() => onNavigate("browse")}
      title={t("Mod 浏览")}
    >
      <Icon name="globe" size={21} />
      <span>{t("Mod 浏览")}</span>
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
      class={`rail-item${active === "settings" ? " active" : ""}`}
      onclick={() => onNavigate("settings")}
      title={t("设置")}
    >
      <Icon name="settings" size={21} />
      <span>{t("设置")}</span>
    </button>
  </div>
</nav>
