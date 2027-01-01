use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginRef {
    pub name: String,
    #[serde(default)]
    pub masters: Vec<String>,
    #[serde(default)]
    pub is_light: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    #[serde(default)]
    pub base_path: Option<String>,
    #[serde(default)]
    pub schema_version: u32,
    /// How many automatic order snapshots to keep when an instance has no
    /// override of its own. None means the default (30).
    #[serde(default)]
    pub auto_snapshot_keep: Option<u32>,
    /// Settings of the built-in Mod browser (Nexus search, downloads,
    /// translation). Secrets are stored separately via Windows DPAPI.
    #[serde(default)]
    pub mod_browser: ModBrowserConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            base_path: None,
            schema_version: 1,
            auto_snapshot_keep: None,
            mod_browser: ModBrowserConfig::default(),
        }
    }
}

fn default_translation_engine() -> String {
    "microsoft".to_string()
}

fn default_translation_target() -> String {
    "app".to_string()
}

/// Non-secret settings of the built-in Mod browser page.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModBrowserConfig {
    /// Folder used when no instance is selected.
    #[serde(default)]
    pub download_dir: Option<String>,
    /// Whether freshly downloaded mods are enabled after import.
    #[serde(default = "default_true")]
    pub auto_enable: bool,
    #[serde(default = "default_true")]
    pub translation_enabled: bool,
    /// `microsoft` or `deepl`.
    #[serde(default = "default_translation_engine")]
    pub translation_engine: String,
    /// `app` (follow the launcher language), `zh-Hans`, `en-US`, `ja`, `ko`.
    #[serde(default = "default_translation_target")]
    pub translation_target: String,
  /// Model reference (`providerId::modelId`) used when
  /// `translation_engine` is `ai`. None falls back to the chat model.
  #[serde(default)]
  pub translation_model: Option<String>,
  /// Model reference used by the AI recommendation tab in the Mod browser.
  #[serde(default)]
  pub recommend_model: Option<String>,
  #[serde(default)]
  pub auto_translate_list: bool,
    #[serde(default)]
    pub auto_translate_detail: bool,
}

impl Default for ModBrowserConfig {
    fn default() -> Self {
        Self {
            download_dir: None,
            auto_enable: true,
            translation_enabled: true,
            translation_engine: default_translation_engine(),
      translation_target: default_translation_target(),
      translation_model: None,
      recommend_model: None,
      auto_translate_list: false,
            auto_translate_detail: false,
        }
    }
}

/// Extra options used when a downloaded archive is imported into an instance.
#[derive(Debug, Clone, Default)]
pub struct InstallModMeta {
    pub name: Option<String>,
    pub enabled: bool,
    pub nexus_mod_id: Option<String>,
    pub nexus_mod_name: Option<String>,
    pub nexus_file_version_id: Option<String>,
    pub nexus_version: Option<String>,
    pub nexus_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModEntry {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    #[serde(default)]
    pub plugins: Vec<String>,
    #[serde(default)]
    pub file_count: u64,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub root_file_count: u64,
    #[serde(default)]
    pub source_archive: String,
    #[serde(default)]
    pub installed_at: i64,
    /// Plugin headers (masters / light flag) kept for load-order calculation.
    /// Not part of the UI contract; the frontend simply ignores this field.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plugin_headers: Vec<PluginRef>,
    /// Nexus Mods provenance, filled for Mods installed from the built-in
    /// browser. Older Mods and locally imported archives leave these empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nexus_mod_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nexus_mod_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nexus_file_version_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nexus_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nexus_url: Option<String>,
}

impl ModEntry {
    pub fn effective_plugin_headers(&self) -> Vec<PluginRef> {
        if !self.plugin_headers.is_empty() {
            return self.plugin_headers.clone();
        }
        self.plugins
            .iter()
            .map(|name| PluginRef {
                name: name.clone(),
                masters: Vec::new(),
                is_light: false,
            })
            .collect()
    }
}

/// One Mod that provides a conflicting file, ordered by priority.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModConflictProvider {
    pub mod_id: String,
    pub mod_name: String,
    /// 1-based position in the Mod list (1 = highest priority).
    pub priority: usize,
    pub size_bytes: u64,
}

