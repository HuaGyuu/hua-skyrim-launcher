export type AiAssistantTab = "chat" | "settings";

/**
 * 全局 AI 助手抽屉状态。侧边栏、报错弹窗、Mod 浏览设置与页面刷新都通过
 * 这个 store 协作：弹窗可预填问题并请求自动发送，写入操作后递增 mutationTick
 * 让总览与当前实例重新拉取数据。
 */
class AiAssistantStore {
  open = $state(false);
  tab = $state<AiAssistantTab>("chat");
  draft = $state("");
  /** 每次从外部预填问题时递增，抽屉据此切到对话并聚焦输入框。 */
  prefillTick = $state(0);
  /** AI 通过工具修改了启动器数据时递增。 */
  mutationTick = $state(0);
  /** AI 供应商或模型配置变化时递增。 */
  settingsTick = $state(0);

  openDrawer(tab: AiAssistantTab = "chat") {
    this.tab = tab;
    this.open = true;
  }

  close() {
    this.open = false;
  }

  /** 打开抽屉并预填一段可编辑的问题（例如来自报错弹窗），不会自动发送。 */
  ask(question: string) {
    this.draft = question;
    this.tab = "chat";
    this.open = true;
    this.prefillTick += 1;
  }

  notifyMutated() {
    this.mutationTick += 1;
  }

  notifySettingsChanged() {
    this.settingsTick += 1;
  }
}

export const aiAssistant = new AiAssistantStore();
