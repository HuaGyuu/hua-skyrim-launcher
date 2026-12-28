import { t } from "./i18n.svelte";

export type ToastKind = "success" | "error" | "info";

export type ToastItem = {
  id: number;
  kind: ToastKind;
  message: string;
  title?: string;
};

class ToastStore {
  items = $state<ToastItem[]>([]);
  #nextId = 1;

  push(kind: ToastKind, message: string, title?: string): number {
    const id = this.#nextId++;
    this.items.push({ id, kind, message, title });
    setTimeout(() => this.dismiss(id), kind === "error" ? 7000 : 4200);
    return id;
  }

  success(message: string, title = t("完成", "Done")) {
    return this.push("success", message, title);
  }

  error(message: string, title = t("出错了", "Something went wrong")) {
    return this.push("error", message, title);
  }

  info(message: string, title = t("提示", "Notice")) {
    return this.push("info", message, title);
  }

  dismiss(id: number) {
    this.items = this.items.filter((item) => item.id !== id);
  }
}

export const toast = new ToastStore();
