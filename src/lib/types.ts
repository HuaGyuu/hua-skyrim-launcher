export type Accent = "gold" | "frost" | "ember" | "moss" | "violet" | "rose";

export const ACCENTS: { id: Accent; color: string }[] = [
  { id: "gold", color: "#e8b45a" },
  { id: "frost", color: "#7fd7f0" },
  { id: "ember", color: "#f08b5a" },
  { id: "moss", color: "#86c99a" },
  { id: "violet", color: "#b8a2f2" },
  { id: "rose", color: "#f08ca6" }
];

export type BaseInfo = {
  path: string;
  valid: boolean;
  gameVersion: string | null;
  sksePresent: boolean;
  pluginCount: number;
  warnings: string[];
  errors: string[];
};

export type InstanceSummary = {
  id: string;
  name: string;
  accent: Accent | string;
  steamSaves: boolean;
  /** "new" | "copy" | "mirror" */
  saveMode: string;
  createdAt: number;
  lastPlayedAt: number | null;
  modCount: number;
  enabledModCount: number;
  saveCount: number;
  activePluginCount: number;
  missingMasterCount: number;
  playTimeMs: number;
};

export type PlaySession = {
  startedAt: number;
  endedAt: number;
  durationMs: number;
};

export type PlayDayStat = {
  /** Local calendar date, `YYYY-MM-DD`. */
  date: string;
  durationMs: number;
  sessionCount: number;
};

export type InstancePlayStats = {
  instanceId: string;
  name: string;
  accent: Accent | string;
  totalMs: number;
  days: PlayDayStat[];
  sessions: PlaySession[];
};

export type PlayStats = {
  days: PlayDayStat[];
  instances: InstancePlayStats[];
};

export type ModEntry = {
  id: string;
  name: string;
  enabled: boolean;
  plugins: string[];
  fileCount: number;
  sizeBytes: number;
  rootFileCount: number;
  sourceArchive: string;
  installedAt: number;
  nexusModId?: string | null;
  nexusModName?: string | null;
  nexusFileVersionId?: string | null;
  nexusVersion?: string | null;
  nexusUrl?: string | null;
};

export type ModConflictProvider = {
  modId: string;
  modName: string;
  priority: number;
  sizeBytes: number;
};

export type ModConflict = {
  layer: "data" | "root";
  path: string;
  winnerModId: string;
  winnerModName: string;
  winnerPriority: number;
  differentSize: boolean;
  providers: ModConflictProvider[];
};

export type ModConflictSummary = {
  modId: string;
  modName: string;
  priority: number;
  conflictCount: number;
  wonCount: number;
};

export type ModConflictReport = {
  enabledModCount: number;
  scannedFiles: number;
  uniquePaths: number;
  conflictCount: number;
  differentSizeCount: number;
  truncated: boolean;
  mods: ModConflictSummary[];
  conflicts: ModConflict[];
};

export type PluginOrderEntry = {
  index: number;
  name: string;
  sourceModId: string | null;
  sourceModName: string | null;
  isLight: boolean;
  masterCount: number;
  providerModNames: string[];
  duplicate: boolean;
};

export type PluginOrderReport = {
  total: number;
  duplicatedCount: number;
  manual: boolean;
  entries: PluginOrderEntry[];
  disabled: PluginOrderEntry[];
};

export type SnapshotMod = {
  id: string;
  enabled: boolean;
};

export type OrderSnapshot = {
  id: string;
  label: string;
  createdAt: number;
  kind: "auto" | "manual";
  mods: SnapshotMod[];
  pluginOrder: string[];
  disabledPlugins: string[];
};

export type Preset = {
  id: string;
  name: string;
  kind: "enb" | "cs" | "custom" | string;
  note: string;
  createdAt: number;
  updatedAt: number;
  mods: SnapshotMod[];
  pluginOrder: string[];
  disabledPlugins: string[];
};

export type PresetList = {
  presets: Preset[];
  activeId: string | null;
};

export type SaveEntry = {
  fileName: string;
  modifiedAt: number;
  sizeBytes: number;
  hasCoSave: boolean;
};

