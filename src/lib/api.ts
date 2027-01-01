import { Channel, invoke } from "@tauri-apps/api/core";
import { t } from "./i18n.svelte";
import type {
  AiChatResult,
  AiConversation,
  AiConversationSummary,
  AiModelInfo,
  AiProviderInput,
  AiRecommendationResult,
  AiSettingsView,
  AiStreamPayload,
  ArchiveGroupChoice,
  ArchivePreview,
  BaseInfo,
  DataDirChangeResult,
  DataDirInfo,
  Dashboard,
  DownloadedUpdate,
  ErrorCenterReport,
  FavoriteCollection,
  ImportSavesResult,
  InstanceConfigPick,
  InstanceDetail,
  InstancePackageImportResult,
  InstancePackagePick,
  InstancePackageExport,
  InstanceImportResult,
  LaunchResult,
  ModBrowserSettings,
  ModBrowserSettingsInput,
  ModConflictReport,
  NexusCategory,
  NexusDependencyGroup,
  NexusFileVersion,
  NexusModDetail,
  NexusModSummary,
  NexusSearchResult,
  OrderSnapshot,
  PlayStats,
  PresetList,
  PluginOrderReport,
  PreflightReport,
  RepairResult,
  RuntimeStatus,
  SaveBackupSettings,
  SaveDetail,
  StorageCleanupResult,
  StorageUsage,
  Tool,
  ToolRunInfo,
  TranslateResult,
  UpdateInfo
} from "./types";