/// A relative path that is provided by two or more enabled Mods.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModConflict {
    /// `data` for `Data\...`, `root` for the game root.
    pub layer: String,
    /// Display path, e.g. `Data\textures\...`.
    pub path: String,
    pub winner_mod_id: String,
    pub winner_mod_name: String,
    pub winner_priority: usize,
    /// True when the providers' file sizes differ (content likely differs).
    pub different_size: bool,
    /// Providers from highest to lowest priority; the first one wins.
    pub providers: Vec<ModConflictProvider>,
}

/// Per-Mod conflict counts shown next to a Mod in the Mod list.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModConflictSummary {
    pub mod_id: String,
    pub mod_name: String,
    pub priority: usize,
    pub conflict_count: usize,
    pub won_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModConflictReport {
    pub enabled_mod_count: usize,
    /// Total files walked across the enabled Mods' data/root layers.
    pub scanned_files: usize,
    /// Distinct relative paths seen across the enabled Mods.
    pub unique_paths: usize,
    /// Number of paths provided by two or more enabled Mods.
    pub conflict_count: usize,
    /// Conflicts whose providers have different file sizes.
    pub different_size_count: usize,
    pub truncated: bool,
    pub mods: Vec<ModConflictSummary>,
    pub conflicts: Vec<ModConflict>,
}

/// One entry of the computed ESP / ESL load order.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginOrderEntry {
    /// 1-based position in the load order.
    pub index: usize,
    pub name: String,
    pub source_mod_id: Option<String>,
    pub source_mod_name: Option<String>,
    pub is_light: bool,
    pub master_count: usize,
    /// Enabled Mods that provide this plugin name, highest priority first.
    pub provider_mod_names: Vec<String>,
    /// True when more than one enabled Mod provides the same plugin name.
    pub duplicate: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginOrderReport {
    pub total: usize,
    pub duplicated_count: usize,
    /// True when the user saved a manual plugin order (`plugin_order` is set).
    pub manual: bool,
    pub entries: Vec<PluginOrderEntry>,
    /// Individually disabled plugins (not part of `entries`).
    pub disabled: Vec<PluginOrderEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotMod {
    pub id: String,
    pub enabled: bool,
}

/// One point-in-time copy of the Mod order / enabled state / plugin order.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OrderSnapshot {
    pub id: String,
    pub label: String,
    pub created_at: i64,
    /// `auto` for snapshots recorded after a change, `manual` for named saves.
    pub kind: String,
    pub mods: Vec<SnapshotMod>,
    pub plugin_order: Vec<String>,
    pub disabled_plugins: Vec<String>,
}

/// A named state preset (for example one ENB setup or one Community Shaders
/// setup). Applying it restores the same fields an `OrderSnapshot` stores.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub id: String,
    pub name: String,
    /// `enb`, `cs` or `custom`.
    pub kind: String,
    #[serde(default)]
    pub note: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub mods: Vec<SnapshotMod>,
    pub plugin_order: Vec<String>,
    pub disabled_plugins: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetList {
    pub presets: Vec<Preset>,
    /// The preset whose stored state matches the instance right now.
    pub active_id: Option<String>,
}

fn default_true() -> bool {
    true
}

fn default_interval() -> u32 {
    30
}

fn default_keep() -> u32 {
    12
}

fn default_save_mode() -> String {
    "new".to_string()
}

/// Save backup policy of one instance. Automatic backups are off by default;
/// once enabled the pre-launch snapshot is the default trigger and the rest are
/// opt-in.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveBackupSettings {
    #[serde(default)]
    pub auto_enabled: bool,
    #[serde(default = "default_true")]
    pub before_launch: bool,
    #[serde(default)]
    pub during_game: bool,
    #[serde(default)]
    pub on_exit: bool,
    #[serde(default = "default_interval")]
    pub interval_minutes: u32,
    #[serde(default = "default_keep")]
    pub keep_auto: u32,
}