export type SavePluginComparison = {
  /** Regular (ESM/ESP) plugins recorded in the save. */
  savedCount: number;
  /** Light (ESL) plugins recorded in the save. */
  savedLightCount: number;
  /** Plugins active in the instance right now. */
  activeCount: number;
  /** All plugins recorded in the save (regular first, then light plugins). */
  savedPlugins: string[];
  /** Plugins recorded in the save that are not active in the instance now. */
  missing: string[];
  /** Active plugins that the save did not record. */
  addedCount: number;
};

export type SaveGameDate = {
  /** Era year, e.g. 201 for 4E 201. */
  year: number;
  /** 0 = Morning Star ... 11 = Evening Star. */
  month: number;
  day: number;
  /** Minutes elapsed since midnight. */
  minuteOfDay: number;
};

export type SaveMiscStat = {
  name: string;
  /** 0 = General, 1 = Quest, 2 = Combat, 3 = Magic, 4 = Crafting, 5 = Crime, 6 = DLC. */
  category: number;
  value: number;
};

export type SaveDetail = {
  fileName: string;
  modifiedAt: number;
  sizeBytes: number;
  hasCoSave: boolean;
  playerName: string;
  playerLevel: number;
  playerLocation: string;
  gameDate: SaveGameDate | null;
  /** Named Misc Stats entries recorded in the save (null if unreadable). */
  miscStats: SaveMiscStat[] | null;
  /** Race editor ID stored in the header, e.g. "NordRace". */
  race: string;
  /** 0 = male, 1 = female. */
  sex: number;
  currentXp: number;
  levelUpXp: number;
  saveNumber: number;
  writtenAt: number | null;
  /** null when the save body could not be decoded. */
  plugins: SavePluginComparison | null;
  /** data:image/png;base64,... cover extracted from the save header. */
  cover: string | null;
};

export type BackupEntry = {
  id: string;
  name: string;
  createdAt: number;
  kind: "auto" | "manual";
  fileCount: number;
  sizeBytes: number;
};

export type SaveBackupSettings = {
  autoEnabled: boolean;
  beforeLaunch: boolean;
  duringGame: boolean;
  onExit: boolean;
  intervalMinutes: number;
  keepAuto: number;
};

export type MissingMaster = {
  plugin: string;
  master: string;
  modName: string | null;
};

export type InstancePaths = {
  root: string;
  mods: string;
  saves: string;
  config: string;
  logs: string;
  backups: string;
};

export type LaunchLogInfo = {
  fileName: string;
  modifiedAt: number;
};

export type InstanceDetail = {
  summary: InstanceSummary;
  mods: ModEntry[];
  saves: SaveEntry[];
  backups: BackupEntry[];
  saveBackup: SaveBackupSettings;
  /** 该实例的自动排序快照保留份数；null 表示跟随全局设置。 */
  autoSnapshotKeep: number | null;
  /** "instance" 表示用实例 Mod 里的 SKSE，"base" 表示用游戏根目录，空串表示都没有。 */
  skseSource: string;
  skseModName: string | null;
  activePlugins: string[];
  missingMasters: MissingMaster[];
  paths: InstancePaths;
  latestLog: LaunchLogInfo | null;
  base: BaseInfo | null;
};

export type Dashboard = {
  base: BaseInfo | null;
  instances: InstanceSummary[];
  dataRoot: string;
  version: string;
  autoSnapshotKeep: number;
};

export type LaunchResult = {
  logPath: string;
  helperPid: number;
};

export type ImportSavesResult = {
  imported: number;
  skipped: number;
  detail: InstanceDetail;
};

export type RepairResult = {
  enabledMods: string[];
  movedMods: string[];
  remainingCount: number;
  detail: InstanceDetail;
};

export type ArchiveGroupKind = "data" | "root" | "config" | "skip";

export type ArchiveGroup = {
  prefix: string;
  kind: ArchiveGroupKind;
  fileCount: number;
  sizeBytes: number;
  samples: string[];
};

export type ArchivePreview = {
  path: string;
  format: string;
  totalFiles: number;
  totalBytes: number;
  groups: ArchiveGroup[];
  fomodPresent: boolean;
  fomodRequiresChoice: boolean;
  fomod: FomodConfig | null;
  warnings: string[];
};