function cleanError(error: unknown): Error {
  if (typeof error === "string") return new Error(error);
  if (error instanceof Error) return error;
  return new Error(String(error ?? t("未知错误")));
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
  getPlayStats: () => call<PlayStats>("get_play_stats"),
  getLatestSaveDetail: (id: string) =>
    call<SaveDetail | null>("get_latest_save_detail", { id }),
  getSaveDetail: (id: string, fileName: string) =>
    call<SaveDetail>("get_save_detail", { id, fileName }),
  pickFolder: () => call<string | null>("pick_folder"),
  pickArchives: () => call<string[]>("pick_archives"),
  registerBase: (path: string) => call<BaseInfo>("register_base", { path }),
  createInstance: (name: string, accent: string, saveMode: string) =>
    call<InstanceDetail>("create_instance", { name, accent, saveMode }),
  cloneInstance: (id: string) => call<InstanceDetail>("clone_instance", { id }),
  getInstance: (id: string) => call<InstanceDetail>("get_instance", { id }),
  updateInstance: (id: string, name: string | null, accent: string | null) =>
    call<InstanceDetail>("update_instance", { id, name, accent }),
  deleteInstance: (id: string) => call<void>("delete_instance", { id }),
  installMod: (instanceId: string, archivePath: string) =>
    call<InstanceDetail>("install_mod", { instanceId, archivePath }),
  scanArchive: (archivePath: string) => call<ArchivePreview>("scan_archive", { archivePath }),
  getFomodImage: (archivePath: string, imagePath: string) =>
    call<string>("read_fomod_image", { archivePath, imagePath }),
  installModWith: (instanceId: string, archivePath: string, choices: ArchiveGroupChoice[]) =>
    call<InstanceDetail>("install_mod_with", { instanceId, archivePath, choices }),
  installModFomod: (instanceId: string, archivePath: string, selected: string[]) =>
    call<InstanceDetail>("install_mod_fomod", { instanceId, archivePath, selected }),
  setModEnabled: (instanceId: string, modId: string, enabled: boolean) =>
    call<InstanceDetail>("set_mod_enabled", { instanceId, modId, enabled }),
  getModConflicts: (id: string, force = false) =>
    call<ModConflictReport>("get_mod_conflicts", { id, force }),
  getPluginOrder: (id: string) => call<PluginOrderReport>("get_plugin_order", { id }),
  reorderPlugins: (instanceId: string, ordered: string[]) =>
    call<InstanceDetail>("reorder_plugins", { instanceId, ordered }),
  setPluginEnabled: (instanceId: string, pluginName: string, enabled: boolean) =>
    call<InstanceDetail>("set_plugin_enabled", { instanceId, pluginName, enabled }),
  autoSortPlugins: (instanceId: string) =>
    call<InstanceDetail>("auto_sort_plugins", { instanceId }),
  listOrderSnapshots: (id: string) => call<OrderSnapshot[]>("list_order_snapshots", { id }),
  createOrderSnapshot: (id: string, label: string) =>
    call<OrderSnapshot>("create_order_snapshot", { id, label }),
  restoreOrderSnapshot: (id: string, snapshotId: string) =>
    call<InstanceDetail>("restore_order_snapshot", { id, snapshotId }),
  deleteOrderSnapshot: (id: string, snapshotId: string) =>
    call<OrderSnapshot[]>("delete_order_snapshot", { id, snapshotId }),
  setAutoSnapshotKeep: (limit: number) =>
    call<Dashboard>("set_global_auto_snapshot_keep", { limit }),
  setInstanceAutoSnapshotKeep: (instanceId: string, limit: number | null) =>
    call<InstanceDetail>("set_instance_auto_snapshot_keep", { instanceId, limit }),
  listPresets: (instanceId: string) => call<PresetList>("list_presets", { instanceId }),
  createPreset: (instanceId: string, name: string, kind: string, note: string) =>
    call<PresetList>("create_preset", { instanceId, name, kind, note }),
  applyPreset: (instanceId: string, presetId: string) =>
    call<InstanceDetail>("apply_preset", { instanceId, presetId }),
  overwritePreset: (instanceId: string, presetId: string) =>
    call<PresetList>("overwrite_preset", { instanceId, presetId }),
  editPreset: (instanceId: string, presetId: string, name: string | null, note: string | null) =>
    call<PresetList>("edit_preset", { instanceId, presetId, name, note }),
  deletePreset: (instanceId: string, presetId: string) =>
    call<PresetList>("delete_preset", { instanceId, presetId }),
  moveMod: (instanceId: string, modId: string, direction: 1 | -1) =>
    call<InstanceDetail>("move_mod", { instanceId, modId, direction }),
  reorderMods: (instanceId: string, orderedIds: string[]) =>
    call<InstanceDetail>("reorder_mods", { instanceId, orderedIds }),
  removeMod: (instanceId: string, modId: string) =>
    call<InstanceDetail>("remove_mod", { instanceId, modId }),
  launchInstance: (id: string) => call<LaunchResult>("launch_instance", { id }),
  backupSaves: (id: string) => call<InstanceDetail>("backup_saves", { id }),
  deleteSave: (id: string, fileName: string) =>
    call<InstanceDetail>("delete_save", { id, fileName }),
  deleteAllSaves: (id: string) => call<InstanceDetail>("delete_all_saves", { id }),
  readSaveCover: (id: string, fileName: string) =>
    call<string>("read_save_cover", { id, fileName }),
  updateSaveBackupSettings: (id: string, settings: SaveBackupSettings) =>
    call<InstanceDetail>("update_save_backup_settings", { id, settings }),
  renameBackup: (id: string, backupId: string, name: string) =>
    call<InstanceDetail>("rename_backup", { id, backupId, name }),
  deleteBackup: (id: string, backupId: string) =>
    call<InstanceDetail>("delete_backup", { id, backupId }),
  restoreBackup: (id: string, backupId: string) =>
    call<InstanceDetail>("restore_backup", { id, backupId }),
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
  listTools: (instanceId: string) => call<Tool[]>("list_tools", { instanceId }),
  saveTool: (
    instanceId: string,
    toolId: string | null,
    name: string,
    exe: string,
    args: string[],
    cwd: string
  ) => call<Tool[]>("save_tool", { instanceId, toolId, name, exe, args, cwd }),
  deleteTool: (instanceId: string, toolId: string) =>
    call<Tool[]>("delete_tool", { instanceId, toolId }),
  runTool: (instanceId: string, toolId: string) =>
    call<ToolRunInfo>("run_tool", { instanceId, toolId }),
  listToolRuns: (instanceId: string) => call<ToolRunInfo[]>("list_tool_runs", { instanceId }),
  installPandora: (instanceId: string) => call<Tool[]>("install_pandora", { instanceId }),
  pickProgram: () => call<string | null>("pick_program"),
  setLanguage: (language: "zh" | "en") => call<void>("set_language", { language }),
  getModBrowserSettings: () => call<ModBrowserSettings>("get_mod_browser_settings"),
  saveModBrowserSettings: (input: ModBrowserSettingsInput) =>
    call<ModBrowserSettings>("save_mod_browser_settings", { input }),
  clearModBrowserSecret: (kind: "nexus" | "microsoft" | "microsoft_region" | "deepl") =>
    call<ModBrowserSettings>("clear_mod_browser_secret", { kind }),
  nexusSearchMods: (params: {
    query: string;
    sort?: string;
    page?: number;
    pageSize?: number;
    includeAdult?: boolean;
    onlyModManagers?: boolean;
    categories?: string[];
    tags?: string[];
    languages?: string[];
  }) => call<NexusSearchResult>("nexus_search_mods", params),
  nexusListCategories: (includeAdult = false) =>
    call<NexusCategory[]>("nexus_list_categories", { includeAdult }),
  nexusListTags: (includeAdult = false) =>
    call<NexusCategory[]>("nexus_list_tags", { includeAdult }),
  nexusListLanguages: (includeAdult = false) =>
    call<NexusCategory[]>("nexus_list_languages", { includeAdult }),
  nexusRandomMods: (includeAdult = false) =>
    call<NexusSearchResult>("nexus_random_mods", { includeAdult }),
  listModFavorites: () => call<FavoriteCollection[]>("list_mod_favorites"),
  createModFavoriteCollection: (name: string) =>
    call<FavoriteCollection[]>("create_mod_favorite_collection", { name }),
  renameModFavoriteCollection: (collectionId: string, name: string) =>
    call<FavoriteCollection[]>("rename_mod_favorite_collection", { collectionId, name }),
  deleteModFavoriteCollection: (collectionId: string) =>
    call<FavoriteCollection[]>("delete_mod_favorite_collection", { collectionId }),
  removeModsFromFavorites: (collectionId: string | null, modIds: string[]) =>
    call<FavoriteCollection[]>("remove_mods_from_favorites", { collectionId, modIds }),
  setModFavoriteCollections: (
    modSummary: NexusModSummary,
    collectionIds: string[]
  ) =>
    call<FavoriteCollection[]>("set_mod_favorite_collections", {
      modSummary,
      collectionIds
    }),
  nexusGetMod: (modId: string) => call<NexusModDetail>("nexus_get_mod", { modId }),
  nexusListModFiles: (params: {
    modUid: string;
    modId: string;
    modName: string;
    modAuthor: string;
    modVersion: string;
    primaryVersionUid: string;
  }) => call<NexusFileVersion[]>("nexus_list_mod_files", params),
  nexusGetDependencies: (versionUid: string) =>
    call<NexusDependencyGroup[]>("nexus_get_dependencies", { versionUid }),
  nexusOpenModPage: (modId: string, fileId?: string | null) =>
    call<void>("nexus_open_mod_page", { modId, fileId: fileId ?? null }),
  nexusOpenModWebsite: (modId: string) =>
    call<void>("nexus_open_mod_website", { modId }),
  nexusOpenModTranslations: (modId: string) =>
    call<void>("nexus_open_mod_translations", { modId }),
  nexusSearchTranslations: (name: string, language: string) =>
    call<NexusSearchResult>("nexus_search_translations", { name, language }),
  nexusOpenApiKeyPage: () => call<void>("nexus_open_api_key_page"),
  translateTexts: (engine: string, target: string, texts: string[]) =>
    call<TranslateResult>("translate_texts", { engine, target, texts }),
  translateTest: (engine: string, target: string) =>
    call<string>("translate_test", { engine, target }),
  clearTranslationCache: () => call<void>("clear_translation_cache"),
  exportInstanceConfig: (id: string) => call<string | null>("export_instance_config", { id }),
  pickInstanceConfig: (id: string) =>
    call<InstanceConfigPick | null>("pick_instance_config", { id }),
  importInstanceConfig: (id: string, path: string, importIni: boolean) =>
    call<InstanceImportResult>("import_instance_config", { id, path, importIni }),
  pickInstancePackage: (id: string) => call<string | null>("pick_instance_package", { id }),
  exportInstancePackage: (id: string, path: string) =>
    call<InstancePackageExport>("export_instance_package", { id, path }),
  pickInstancePackageImport: (id: string) =>
    call<InstancePackagePick | null>("pick_instance_package_import", { id }),
  importInstancePackage: (id: string, path: string) =>
    call<InstancePackageImportResult>("import_instance_package", { id, path }),
  getStorageUsage: () => call<StorageUsage>("get_storage_usage"),
  clearTempFiles: () => call<StorageCleanupResult>("clear_temp_files"),
  clearStorageTranslationCache: () =>
    call<StorageCleanupResult>("clear_translation_cache_usage"),
  clearInstanceLogs: (id: string) =>
    call<StorageCleanupResult>("clear_instance_logs", { id }),
  clearAutoBackups: (id: string) =>
    call<StorageCleanupResult>("clear_auto_backups", { id }),
  clearConflictCache: (id: string) =>
    call<StorageCleanupResult>("clear_conflict_cache", { id }),
  aiGetSettings: () => call<AiSettingsView>("ai_get_settings"),
  aiSaveProvider: (input: AiProviderInput) =>
    call<AiSettingsView>("ai_save_provider", { input }),
  aiDeleteProvider: (providerId: string) =>
    call<AiSettingsView>("ai_delete_provider", { providerId }),
  aiFetchModels: (providerId: string) =>
    call<AiModelInfo[]>("ai_fetch_models", { providerId }),
  aiFetchModelsPreview: (input: AiProviderInput) =>
    call<AiModelInfo[]>("ai_fetch_models_preview", { input }),
  aiSaveModels: (providerId: string, models: AiModelInfo[]) =>
    call<AiSettingsView>("ai_save_models", { providerId, models }),
  aiSetActiveModel: (model: string | null) =>
    call<AiSettingsView>("ai_set_active_model", { model }),
  aiSetThinkingEffort: (effort: string | null) =>
    call<AiSettingsView>("ai_set_thinking_effort", { effort }),
  aiListConversations: () => call<AiConversationSummary[]>("ai_list_conversations"),
  aiGetConversation: (id: string) =>
    call<AiConversation>("ai_get_conversation", { id }),
  aiDeleteConversation: (id: string) => call<void>("ai_delete_conversation", { id }),
  aiSendMessage: (params: {
    conversationId?: string | null;
    model?: string | null;
    text: string;
    images?: string[];
  }) => call<AiChatResult>("ai_send_message", params),
  aiSendMessageStream: (params: {
    conversationId?: string | null;
    model?: string | null;
    text: string;
    images?: string[];
    onEvent: (event: AiStreamPayload) => void;
  }) => {
    const { onEvent, ...args } = params;
    const channel = new Channel<AiStreamPayload>();
    channel.onmessage = onEvent;
    return call<AiChatResult>("ai_send_message_stream", { ...args, onEvent: channel });
  },
  aiRecommendMods: (params: { request?: string | null }) =>
    call<AiRecommendationResult>("ai_recommend_mods", params)
};

export function errorText(error: unknown): string {
  return cleanError(error).message;
}
