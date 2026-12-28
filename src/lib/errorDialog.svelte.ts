import { t } from "./i18n.svelte";

export type ErrorDialogOptions = {
  title: string;
  message: string;
  instanceId?: string | null;
};

class ErrorDialogStore {
  open = $state(false);
  title = $state("");
  message = $state("");
  instanceId = $state<string | null>(null);
  /** 每次 show 递增，组件据此重置复制/导出状态。 */
  version = $state(0);

  show(options: ErrorDialogOptions) {
    this.title = options.title || t("错误", "Error");
    this.message = options.message;
    this.instanceId = options.instanceId ?? null;
    this.version += 1;
    this.open = true;
  }

  close() {
    this.open = false;
  }
}

export const errorDialog = new ErrorDialogStore();