export type FomodFileMapping = {
  source: string;
  destination: string;
  isFolder: boolean;
};

export type FomodPlugin = {
  id: string;
  name: string;
  description: string;
  image: string | null;
  files: FomodFileMapping[];
  selected: boolean;
  locked: boolean;
};

export type FomodGroup = {
  name: string;
  /** SelectAll | SelectAny | SelectExactlyOne | SelectAtMostOne */
  kind: string;
  plugins: FomodPlugin[];
};

export type FomodStep = {
  name: string;
  groups: FomodGroup[];
};

export type FomodConfig = {
  moduleName: string;
  requiredFiles: FomodFileMapping[];
  steps: FomodStep[];
};

export type ModInstallProgress = {
  archivePath: string;
  doneBytes: number;
  totalBytes: number;
  doneFiles: number;
  totalFiles: number;
};

export type ArchiveGroupChoice = {
  prefix: string;
  kind: ArchiveGroupKind;
};

export type GameDialog = {
  title: string;
  message: string;
  detectedAt: number;
  logPath: string | null;
};

export type RunningGame = {
  instanceId: string;
  helperPid: number;
  startedAt: number;
  elapsedMs: number;
  dialog: GameDialog | null;
};

export type GameNotice = {
  id: string;
  instanceId: string;
  kind: "dialog" | "crash";
  title: string;
  message: string;
  detectedAt: number;
  endedAt: number;
  durationMs: number;
  logPath: string | null;
};

export type RuntimeStatus = {
  running: RunningGame[];
  notices: GameNotice[];
};

export type UpdateInfo = {
  currentVersion: string;
  latestVersion: string;
  hasUpdate: boolean;
  releaseName: string;
  releaseNotes: string;
  publishedAt: string;
  htmlUrl: string;
  assetName: string | null;
  assetSize: number | null;
  downloadUrl: string | null;
  checkedAt: number;
};

export type UpdateProgress = {
  downloaded: number;
  total: number;
};

export type DownloadedUpdate = {
  path: string;
  fileName: string;
  sizeBytes: number;
};

export type DataDirInfo = {
  root: string;
  defaultRoot: string;
  isCustom: boolean;
};

export type DataDirChangeResult = {
  dashboard: Dashboard;
  previousRoot: string;
  copiedBytes: number;
  copied: boolean;
};

export type CompatibilityIssue = {
  id: string;
  severity: "error" | "warning" | "info";
  title: string;
  detail: string;
  suggestion: string;
  modName: string | null;
};

export type PreflightReport = {
  instanceId: string;
  gameVersion: string | null;
  checkedAt: number;
  issues: CompatibilityIssue[];
  errorCount: number;
  warningCount: number;
  ok: boolean;
};

export type DiagnosticFinding = {
  source: string;
  severity: string;
  message: string;
  line: number | null;
};

export type DiagnosticLogFile = {
  key: string;
  label: string;
  path: string;
  modifiedAt: number;
  sizeBytes: number;
  content: string;
};

export type ErrorCenterReport = {
  instanceId: string;
  generatedAt: number;
  preflight: PreflightReport;
  findings: DiagnosticFinding[];
  logs: DiagnosticLogFile[];
  papyrusEnabled: boolean;
  notes: string[];
};

export type Tool = {
  id: string;
  name: string;
  exe: string;
  args: string[];
  cwd: string;
  createdAt: number;
  origin: string;
  version: string;
};

export type ToolRunInfo = {
  runId: string;
  instanceId: string;
  toolId: string;
  toolName: string;
  logPath: string;
  startedAt: number;
  finishedAt: number | null;
  exitCode: number | null;
  state: "running" | "exited";
  logTail: string;
};

export type PandoraInstallProgress = {
  phase: "downloading" | "extracting" | "done";
  downloaded: number;
  total: number;
};

// ---------- Mod 浏览（Nexus） ----------

