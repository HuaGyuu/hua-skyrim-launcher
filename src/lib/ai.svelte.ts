export type AiAssistantTab = "chat" | "settings";

/**
 * 全局 AI 页面状态。侧边栏、报错弹窗与 Mod 浏览设置通过它切换页面或标签，
 * 输入草稿、当前对话与历史侧栏开合状态在页面切换后保留。
 */
class AiAssistantStore {
  tab = $state<AiAssistantTab>("chat");
  draft = $state("");
  sidebarOpen = $state(true);
  conversationId = $state<string | null>(null);
  /** 每次从外部预填问题时递增，AI 页面据此聚焦输入框。 */
  prefillTick = $state(0);
  /** AI 通过工具修改了启动器数据时递增。 */
  mutationTick = $state(0);
  /** AI 供应商或模型配置变化时递增。 */
  settingsTick = $state(0);
  /** 每次请求把主界面切到 AI 页面时递增。 */
  navigateTick = $state(0);

  openPage(tab: AiAssistantTab = "chat") {
    this.tab = tab;
    this.navigateTick += 1;
  }

  openSettings() {
    this.openPage("settings");
  }

  /** 打开 AI 页面并预填一段可编辑的问题（例如来自报错弹窗），不会自动发送。 */
  ask(question: string) {
    this.draft = question;
    this.tab = "chat";
    this.conversationId = null;
    this.prefillTick += 1;
    this.navigateTick += 1;
  }

  notifyMutated() {
    this.mutationTick += 1;
  }

  notifySettingsChanged() {
    this.settingsTick += 1;
  }
}

export const aiAssistant = new AiAssistantStore();
