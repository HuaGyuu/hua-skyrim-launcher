import { invoke } from "@tauri-apps/api/core";
import { t } from "./i18n.svelte";
import type {
  ArchiveGroupChoice,
  ArchivePreview,
  BaseInfo,
  DataDirChangeResult,
  DataDirInfo,
  Dashboard,
  DownloadedUpdate,
  ErrorCenterReport,
  ImportSavesResult,
  InstanceDetail,
  LaunchResult,
  PreflightReport,
  RepairResult,
  RuntimeStatus,
  UpdateInfo
} from "./types";

function cleanError(error: unknown): Error {
  if (typeof error === "string") return new Error(error);
  if (error instanceof Error) return error;
  return new Error(String(error ?? t("未知错误", "Unknown error")));
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    throw cleanError(error);
  }
}

export const api = {
  getDashboard: () => call<Dashboard>("get_dashboard"),
  pickFolder: () => call<string | null>("pick_folder"),
  pickArchives: () => call<string[]>("pick_archives"),
  registerBase: (path: string) => call<BaseInfo>("register_base", { path }),
  createInstance: (name: string, accent: string, steamSaves: boolean) =>
    call<InstanceDetail>("create_instance", { name, accent, steamSaves }),
  cloneInstance: (id: string) => call<InstanceDetail>("clone_instance", { id }),
  getInstance: (id: string) => call<InstanceDetail>("get_instance", { id }),
  updateInstance: (id: string, name: string | null, accent: string | null) =>
    call<InstanceDetail>("update_instance", { id, name, accent }),
  deleteInstance: (id: string) => call<void>("delete_instance", { id }),
  installMod: (instanceId: string, archivePath: string) =>
    call<InstanceDetail>("install_mod", { instanceId, archivePath }),
  scanArchive: (archivePath: string) => call<ArchivePreview>("scan_archive", { archivePath }),
  installModWith: (instanceId: string, archivePath: string, choices: ArchiveGroupChoice[]) =>
    call<InstanceDetail>("install_mod_with", { instanceId, archivePath, choices }),
  setModEnabled: (instanceId: string, modId: string, enabled: boolean) =>
    call<InstanceDetail>("set_mod_enabled", { instanceId, modId, enabled }),
  moveMod: (instanceId: string, modId: string, direction: 1 | -1) =>
    call<InstanceDetail>("move_mod", { instanceId, modId, direction }),
  removeMod: (instanceId: string, modId: string) =>
    call<InstanceDetail>("remove_mod", { instanceId, modId }),
  launchInstance: (id: string) => call<LaunchResult>("launch_instance", { id }),
  backupSaves: (id: string) => call<InstanceDetail>("backup_saves", { id }),
  deleteSave: (id: string, fileName: string) =>
    call<InstanceDetail>("delete_save", { id, fileName }),
  scanBases: () => call<BaseInfo[]>("scan_bases"),
  importSaves: (id: string, sourceId: string) =>
    call<ImportSavesResult>("import_saves", { id, sourceId }),
  repairMissingMasters: (id: string) =>
    call<RepairResult>("repair_missing_masters", { id }),
  exportErrorReport: (id: string | null, title: string, message: string) =>
    call<string | null>("export_error_report", { id, title, message }),
  openReportFolder: (path: string) => call<void>("open_report_folder", { path }),
  readLatestLog: (id: string) => call<string | null>("read_latest_log", { id }),
  openInstanceFolder: (id: string) => call<void>("open_instance_folder", { id }),
  openSavesFolder: (id: string) => call<void>("open_saves_folder", { id }),
  openDataFolder: () => call<void>("open_data_folder"),
  openBaseFolder: () => call<void>("open_base_folder"),
  getRuntimeStatus: () => call<RuntimeStatus>("get_runtime_status"),
  stopGame: (id: string) => call<void>("stop_game", { id }),
  getDataDirInfo: () => call<DataDirInfo>("get_data_dir_info"),
  pickDataDir: () => call<string | null>("pick_data_dir"),
  changeDataDir: (path: string) => call<DataDirChangeResult>("change_data_dir", { path }),
  checkUpdate: () => call<UpdateInfo>("check_update"),
  downloadUpdate: (version: string) => call<DownloadedUpdate>("download_update", { version }),
  installUpdate: (path: string) => call<void>("install_update", { path }),
  openReleasePage: () => call<void>("open_release_page"),
  preflightInstance: (id: string) => call<PreflightReport>("preflight_instance", { id }),
  getErrorCenter: (id: string) => call<ErrorCenterReport>("get_error_center", { id }),
  setPapyrusLogging: (instanceId: string, enabled: boolean) =>
    call<void>("set_papyrus_logging", { instanceId, enabled }),
  setLanguage: (language: "zh" | "en") => call<void>("set_language", { language })
};

export function errorText(error: unknown): string {
  return cleanError(error).message;
}