export type NexusModSummary = {
  id: string;
  gameScopedId: string;
  name: string;
  summary: string;
  version: string;
  author: string;
  category: string;
  thumbnailUrl: string;
  endorsements: number;
  downloads: number;
  uniqueDownloads: number;
  fileSizeKb: number;
  createdAt: string;
  updatedAt: string;
  adult: boolean;
  supportsModManagers: boolean;
};

export type NexusSearchResult = {
  mods: NexusModSummary[];
  total: number | null;
  page: number;
  pageSize: number;
  hasMore: boolean;
};

export type NexusCategory = {
  name: string;
  count: number;
};

export type NexusMainFile = {
  id: string;
  gameScopedId: string;
  isPrimary: boolean;
  supportsModManagers: boolean;
};

export type NexusGalleryImage = {
  id: string;
  url: string;
  thumbnailUrl: string;
  title: string;
};

export type NexusModDetail = {
  id: string;
  gameScopedId: string;
  name: string;
  author: string;
  version: string;
  description: string;
  category: string;
  tags: string[];
  languages: string[];
  downloads: number;
  endorsements: number;
  thumbnailUrl: string;
  primaryImageUrl: string;
  galleryImages: NexusGalleryImage[];
  adult: boolean;
  status: string;
  mainFileVersion: NexusMainFile | null;
  url: string;
};

export type FavoriteMod = NexusModSummary & {
  addedAt: number;
};

export type FavoriteCollection = {
  id: string;
  name: string;
  createdAt: number;
  mods: FavoriteMod[];
};

export type NexusFileVersion = {
  modUid: string;
  modId: string;
  modName: string;
  modAuthor: string;
  modVersion: string;
  fileUid: string;
  fileName: string;
  versionUid: string;
  versionGameScopedId: string;
  versionName: string;
  version: string;
  category: string;
  uploadedAt: string;
  isPrimary: boolean;
  fileActive: boolean;
  supportsModManagers: boolean;
  securityScanStatus: string;
  sizeBytes: number;
  description: string;
  modUrl: string;
};

export type NexusDependencyGroup = {
  id: string;
  candidates: NexusFileVersion[];
};

export type TranslationUsage = {
  month: string;
  microsoft: number;
  deepl: number;
  ai: number;
};

export type ModBrowserSettings = {
  downloadDir: string | null;
  autoEnable: boolean;
  translationEnabled: boolean;
  translationEngine: string;
  translationTarget: string;
  translationModel: string | null;
  recommendModel: string | null;
  autoTranslateList: boolean;
  autoTranslateDetail: boolean;
  hasNexusKey: boolean;
  nexusKeyHint: string | null;
  hasMicrosoftKey: boolean;
  microsoftKeyHint: string | null;
  microsoftRegion: string;
  hasDeeplKey: boolean;
  deeplKeyHint: string | null;
  translationUsage: TranslationUsage;
};

export type ModBrowserSettingsInput = {
  downloadDir: string | null;
  autoEnable: boolean;
  translationEnabled: boolean;
  translationEngine: string;
  translationTarget: string;
  translationModel?: string | null;
  recommendModel?: string | null;
  autoTranslateList: boolean;
  autoTranslateDetail: boolean;
  nexusApiKey?: string | null;
  microsoftApiKey?: string | null;
  microsoftRegion?: string | null;
  deeplApiKey?: string | null;
};

export type TranslateResult = {
  translations: string[];
  engine: string;
  target: string;
  cached: number;
  usedChars: number;
};

export type InstanceImportPreview = {
  sourceName: string;
  exportedAt: number;
  appVersion: string;
  targetName: string;
  totalMods: number;
  matchedMods: number;
  missingMods: string[];
  extraMods: number;
  enabledChanges: number;
  presetCount: number;
  hasIni: boolean;
  iniFiles: string[];
  warnings: string[];
};

export type InstanceConfigPick = {
  path: string;
  preview: InstanceImportPreview;
};

export type InstanceImportResult = {
  matchedMods: number;
  missingMods: number;
  importedPresets: number;
  skippedPresets: number;
  iniImported: boolean;
  iniBackupDir: string | null;
  detail: InstanceDetail;
};

