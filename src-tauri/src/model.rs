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
}

impl Default for Config {
    fn default() -> Self {
        Self {
            base_path: None,
            schema_version: 1,
        }
    }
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
    #[serde(default)]
    pub steam_saves: bool,
    #[serde(default)]
    pub mods: Vec<ModEntry>,
    /// Total time (milliseconds) the game ran while launched from this instance.
    #[serde(default)]
    pub play_time_ms: u64,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupEntry {
    pub id: String,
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
    pub active_plugin_count: usize,
    pub missing_master_count: usize,
    #[serde(default)]
    pub play_time_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceDetail {
    pub summary: InstanceSummary,
    pub mods: Vec<ModEntry>,
    pub saves: Vec<SaveEntry>,
    pub backups: Vec<BackupEntry>,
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
    pub warnings: Vec<String>,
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