impl Default for SaveBackupSettings {
    fn default() -> Self {
        Self {
            auto_enabled: false,
            before_launch: true,
            during_game: false,
            on_exit: false,
            interval_minutes: default_interval(),
            keep_auto: default_keep(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceMeta {
    pub id: String,
    pub name: String,
    pub accent: String,
    pub created_at: i64,
    #[serde(default)]
    pub last_played_at: Option<i64>,
    /// True when this instance was created from the saves that Steam Cloud
    /// keeps in Documents\My Games\Skyrim Special Edition\Saves.
    /// Kept for older instance.json files; `save_mode` is authoritative.
    #[serde(default)]
    pub steam_saves: bool,
    /// Where this instance takes its saves from:
    /// - `new`: start empty.
    /// - `copy`: copy the Steam Cloud saves once, at creation.
    /// - `mirror`: keep the instance saves and the Steam Cloud save folder in
    ///   sync on every launch and exit, so Steam Cloud uploads the new saves.
    #[serde(default = "default_save_mode")]
    pub save_mode: String,
    #[serde(default)]
    pub mods: Vec<ModEntry>,
    /// Optional user-defined plugin load order (plugin names, top to bottom).
    /// Empty means the deterministic automatic order is used.
    #[serde(default)]
    pub plugin_order: Vec<String>,
    /// Plugin names the user switched off individually (case-insensitive).
    #[serde(default)]
    pub disabled_plugins: Vec<String>,
    /// Total time (milliseconds) the game ran while launched from this instance.
    #[serde(default)]
    pub play_time_ms: u64,
    /// Save backup policy; older instance.json files fall back to the defaults.
    #[serde(default)]
    pub save_backup: SaveBackupSettings,
    /// Per-instance override for the number of automatic order snapshots to
    /// keep. None falls back to the global setting in config.json.
    #[serde(default)]
    pub auto_snapshot_keep: Option<u32>,
}

impl InstanceMeta {
    /// Resolves the save mode, upgrading instances created before the mode was
    /// stored explicitly.
    pub fn effective_save_mode(&self) -> String {
        if self.save_mode == "copy" || self.save_mode == "mirror" || self.save_mode == "new" {
            // An explicit "new" is only trustworthy when the legacy flag agrees
            // with it, so old instances created with Steam saves keep working.
            if self.save_mode != "new" || !self.steam_saves {
                return self.save_mode.clone();
            }
        }
        if self.steam_saves {
            "copy".to_string()
        } else {
            "new".to_string()
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BaseInfo {
    pub path: String,
    pub valid: bool,
    pub game_version: Option<String>,
    pub skse_present: bool,
    pub plugin_count: usize,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
    #[serde(skip)]
    pub plugins: Vec<PluginRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MissingMaster {
    pub plugin: String,
    pub master: String,
    pub mod_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveEntry {
    pub file_name: String,
    pub modified_at: i64,
    pub size_bytes: u64,
    pub has_co_save: bool,
}

/// How the plugins recorded in a save compare with the instance's current
/// active plugin list.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavePluginComparison {
    /// Regular (ESM/ESP) plugins recorded in the save.
    pub saved_count: usize,
    /// Light (ESL) plugins recorded in the save.
    pub saved_light_count: usize,
    /// Plugins active in the instance right now.
    pub active_count: usize,
    /// All plugins recorded in the save (regular first, then light plugins).
    pub saved_plugins: Vec<String>,
    /// Plugins the save was written with that are not active in the instance now.
    pub missing: Vec<String>,
    /// Active plugins that the save did not record.
    pub added_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveGameDate {
    /// Era year, e.g. 201 for 4E 201.
    pub year: u32,
    /// 0 = Morning Star ... 11 = Evening Star.
    pub month: u32,
    pub day: u32,
    /// Minutes elapsed since midnight.
    pub minute_of_day: u32,
}

/// One entry of the save's Misc Stats section (in-game statistics screen).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveMiscStat {
    pub name: String,
    /// 0 = General, 1 = Quest, 2 = Combat, 3 = Magic, 4 = Crafting,
    /// 5 = Crime, 6 = DLC.
    pub category: u8,
    pub value: i32,
}

/// Read-only details of one `.ess` save, shown on the home page.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveDetail {
    pub file_name: String,
    pub modified_at: i64,
    pub size_bytes: u64,
    pub has_co_save: bool,
    pub player_name: String,
    pub player_level: u32,
    pub player_location: String,
    /// In-game calendar date and time from the save's Global Variables.
    pub game_date: Option<SaveGameDate>,
    /// Named statistics stored in the save's Misc Stats block.
    pub misc_stats: Option<Vec<SaveMiscStat>>,
    /// Race editor ID stored in the header, e.g. "NordRace".
    pub race: String,
    /// 0 = male, 1 = female; other values are passed through.
    pub sex: u16,
    pub current_xp: f32,
    pub level_up_xp: f32,
    pub save_number: u32,
    /// Write time embedded in the save header, in Unix milliseconds.
    pub written_at: Option<i64>,
    /// `None` when the save body could not be decoded; the header fields
    /// above are still available in that case.
    pub plugins: Option<SavePluginComparison>,
    /// `data:image/png;base64,...` cover, filled in by the command layer.
    pub cover: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupEntry {
    pub id: String,
    /// User facing label; empty means the frontend shows its default name.
    #[serde(default)]
    pub name: String,
    pub created_at: i64,
    pub kind: String,
    pub file_count: usize,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstancePaths {
    pub root: String,
    pub mods: String,
    pub saves: String,
    pub config: String,
    pub logs: String,
    pub backups: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchLogInfo {
    pub file_name: String,
    pub modified_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceSummary {
    pub id: String,
    pub name: String,
    pub accent: String,
    pub created_at: i64,
    pub last_played_at: Option<i64>,
    pub mod_count: usize,
    pub enabled_mod_count: usize,
    pub save_count: usize,
    pub steam_saves: bool,
    /// One of: new, copy, mirror.
    #[serde(default)]
    pub save_mode: String,
    pub active_plugin_count: usize,
    pub missing_master_count: usize,
    #[serde(default)]
    pub play_time_ms: u64,
}

/// One finished play session: a single launch of an instance.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlaySession {
    pub started_at: i64,
    pub ended_at: i64,
    pub duration_ms: u64,
}

/// Playtime totals for one local calendar day (`YYYY-MM-DD`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlayDayStat {
    pub date: String,
    pub duration_ms: u64,
    pub session_count: usize,
}

/// Daily playtime details for one instance.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstancePlayStats {
    pub instance_id: String,
    pub name: String,
    pub accent: String,
    /// Authoritative total accumulated in `instance.json`.
    pub total_ms: u64,
    pub days: Vec<PlayDayStat>,
    pub sessions: Vec<PlaySession>,
}

/// Payload of `get_play_stats`: daily totals across all instances plus the
/// per-instance breakdown.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayStats {
    pub days: Vec<PlayDayStat>,
    pub instances: Vec<InstancePlayStats>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceDetail {
    pub summary: InstanceSummary,
    pub mods: Vec<ModEntry>,
    pub saves: Vec<SaveEntry>,
    pub backups: Vec<BackupEntry>,
    pub save_backup: SaveBackupSettings,
    /// Per-instance override for the automatic order snapshot limit.
    #[serde(default)]
    pub auto_snapshot_keep: Option<u32>,
    /// Where the SKSE runtime used for this instance comes from: "instance"
    /// when an enabled Mod supplies `skse64_loader.exe`, "base" when the game
    /// root does, and empty when neither has it.
    #[serde(default)]
    pub skse_source: String,
    /// Name of the Mod that supplies SKSE, when `skse_source` is "instance".
    #[serde(default)]
    pub skse_mod_name: Option<String>,
    pub active_plugins: Vec<String>,
    pub missing_masters: Vec<MissingMaster>,
    pub paths: InstancePaths,
    pub latest_log: Option<LaunchLogInfo>,
    pub base: Option<BaseInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveImportResult {
    /// Number of .ess save files copied from the source instance.
    pub imported: usize,
    /// Number of .ess save files skipped because a file with the same name
    /// already exists in the target instance.
    pub skipped: usize,
    pub detail: InstanceDetail,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepairResult {
    /// Mods that were switched on because they provide a missing master.
    pub enabled_mods: Vec<String>,
    /// Mods whose priority was lowered so they load before their dependents.
    pub moved_mods: Vec<String>,
    /// Missing masters that are still unresolved after the repair pass.
    pub remaining_count: usize,
    pub detail: InstanceDetail,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveGroup {
    /// Empty string means files placed directly at the archive root.
    pub prefix: String,
    /// One of: data, root, config, skip.
    pub kind: String,
    pub file_count: usize,
    pub size_bytes: u64,
    /// A few representative paths, for the import wizard preview.
    pub samples: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchivePreview {
    pub path: String,
    pub format: String,
    pub total_files: usize,
    pub total_bytes: u64,
    pub groups: Vec<ArchiveGroup>,
    pub fomod_present: bool,
    pub fomod_requires_choice: bool,
    /// Parsed FOMOD wizard, when the archive ships a readable ModuleConfig.xml.
    #[serde(default)]
    pub fomod: Option<FomodConfig>,
    pub warnings: Vec<String>,
}

/// One `<file>` / `<folder>` mapping inside a FOMOD plugin entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FomodFileMapping {
    pub source: String,
    /// Destination relative to the game `Data` folder; empty means Data root.
    pub destination: String,
    pub is_folder: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FomodPlugin {
    /// Stable identifier (`s0g1p2`) the import wizard sends back.
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub files: Vec<FomodFileMapping>,
    /// True for `Required` / `Recommended` entries, which start selected.
    #[serde(default)]
    pub selected: bool,
    /// True when the entry cannot be deselected.
    #[serde(default)]
    pub locked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FomodGroup {
    pub name: String,
    /// SelectAll, SelectAny, SelectExactlyOne or SelectAtMostOne.
    pub kind: String,
    pub plugins: Vec<FomodPlugin>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FomodStep {
    pub name: String,
    pub groups: Vec<FomodGroup>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FomodConfig {
    pub module_name: String,
    /// Files the FOMOD declares under `<requiredInstallFiles>`: they are
    /// installed unconditionally, regardless of the optional selections.
    #[serde(default)]
    pub required_files: Vec<FomodFileMapping>,
    pub steps: Vec<FomodStep>,
}

/// Payload of the `mod-install-progress` event emitted while a Mod archive is
/// being unpacked.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModInstallProgress {
    pub archive_path: String,
    pub done_bytes: u64,
    pub total_bytes: u64,
    pub done_files: usize,
    pub total_files: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveGroupChoice {
    pub prefix: String,
    /// One of: data, root, config, skip.
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Dashboard {
    pub base: Option<BaseInfo>,
    pub instances: Vec<InstanceSummary>,
    pub data_root: String,
    pub version: String,
    /// The global default for how many automatic order snapshots to keep.
    #[serde(default)]
    pub auto_snapshot_keep: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchResult {
    pub log_path: String,
    pub helper_pid: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameDialog {
    pub title: String,
    pub message: String,
    pub detected_at: i64,
    pub log_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningGame {
    pub instance_id: String,
    pub helper_pid: u32,
    pub started_at: i64,
    pub elapsed_ms: u64,
    pub dialog: Option<GameDialog>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameNotice {
    pub id: String,
    pub instance_id: String,
    /// `dialog` for a captured in-game error dialog, `crash` for a CrashLogger report.
    #[serde(default)]
    pub kind: String,
    pub title: String,
    pub message: String,
    pub detected_at: i64,
    pub ended_at: i64,
    pub duration_ms: u64,
    pub log_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeStatus {
    pub running: Vec<RunningGame>,
    pub notices: Vec<GameNotice>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_name: String,
    pub release_notes: String,
    pub published_at: String,
    pub html_url: String,
    pub asset_name: Option<String>,
    pub asset_size: Option<u64>,
    pub download_url: Option<String>,
    pub checked_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    pub downloaded: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadedUpdate {
    pub path: String,
    pub file_name: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataDirInfo {
    pub root: String,
    pub default_root: String,
    pub is_custom: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataDirChangeResult {
    pub dashboard: Dashboard,
    pub previous_root: String,
    pub copied_bytes: u64,
    pub copied: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompatibilityIssue {
    pub id: String,
    /// One of: error, warning, info.
    pub severity: String,
    pub title: String,
    pub detail: String,
    pub suggestion: String,
    pub mod_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreflightReport {
    pub instance_id: String,
    pub game_version: Option<String>,
    pub checked_at: i64,
    pub issues: Vec<CompatibilityIssue>,
    pub error_count: usize,
    pub warning_count: usize,
    pub ok: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticFinding {
    pub source: String,
    pub severity: String,
    pub message: String,
    pub line: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticLogFile {
    pub key: String,
    pub label: String,
    pub path: String,
    pub modified_at: i64,
    pub size_bytes: u64,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorCenterReport {
    pub instance_id: String,
    pub generated_at: i64,
    pub preflight: PreflightReport,
    pub findings: Vec<DiagnosticFinding>,
    pub logs: Vec<DiagnosticLogFile>,
    pub papyrus_enabled: bool,
    pub notes: Vec<String>,
}

/// An external program that runs with the instance's USVFS environment (a
/// behavior engine such as Pandora, BodySlide, a patcher, ...).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tool {
    pub id: String,
    pub name: String,
    pub exe: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub cwd: String,
    #[serde(default)]
    pub created_at: i64,
    /// Empty for user-made tools; `pandora` for the one-click install.
    #[serde(default)]
    pub origin: String,
    #[serde(default)]
    pub version: String,
}

/// One execution of an external tool. `state` is `running` or `exited`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolRunInfo {
    pub run_id: String,
    pub instance_id: String,
    pub tool_id: String,
    pub tool_name: String,
    pub log_path: String,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub exit_code: Option<i32>,
    pub state: String,
    #[serde(default)]
    pub log_tail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PandoraInstallProgress {
    /// `downloading` or `extracting`.
    pub phase: String,
    pub downloaded: u64,
    pub total: u64,
}

/// Format marker of an exported instance configuration file.
pub const INSTANCE_MANIFEST_FORMAT: &str = "hsl-instance";
/// Current version of the exported instance configuration file.
pub const INSTANCE_MANIFEST_VERSION: u32 = 1;

/// Portable instance configuration: Mod metadata / order / enabled state,
/// plugin order, presets and optionally INI text. It never contains Mod
/// files or saves.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceManifest {
    pub format: String,
    pub version: u32,
    #[serde(default)]
    pub app_version: String,
    #[serde(default)]
    pub exported_at: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub accent: String,
    #[serde(default)]
    pub save_mode: String,
    /// Mods in display order (highest priority first).
    #[serde(default)]
    pub mods: Vec<ManifestMod>,
    /// Effective plugin load order (top to bottom).
    #[serde(default)]
    pub plugin_order: Vec<String>,
    #[serde(default)]
    pub disabled_plugins: Vec<String>,
    #[serde(default)]
    pub presets: Vec<Preset>,
    #[serde(default)]
    pub ini: Option<ManifestIni>,
}

/// One Mod record inside an exported instance configuration. `id` is the
/// source instance's Mod id, used to remap preset entries on import.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestMod {
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub plugins: Vec<String>,
    #[serde(default)]
    pub source_archive: String,
    #[serde(default)]
    pub file_count: u64,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub root_file_count: u64,
    #[serde(default)]
    pub installed_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nexus_mod_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nexus_version: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestIni {
    #[serde(default)]
    pub skyrim_ini: Option<String>,
    #[serde(default)]
    pub skyrim_prefs_ini: Option<String>,
}

/// What importing one configuration file into a specific instance would do.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceImportPreview {
    pub source_name: String,
    pub exported_at: i64,
    pub app_version: String,
    pub target_name: String,
    pub total_mods: usize,
    pub matched_mods: usize,
    /// Mod names from the manifest that are not installed in the target.
    pub missing_mods: Vec<String>,
    /// Mods already installed in the target that the manifest does not mention.
    pub extra_mods: usize,
    /// Matched Mods whose enabled flag will change.
    pub enabled_changes: usize,
    pub preset_count: usize,
    pub has_ini: bool,
    pub ini_files: Vec<String>,
    pub warnings: Vec<String>,
}

/// Result of picking a configuration file: its path and the import preview.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceConfigPick {
    pub path: String,
    pub preview: InstanceImportPreview,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceImportResult {
    pub matched_mods: usize,
    pub missing_mods: usize,
    pub imported_presets: usize,
    pub skipped_presets: usize,
    pub ini_imported: bool,
    pub ini_backup_dir: Option<String>,
    pub detail: InstanceDetail,
}

/// On-disk size of one installed Mod directory.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageModSize {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub bytes: u64,
}

/// Disk usage of one instance, split into the folders that matter for cleanup.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageInstanceUsage {
    pub id: String,
    pub name: String,
    pub accent: String,
    pub total_bytes: u64,
    pub mods_bytes: u64,
    pub saves_bytes: u64,
    pub backups_bytes: u64,
    pub logs_bytes: u64,
    pub overwrite_bytes: u64,
    pub config_bytes: u64,
    /// Everything else directly under the instance directory (metadata, caches,
    /// `localappdata`, ...).
    pub other_bytes: u64,
    /// Size of `conflicts-cache.json`, which is rebuilt on demand.
    pub conflict_cache_bytes: u64,
    /// Installed Mods sorted by on-disk size, largest first.
    pub mod_sizes: Vec<StorageModSize>,
    pub mod_count: usize,
    pub save_count: usize,
    /// Number of entries under `backups/saves`.
    pub backup_count: usize,
    /// Automatic save backups (removable with the cleanup action).
    pub auto_backup_count: usize,
    pub running: bool,
}

/// Payload of `get_storage_usage` and every cleanup command.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageUsage {
    pub root: String,
    pub computed_at: i64,
    pub total_bytes: u64,
    pub instances_bytes: u64,
    pub runtime_bytes: u64,
    /// Size of the root `cache` folder (translation cache).
    pub cache_bytes: u64,
    /// Size of the root `downloads-tmp` folder (leftover temporary files).
    pub temp_bytes: u64,
    /// Remaining files directly under the data root.
    pub other_bytes: u64,
    pub instances: Vec<StorageInstanceUsage>,
    pub running_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageCleanupResult {
    pub freed_bytes: u64,
    pub removed_files: u64,
    pub usage: StorageUsage,
}

/// Format marker of a full instance export (`hsl-package.json` in the archive).
pub const INSTANCE_PACKAGE_FORMAT: &str = "hsl-instance-package";
/// Current version of the full instance export archive.
pub const INSTANCE_PACKAGE_VERSION: u32 = 1;

/// Metadata written as `hsl-package.json` at the root of a full instance export.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstancePackageMeta {
    pub format: String,
    pub version: u32,
    pub app_version: String,
    pub exported_at: i64,
    pub instance_id: String,
    pub instance_name: String,
    /// Top-level entries that are deliberately not part of the archive.
    pub excluded: Vec<String>,
}

/// Result of a finished full instance export.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstancePackageExport {
    pub path: String,
    pub archive_bytes: u64,
    /// Instance files written into the archive (excluding the marker file).
    pub file_count: usize,
    /// Total size of those files before compression.
    pub source_bytes: u64,
}

/// Emitted as `instance-export-progress` while a full export is written.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceExportProgress {
    pub archive_path: String,
    pub done_bytes: u64,
    pub total_bytes: u64,
    pub done_files: usize,
    pub total_files: usize,
}

/// What importing a full instance package would do to the current instance.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstancePackagePreview {
    pub source_name: String,
    pub app_version: String,
    pub exported_at: i64,
    /// Name of the current instance whose content would be replaced.
    pub target_name: String,
    pub mod_count: usize,
    pub file_count: usize,
    /// Total size of the files that will be extracted.
    pub total_bytes: u64,
    /// Top-level folders found in the package (mods, config, tools, ...).
    pub folders: Vec<String>,
    pub excluded: Vec<String>,
    pub warnings: Vec<String>,
}

/// Result of picking a full instance package: its path and the preview.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstancePackagePick {
    pub path: String,
    pub preview: InstancePackagePreview,
}

/// Result of importing a full instance package into the current instance.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstancePackageImportResult {
    pub detail: InstanceDetail,
    pub file_count: usize,
    pub total_bytes: u64,
}

/// Emitted as `instance-import-progress` while a full package is extracted.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceImportProgress {
    pub archive_path: String,
    pub done_bytes: u64,
    pub total_bytes: u64,
    pub done_files: usize,
    pub total_files: usize,
}
