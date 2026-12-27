<script lang="ts">
  import BrandMark from "./BrandMark.svelte";
  import Icon from "./Icon.svelte";

  type View = "home" | "settings" | "instance";
  let {
    view,
    onNavigate,
    onOpenData
  }: {
    view: View;
    onNavigate: (view: "home" | "settings") => void;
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
      class="rail-item"
      class:active={active === "home"}
      onclick={() => onNavigate("home")}
      title="实例"
    >
      <Icon name="home" size={21} />
      <span>实例</span>
    </button>
    <button
      class="rail-item"
      class:active={active === "settings"}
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
