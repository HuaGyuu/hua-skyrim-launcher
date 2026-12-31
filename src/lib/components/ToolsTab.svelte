<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import type { InstanceDetail, PandoraInstallProgress, Tool, ToolRunInfo } from "../types";
  import { api, errorText } from "../api";
  import { formatBytes, formatDateTime } from "../format";
  import { t } from "../i18n.svelte";
  import { toast } from "../toast.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  type Props = {
    detail: InstanceDetail;
    onUpdate: (detail: InstanceDetail) => void;
    locked: boolean;
  };
  let { detail, onUpdate, locked }: Props = $props();

  let tools = $state<Tool[]>([]);
  let runs = $state<ToolRunInfo[]>([]);
  let loading = $state(true);
  let loadError = $state("");

  let formOpen = $state(false);
  let formId = $state<string | null>(null);
  let formName = $state("");
  let formExe = $state("");
  let formArgs = $state("");
  let formCwd = $state("");
  let saving = $state(false);

  let runBusy = $state("");
  let installing = $state(false);
  let installProgress = $state<PandoraInstallProgress | null>(null);
  let deleteTarget = $state<Tool | null>(null);
  let deleting = $state(false);
  let logRun = $state<ToolRunInfo | null>(null);

  let ticket = 0;

  const pandora = $derived(tools.find((tool) => tool.id === "pandora") ?? null);
  const anyRunning = $derived(runs.some((run) => run.state === "running"));

  async function refresh() {
    const mine = ++ticket;
    try {
      const id = detail.summary.id;
      const [nextTools, nextRuns] = await Promise.all([api.listTools(id), api.listToolRuns(id)]);
      if (mine !== ticket) return;
      tools = nextTools;
      runs = nextRuns;
      loadError = "";
    } catch (error) {
      if (mine === ticket) loadError = errorText(error);
    } finally {
      if (mine === ticket) loading = false;
    }
  }

  async function refreshRuns() {
    try {
      runs = await api.listToolRuns(detail.summary.id);
    } catch {
      // 轮询失败不打断界面，下一次刷新再试。
    }
  }

  $effect(() => {
    detail.summary.id;
    loading = true;
    void refresh();
  });

  $effect(() => {
    if (!anyRunning) return;
    const timer = window.setInterval(() => void refreshRuns(), 1200);
    return () => window.clearInterval(timer);
  });

  $effect(() => {
    const pending = listen<PandoraInstallProgress>("pandora-install-progress", (event) => {
      installProgress = event.payload;
    });
    return () => {
      void pending.then((unlisten) => unlisten());
    };
  });

  function startAdd() {
    if (locked) return;
    formId = null;
    formName = "";
    formExe = "";
    formArgs = "";
    formCwd = "";
    formOpen = true;
  }

  function startEdit(tool: Tool) {
    if (locked) return;
    formId = tool.id;
    formName = tool.name;
    formExe = tool.exe;
    formArgs = tool.args.join("\n");
    formCwd = tool.cwd;
    formOpen = true;
  }

  async function browseExe() {
    try {
      const path = await api.pickProgram();
      if (path) formExe = path;
    } catch (error) {
      toast.error(errorText(error));
    }
  }

  async function saveForm() {
    if (locked) return;
    if (!formName.trim()) {
      toast.error(t("工具名称不能为空"));
      return;
    }
    if (!formExe.trim()) {
      toast.error(t("请填写可执行文件路径"));
      return;
    }
    saving = true;
    try {
      const args = formArgs
        .split(/\r?\n/)
        .map((line) => line.trim())
        .filter((line) => line.length > 0);
      tools = await api.saveTool(
        detail.summary.id,
        formId,
        formName.trim(),
        formExe.trim(),
        args,
        formCwd.trim()
      );
      formOpen = false;
      toast.success(t("工具已保存"));
    } catch (error) {
      toast.error(errorText(error), t("保存失败"));
    } finally {
      saving = false;
    }
  }

  async function runTool(tool: Tool) {
    if (locked) return;
    runBusy = tool.id;
    try {
      const run = await api.runTool(detail.summary.id, tool.id);
      runs = [run, ...runs.filter((item) => item.runId !== run.runId)];
      toast.success(t("已启动「{0}」", [tool.name]));
    } catch (error) {
      toast.error(errorText(error), t("运行失败"));
    } finally {
      runBusy = "";
    }
  }

  async function installPandora() {
    if (locked) return;
    installing = true;
    installProgress = { phase: "downloading", downloaded: 0, total: 0 };
    try {
      tools = await api.installPandora(detail.summary.id);
      toast.success(t("Pandora 行为引擎已安装，点「运行」即可生成行为文件"));
    } catch (error) {
      toast.error(errorText(error), t("Pandora 安装失败"));
    } finally {
      installing = false;
      installProgress = null;
    }
  }

  async function confirmDelete() {
    if (locked || !deleteTarget) return;
    deleting = true;
    try {
      const name = deleteTarget.name;
      tools = await api.deleteTool(detail.summary.id, deleteTarget.id);
      deleteTarget = null;
      toast.success(t("已删除工具「{0}」", [name]));
    } catch (error) {
      toast.error(errorText(error), t("删除失败"));
    } finally {
      deleting = false;
    }
  }

  function progressPercent(progress: PandoraInstallProgress | null): number {
    if (!progress || !progress.total) return 0;
    return Math.min(100, Math.round((progress.downloaded / progress.total) * 100));
  }
