<script lang="ts">
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import Icon from "./Icon.svelte";
  import BrandMark from "./BrandMark.svelte";

  const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
  const appWindow = isTauri ? getCurrentWindow() : null;
  let maximized = $state(false);

  $effect(() => {
    if (!appWindow) return;
    let unlisten: (() => void) | undefined;
    appWindow
      .onResized(async () => {
        maximized = await appWindow.isMaximized();
      })
      .then((fn) => (unlisten = fn))
      .catch(() => {});
    appWindow.isMaximized().then((value) => (maximized = value)).catch(() => {});
    return () => unlisten?.();
  });

  async function minimize() {
    await appWindow?.minimize();
  }

  async function toggleMaximize() {
    if (!appWindow) return;
    await appWindow.toggleMaximize();
    maximized = await appWindow.isMaximized();
  }

  async function close() {
    await appWindow?.close();
  }

  function onDoubleClick(event: MouseEvent) {
    if ((event.target as HTMLElement | null)?.closest("button")) return;
    void toggleMaximize();
  }
</script>

<header class="titlebar" data-tauri-drag-region ondblclick={onDoubleClick}>
  <div class="titlebar-brand" data-tauri-drag-region>
    <span class="titlebar-mark"><BrandMark size={21} /></span>
    <span class="titlebar-word">HSL</span>
    <span class="titlebar-divider" data-tauri-drag-region></span>
    <span class="titlebar-product" data-tauri-drag-region>Hua Skyrim Launcher</span>
  </div>
  <div class="titlebar-window-controls">
    <button class="window-control" onclick={minimize} title="最小化" aria-label="最小化">
      <Icon name="minimize" size={14} />
    </button>
    <button
      class="window-control"
      onclick={toggleMaximize}
      title={maximized ? "还原" : "最大化"}
      aria-label={maximized ? "还原" : "最大化"}
    >
      <Icon name={maximized ? "restore" : "maximize"} size={13} />
    </button>
    <button class="window-control window-control-close" onclick={close} title="关闭" aria-label="关闭">
      <Icon name="x" size={15} />
    </button>
  </div>
</header>
