import { api, errorText } from "./api";
import { errorDialog } from "./errorDialog.svelte";
import { formatDurationShort } from "./format";
import { t } from "./i18n.svelte";
import type { GameDialog, RunningGame, RuntimeStatus } from "./types";

const POLL_INTERVAL_MS = 1500;

export const runtime = $state({
  status: { running: [], notices: [] } as RuntimeStatus,
  loaded: false,
  finishedTick: 0,
  pollError: ""
});

const shownErrors = new Set<string>();
let previousRunning = new Set<string>();
let started = false;
let pollTimer: ReturnType<typeof setInterval> | null = null;

function notifyGameError(
  instanceId: string,
  dialog: GameDialog,
  durationMs: number,
  fallbackLogPath: string | null,
  kind: "dialog" | "crash" = "dialog"
) {
  const key = `${instanceId}:${dialog.detectedAt}`;
  if (shownErrors.has(key)) return;
  shownErrors.add(key);

  const logPath = dialog.logPath ?? fallbackLogPath;
  const lines = [
    kind === "crash"
      ? t("游戏在本次运行中崩溃（CrashLogger 已记录崩溃日志）：")
      : t("游戏运行期间检测到游戏进程弹出的错误对话框："),
    "",
    `【${dialog.title}】`,
    dialog.message,
    ""
  ];
  if (durationMs > 0) {
    lines.push(
      t("游戏会话时长：{0}。", [formatDurationShort(durationMs)])
    );
  }
  if (logPath) lines.push(t("错误记录：{0}", [logPath]));
  lines.push("");
  if (kind === "crash") {
    lines.push(t("可点击“导出错误信息”生成包含崩溃日志的诊断报告。"));
  } else {
    lines.push(
      t("这通常由 Mod / SKSE 插件与游戏版本不匹配或缺少前置引起（例如 1.5.97 本体使用了 AE 版插件）。"),
      t("可点击“导出错误信息”生成包含该弹窗内容和相关日志的诊断报告。")
    );
  }
  errorDialog.show({
    title:
      kind === "crash"
        ? t("游戏崩溃：{0}", [dialog.title])
        : t("游戏内错误提示：{0}", [dialog.title]),
    message: lines.join("\n"),
    instanceId
  });
}

function applyStatus(next: RuntimeStatus) {
  const nowRunning = new Set(next.running.map((game) => game.instanceId));
  let disappeared = false;
  if (runtime.loaded) {
    for (const id of previousRunning) {
      if (!nowRunning.has(id)) {
        disappeared = true;
        break;
      }
    }
  }
  previousRunning = nowRunning;
  runtime.status = next;
  runtime.loaded = true;
  runtime.pollError = "";
  if (disappeared) runtime.finishedTick += 1;

  for (const game of next.running) {
    if (game.dialog) notifyGameError(game.instanceId, game.dialog, game.elapsedMs, null);
  }
  for (const notice of next.notices) {
    notifyGameError(
      notice.instanceId,
      {
        title: notice.title,
        message: notice.message,
        detectedAt: notice.detectedAt,
        logPath: notice.logPath
      },
      notice.durationMs,
      notice.logPath,
      notice.kind === "crash" ? "crash" : "dialog"
    );
  }
}

export async function refreshRuntime() {
  try {
    const status = await api.getRuntimeStatus();
    applyStatus(status);
  } catch (error) {
    runtime.pollError = errorText(error);
  }
}

export function startRuntimePolling() {
  if (started) return;
  started = true;
  void refreshRuntime();
  pollTimer = setInterval(() => {
    void refreshRuntime();
  }, POLL_INTERVAL_MS);
}

export function stopRuntimePolling() {
  if (pollTimer) {
    clearInterval(pollTimer);
    pollTimer = null;
  }
  started = false;
}

export function gameFor(instanceId: string): RunningGame | null {
  return runtime.status.running.find((game) => game.instanceId === instanceId) ?? null;
}
