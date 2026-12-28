<script lang="ts">
  import BrandMark from "./BrandMark.svelte";
  import Icon from "./Icon.svelte";

  type View = "home" | "settings" | "instance" | "stats";
  let {
    view,
    onNavigate,
    onOpenData
  }: {
    view: View;
    onNavigate: (view: "home" | "stats" | "settings") => void;
    onOpenData: () => void;
  } = $props();

  const active = $derived(view === "instance" ? "home" : view);
</script>

<nav class="side-rail" aria-label="主导航">
  <div class="rail-mark">
    <BrandMark size={28} />
  </div>
  <div class="rail-items">
    <button
      class={`rail-item${active === "home" ? " active" : ""}`}
      onclick={() => onNavigate("home")}
      title="实例"
    >
      <Icon name="home" size={21} />
      <span>实例</span>
    </button>
    <button
      class={`rail-item${active === "stats" ? " active" : ""}`}
      onclick={() => onNavigate("stats")}
      title="游玩统计"
    >
      <Icon name="chart" size={21} />
      <span>统计</span>
    </button>
    <button
      class={`rail-item${active === "settings" ? " active" : ""}`}
      onclick={() => onNavigate("settings")}
      title="设置"
    >
      <Icon name="settings" size={21} />
      <span>设置</span>
    </button>
  </div>
  <div class="rail-spacer"></div>
  <button class="rail-item rail-item-bottom" onclick={onOpenData} title="打开数据目录">
    <Icon name="database" size={20} />
    <span>数据</span>
  </button>
</nav>