</script>

<div class="tools-page">
  <section class="panel panel-pad">
    <div class="section-title">
      <h3>{t("行为引擎 · Pandora")}</h3>
      {#if pandora}<span class="tag success">{t("已安装")}</span>{/if}
    </div>
    <p class="lead">
      {t("SkyParkour 等动作 mod 的 behavior 需要行为引擎来生成。Pandora 会下载到本实例的 tools 目录并自动登记为工具，运行时看到的 Mod 环境与启动游戏时一致。")}
    </p>

    {#if installing}
      <div class="install-box">
        <div class="install-row">
          <span class="spinner" style="width:15px;height:15px;"></span>
          <span>
            {#if installProgress?.phase === "extracting"}
              {t("正在解压 Pandora…")}
            {:else}
              {t("正在下载 Pandora…")}
              {#if installProgress}
                {formatBytes(installProgress.downloaded)} / {formatBytes(installProgress.total)}
              {/if}
            {/if}
          </span>
          <span class="install-pct">{progressPercent(installProgress)}%</span>
        </div>
        <div class="progress-track">
          <div class="progress-fill" style={`width:${progressPercent(installProgress)}%`}></div>
        </div>
      </div>
    {:else if pandora}
      <div class="pandora-card">
        <div class="pandora-head">
          <div class="pandora-name">
            <Icon name="spark" size={15} />
            <span>{pandora.name}</span>
            {#if pandora.version}<span class="tag">{pandora.version}</span>{/if}
          </div>
          <div class="tool-actions">
            <button
              class="btn btn-primary btn-sm"
              disabled={locked || anyRunning || runBusy === pandora.id}
              title={locked ? t("游戏运行中，退出后可修改") : undefined}
              onclick={() => void runTool(pandora)}
            >
              {#if runBusy === pandora.id}<span class="spinner" style="width:13px;height:13px;"></span>{/if}
              <Icon name="play" size={13} />{t("运行")}
            </button>
            <button class="btn btn-sm" disabled={installing || locked} onclick={() => void installPandora()}>
              <Icon name="download" size={13} />{t("重新安装")}
            </button>
          </div>
        </div>
        <div class="tool-exe" title={pandora.exe}>{pandora.exe}</div>
        <ol class="steps">
          <li>{t("点「运行」启动 Pandora（会自动带上本实例的输出目录和游戏本体路径）。")}</li>
          <li>{t("在 Pandora 里勾选 SkyParkour 等要生成的补丁，点 Launch 开始生成。")}</li>
          <li>{t("生成结束后回到这里的「运行记录」看退出码和日志；输出写入本实例的 overwrite，下次启动游戏生效。")}</li>
        </ol>
      </div>
    {:else}
      <button class="btn btn-primary" disabled={installing || locked} onclick={() => void installPandora()}>
        <Icon name="download" size={15} />{t("一键下载并安装 Pandora")}
      </button>
      <p class="field-hint">
        {t("从 GitHub 下载 Pandora Behaviour Engine 的最新版（约 200 MB），解压到本实例的 tools 目录，并自动填好输出参数。")}
      </p>
    {/if}
  </section>

  <section class="panel panel-pad">
    <div class="section-title">
      <h3>{t("外部工具")}</h3>
      <button
        class="btn btn-sm"
        onclick={startAdd}
        disabled={locked}
        title={locked ? t("游戏运行中，退出后可修改") : undefined}
      ><Icon name="plus" size={14} />{t("添加工具")}</button>
    </div>
    {#if loading}
      <div class="loading-row"><span class="spinner" style="width:15px;height:15px;"></span>{t("加载中…")}</div>
    {:else if loadError}
      <div class="notice-strip danger">{loadError}</div>
    {:else if tools.length === 0}
      <p class="field-hint">{t("还没有外部工具。可以一键安装 Pandora，或手动添加一个可执行文件。")}</p>
    {:else}
      <div class="tool-list">
        {#each tools as tool (tool.id)}
          <div class="tool-card">
            <div class="tool-main">
              <div class="tool-name">
                {tool.name}
                {#if tool.version}<span class="tag">{tool.version}</span>{/if}
                {#if tool.origin === "pandora"}<span class="tag gold">Pandora</span>{/if}
              </div>
              <div class="tool-exe" title={tool.exe}>{tool.exe}</div>
              {#if tool.args.length > 0}
                <div class="tool-args" title={tool.args.join(" ")}>{tool.args.join(" ")}</div>
              {/if}
            </div>
            <div class="tool-actions">
              <button
                class="btn btn-primary btn-sm"
                disabled={locked || anyRunning || runBusy === tool.id}
                title={locked ? t("游戏运行中，退出后可修改") : undefined}
                onclick={() => void runTool(tool)}
              >
                {#if runBusy === tool.id}<span class="spinner" style="width:13px;height:13px;"></span>{/if}
                <Icon name="play" size={13} />{t("运行")}
              </button>
              <button class="btn btn-sm" onclick={() => startEdit(tool)} disabled={locked}>
                <Icon name="edit" size={13} />{t("编辑")}
              </button>
              <button class="btn btn-sm" onclick={() => (deleteTarget = tool)} disabled={locked}>
                <Icon name="trash" size={13} />{t("删除")}
              </button>
            </div>
          </div>
        {/each}
      </div>
    {/if}
  </section>

  <section class="panel panel-pad">
    <div class="section-title">
      <h3>{t("运行记录")}</h3>
      <button class="btn btn-sm" onclick={() => void refresh()}>
        <Icon name="refresh" size={13} />{t("刷新")}
      </button>
    </div>
    {#if runs.length === 0}
      <p class="field-hint">{t("暂无运行记录")}</p>
    {:else}
      <div class="run-list">
        {#each runs.slice(0, 10) as run (run.runId)}
          <div class="run-row">
            <div class="run-main">
              <span class="run-name">{run.toolName}</span>
              <span class="run-time">{formatDateTime(run.startedAt)}</span>
            </div>
            <div class="run-side">
              {#if run.state === "running"}
                <span class="tag gold">{t("运行中")}</span>
              {:else if run.exitCode === 0}
                <span class="tag success">{t("已退出")}</span>
              {:else}
                <span class="tag danger">{t("退出码 {0}", [run.exitCode ?? "?"])}</span>
              {/if}
              <button class="btn btn-sm" onclick={() => (logRun = run)}>{t("查看日志")}</button>
            </div>
          </div>
        {/each}
      </div>
    {/if}
  </section>
</div>

<Modal
  open={formOpen}
  title={formId ? t("编辑工具") : t("添加外部工具")}
  width="640px"
  onClose={() => {
    if (!saving) formOpen = false;
  }}
>
  <div class="form-row">
    <label class="field-label" for="tool-name">{t("名称")}</label>
    <input id="tool-name" class="input" bind:value={formName} maxlength="80" placeholder={t("例如：Pandora 行为引擎")} />
  </div>
  <div class="form-row">
    <label class="field-label" for="tool-exe">{t("可执行文件")}</label>
    <div class="field-with-button">
      <input id="tool-exe" class="input" bind:value={formExe} placeholder="C:\path\to\tool.exe" />
      <button class="btn btn-sm" onclick={() => void browseExe()}>{t("选择")}</button>
    </div>
  </div>
  <div class="form-row">
    <label class="field-label" for="tool-args">{t("参数")}</label>
    <textarea id="tool-args" class="input" rows="4" bind:value={formArgs}></textarea>
    <p class="field-hint">
      {t("每行一个参数。可用变量：{instance} = 实例目录，{base} = 游戏本体目录，{overwrite} = 实例的 overwrite/data。")}
    </p>
  </div>
  <div class="form-row">
    <label class="field-label" for="tool-cwd">{t("工作目录")}</label>
    <input id="tool-cwd" class="input" bind:value={formCwd} placeholder={t("留空 = 可执行文件所在目录")} />
  </div>
  <div class="form-actions">
    <button class="btn" onclick={() => (formOpen = false)} disabled={saving}>{t("取消")}</button>
    <button class="btn btn-primary" onclick={() => void saveForm()} disabled={saving || locked}>
      {#if saving}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
      {t("保存")}
    </button>
  </div>
</Modal>

<Modal
  open={deleteTarget !== null}
  title={t("删除工具")}
  width="470px"
  onClose={() => {
    if (!deleting) deleteTarget = null;
  }}
>
  <div class="modal-copy">
    {t("确定删除工具「{0}」吗？只会移除这条登记，不会删除它的可执行文件。", [deleteTarget?.name ?? ""])}
  </div>
  <div class="form-actions" style="margin-top:20px;">
    <button class="btn" onclick={() => (deleteTarget = null)} disabled={deleting}>{t("取消")}</button>
    <button class="btn btn-danger" onclick={() => void confirmDelete()} disabled={deleting || locked}>
      {#if deleting}<span class="spinner" style="width:14px;height:14px;"></span>{/if}
      {t("确认删除")}
    </button>
  </div>
</Modal>

<Modal
  open={logRun !== null}
  title={t("运行日志")}
  subtitle={logRun?.toolName ?? ""}
  width="760px"
  onClose={() => (logRun = null)}
>
  <pre class="log-box">{logRun?.logTail || t("（日志为空）")}</pre>
</Modal>

<style>
  .tools-page {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .lead {
    margin: 0 0 14px;
    color: var(--muted);
    font-size: 12.5px;
    line-height: 1.7;
  }

  .field-hint {
    margin: 6px 0 0;
    color: var(--muted-2);
    font-size: 11.5px;
    line-height: 1.6;
  }

  .loading-row {
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--muted);
    font-size: 12.5px;
    padding: 8px 0;
  }

  .install-box {
    border: 1px solid var(--border);
    border-radius: 12px;
    padding: 14px;
    background: var(--surface-soft);
  }

  .install-row {
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--text);
    font-size: 12.5px;
  }

  .install-pct {
    margin-left: auto;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }

  .progress-track {
    height: 6px;
    margin-top: 10px;
    border-radius: 99px;
    background: rgba(var(--accent-rgb), 0.14);
    overflow: hidden;
  }

  .progress-fill {
    height: 100%;
    border-radius: 99px;
    background: var(--accent);
    transition: width 0.2s ease;
  }

  .pandora-card {
    border: 1px solid rgba(var(--accent-rgb), 0.22);
    border-radius: 12px;
    padding: 14px;
    background: rgba(var(--accent-rgb), 0.05);
  }

  .pandora-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  .pandora-name {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--text);
    font-size: 13.5px;
    font-weight: 600;
  }

  .steps {
    margin: 10px 0 0;
    padding-left: 20px;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.8;
  }

  .tool-list {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .tool-card {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
    border: 1px solid var(--border);
    border-radius: 12px;
    padding: 12px 14px;
    background: var(--surface-soft);
  }

  .tool-main {
    min-width: 0;
    flex: 1;
  }

  .tool-name {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    font-size: 13px;
    font-weight: 600;
    color: var(--text);
  }

  .tool-exe {
    margin-top: 4px;
    color: var(--muted-2);
    font-size: 11.5px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .tool-args {
    margin-top: 3px;
    color: var(--muted);
    font-size: 11.5px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  }

  .tool-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    flex-shrink: 0;
  }

  .run-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .run-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 8px 12px;
  }

  .run-main {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .run-name {
    font-size: 12.5px;
    color: var(--text);
  }

  .run-time {
    color: var(--muted-2);
    font-size: 11.5px;
  }

  .run-side {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }

  .field-with-button {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .field-with-button .input {
    flex: 1;
    min-width: 0;
  }

  textarea.input {
    width: 100%;
    min-height: 88px;
    resize: vertical;
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    font-size: 12px;
  }

  .log-box {
    margin: 0;
    padding: 12px;
    max-height: 60vh;
    overflow: auto;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface-soft);
    color: var(--text);
    font-size: 11.5px;
    line-height: 1.55;
    white-space: pre-wrap;
    word-break: break-all;
  }
</style>