export type InstancePackageExport = {
  path: string;
  archiveBytes: number;
  fileCount: number;
  sourceBytes: number;
};

export type InstanceExportProgress = {
  archivePath: string;
  doneBytes: number;
  totalBytes: number;
  doneFiles: number;
  totalFiles: number;
};

export type InstancePackagePreview = {
  sourceName: string;
  appVersion: string;
  exportedAt: number;
  targetName: string;
  modCount: number;
  fileCount: number;
  totalBytes: number;
  folders: string[];
  excluded: string[];
  warnings: string[];
};

export type InstancePackagePick = {
  path: string;
  preview: InstancePackagePreview;
};

export type InstancePackageImportResult = {
  detail: InstanceDetail;
  fileCount: number;
  totalBytes: number;
};

export type InstanceImportProgress = {
  archivePath: string;
  doneBytes: number;
  totalBytes: number;
  doneFiles: number;
  totalFiles: number;
};

export type StorageModSize = {
  id: string;
  name: string;
  enabled: boolean;
  bytes: number;
};

export type StorageInstanceUsage = {
  id: string;
  name: string;
  accent: string;
  totalBytes: number;
  modsBytes: number;
  savesBytes: number;
  backupsBytes: number;
  logsBytes: number;
  overwriteBytes: number;
  configBytes: number;
  otherBytes: number;
  conflictCacheBytes: number;
  modSizes: StorageModSize[];
  modCount: number;
  saveCount: number;
  backupCount: number;
  autoBackupCount: number;
  running: boolean;
};

export type StorageUsage = {
  root: string;
  computedAt: number;
  totalBytes: number;
  instancesBytes: number;
  runtimeBytes: number;
  cacheBytes: number;
  tempBytes: number;
  otherBytes: number;
  instances: StorageInstanceUsage[];
  runningCount: number;
};

export type StorageCleanupResult = {
  freedBytes: number;
  removedFiles: number;
  usage: StorageUsage;
};

export type AiModelInfo = {
  id: string;
  name: string;
  contextLength: number | null;
  maxOutput: number | null;
  /** 供应商模型信息中声明的思考强度档位；为空时前端使用通用 low/medium/high。 */
  reasoningEfforts?: string[];
};

export type AiProviderView = {
  id: string;
  name: string;
  baseUrl: string;
  protocol: string;
  hasKey: boolean;
  keyHint: string | null;
  models: AiModelInfo[];
};

export type AiSettingsView = {
  providers: AiProviderView[];
  activeModel: string | null;
  thinkingEffort: string;
};

export type AiProviderInput = {
  id?: string | null;
  providerId?: string | null;
  name: string;
  baseUrl: string;
  protocol?: string | null;
  models?: AiModelInfo[] | null;
  apiKey?: string | null;
};

export type AiUsage = {
  promptTokens: number;
  completionTokens: number;
  totalTokens: number;
  cachedTokens: number;
};

export type AiImageAttachment = {
  mediaType: string;
  data: string;
};

export type AiChatMessage = {
  id: string;
  role: string;
  content: string;
  createdAt: number;
  model?: string | null;
  toolSummary: string[];
  reasoning?: string;
  usage?: AiUsage | null;
  images?: AiImageAttachment[];
};

export type AiStreamPayload = {
  kind: "content" | "reasoning" | "reset" | "tool";
  delta?: string;
  label?: string;
};

export type AiConversation = {
  id: string;
  title: string;
  createdAt: number;
  updatedAt: number;
  model: string;
  messages: AiChatMessage[];
};

export type AiConversationSummary = {
  id: string;
  title: string;
  createdAt: number;
  updatedAt: number;
  model: string;
  messageCount: number;
};

export type AiChatResult = {
  conversation: AiConversation;
  reply: string;
  toolCalls: string[];
  usage?: AiUsage | null;
};

export type AiRecommendedMod = {
  mod: NexusModSummary;
  reason: string;
};

export type AiRecommendationResult = {
  mode: "auto" | "request" | string;
  instances: string[];
  favoriteCount?: number;
  profile: string;
  summary: string;
  request: string;
  model: string;
  items: AiRecommendedMod[];
};
