use std::fs;
use std::path::{Path, PathBuf};
use std::collections::{BTreeMap, HashMap, HashSet};

use crate::archive::{install_archive, install_archive_fomod, install_archive_with_progress};
use crate::base::{read_global_active_plugins, validate_base};
use crate::error::{AppError, AppResult, ResultExt};
use crate::inifile::seed_config_files;
use crate::launch::{latest_log_info, read_latest_log};
use crate::model::{
    ArchiveGroupChoice, BaseInfo, Config, Dashboard, InstallModMeta, InstanceDetail, InstanceMeta,
    InstancePaths, InstancePlayStats, InstanceSummary, ModBrowserConfig, ModEntry, PlayDayStat,
    PlayStats, RepairResult, SaveBackupSettings, SaveDetail, SaveImportResult,
};
use crate::plugins::compute_load_order_with_prefs;
use crate::saves::{
    backup_saves, count_saves, delete_all_saves, delete_backup, delete_save, import_saves_between,
    import_steam_cloud_saves, list_backups, list_saves, read_save_detail, rename_backup,
    restore_backup, validate_save_for_delete,
};
use crate::util::{
    copy_dir_all, new_id, now_ms, read_json, sanitize_accent, sanitize_name, validate_instance_id,
    validate_mod_id, write_json,
};

/// Resolves the SKSE runtime of one instance. A Mod that ships
/// `root\skse64_loader.exe` (MO2-style root Mod, e.g. an integration pack) wins
/// over the shared game root, so an instance can pin its own SKSE build without
/// touching the base.
pub(crate) fn skse_from_mods(meta: &InstanceMeta, dir: &Path) -> Option<(String, PathBuf)> {
    // `meta.mods` is stored lowest priority first; iterate backwards so the Mod
    // at the top of the visible list (highest priority) wins.
    meta.mods
        .iter()
        .rev()
        .filter(|entry| entry.enabled)
        .find_map(|entry| {
            let loader = dir
                .join("mods")
                .join(&entry.id)
                .join("root")
                .join("skse64_loader.exe");
            loader.is_file().then(|| (entry.name.clone(), loader))
        })
}

#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
}

/// Automatic backups honour the per-instance retention setting, bounded so a
/// broken instance.json cannot keep hundreds of copies.
fn keep_auto_count(settings: &SaveBackupSettings) -> usize {
    settings.keep_auto.clamp(1, 100) as usize
}

impl Store {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn default_root() -> PathBuf {
        crate::datadir::configured_root()
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn ensure_root(&self) -> AppResult<()> {
        fs::create_dir_all(self.instances_dir()).with_context(|| {
            crate::tr!("无法创建数据目录 {}", self.root.display())
        })
    }

    fn config_path(&self) -> PathBuf {
        self.root.join("config.json")
    }

    fn instances_dir(&self) -> PathBuf {
        self.root.join("instances")
    }

    pub fn load_config(&self) -> AppResult<Config> {
        let path = self.config_path();
        if !path.is_file() {
            return Ok(Config::default());
        }
        read_json::<Config>(&path)
    }

    fn save_config(&self, config: &Config) -> AppResult<()> {
        write_json(&self.config_path(), config)
    }

    pub fn mod_browser_config(&self) -> AppResult<ModBrowserConfig> {
        Ok(self.load_config()?.mod_browser)
    }

    pub fn save_mod_browser_config(
        &self,
        value: ModBrowserConfig,
    ) -> AppResult<ModBrowserConfig> {
        let mut config = self.load_config().unwrap_or_default();
        config.mod_browser = value;
        self.save_config(&config)?;
        Ok(config.mod_browser)
    }

    pub fn instance_dir(&self, id: &str) -> AppResult<PathBuf> {
        validate_instance_id(id)?;
        Ok(self.instances_dir().join(id))
    }

    pub fn load_meta(&self, id: &str) -> AppResult<InstanceMeta> {
        let dir = self.instance_dir(id)?;
        let meta_path = dir.join("instance.json");
        if !meta_path.is_file() {
            return Err(AppError::msg(crate::tr!("实例不存在，或已被删除")));
        }
        let meta: InstanceMeta = read_json(&meta_path)?;
        if meta.id != id {
            return Err(AppError::msg(crate::tr!("实例数据与目录不匹配，已停止操作")));
        }
        Ok(meta)
    }

    /// Rejects every change to an instance while its game is running. The
    /// game keeps the instance's Mods, plugins and config mapped for the whole
    /// session, so editing them mid-session would only desynchronise what the
    /// player sees from what is actually loaded.
    pub fn ensure_mutable(&self, id: &str) -> AppResult<()> {
        if crate::runtime::is_instance_running(id) {
            return Err(AppError::msg(crate::tr!(
                "游戏正在运行中，实例已锁定。请先退出游戏或停止游戏后再试。"
            )));
        }
        Ok(())
    }

    pub fn save_meta(&self, meta: &InstanceMeta) -> AppResult<()> {
        let dir = self.instance_dir(&meta.id)?;
        write_json(&dir.join("instance.json"), meta)
    }

    pub(crate) fn create_instance_dirs(&self, dir: &Path) -> AppResult<()> {
        for sub in [
            "mods",
            "saves",
            "config",
            "localappdata",
            "overwrite/data",
            "overwrite/root",
            "logs",
            "backups/saves",
        ] {
            fs::create_dir_all(dir.join(sub))
                .with_context(|| {
                    crate::tr!("无法创建实例目录 {}", dir.join(sub).display())
                })?;
        }
        Ok(())
    }

    pub fn base_info(&self) -> Option<BaseInfo> {
        let config = self.load_config().ok()?;
        let path = config.base_path?;
        Some(validate_base(Path::new(&path)))
    }

    pub fn register_base(&self, input: &Path) -> AppResult<BaseInfo> {
        let info = validate_base(input);
        if !info.valid {
            let message = if info.errors.is_empty() {
                crate::tr!("这不是有效的《天际特别版》游戏目录")
            } else {
                info.errors.join(crate::tr!("；").as_str())
            };
            return Err(AppError::msg(message));
        }
        let mut config = self.load_config().unwrap_or_default();
        config.base_path = Some(info.path.clone());
        config.schema_version = 1;
        self.save_config(&config)?;
        Ok(info)
    }

    pub(crate) fn list_instance_ids(&self) -> Vec<String> {
        let Ok(entries) = fs::read_dir(self.instances_dir()) else {
            return Vec::new();
        };
        let mut ids: Vec<String> = entries
            .flatten()
            .filter(|entry| entry.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().to_string();
                (validate_instance_id(&name).is_ok()
                    && entry.path().join("instance.json").is_file())
                .then_some(name)
            })
            .collect();
        ids.sort();
        ids
    }

    fn paths_for(&self, dir: &Path) -> InstancePaths {
        InstancePaths {
            root: dir.to_string_lossy().to_string(),
            mods: dir.join("mods").to_string_lossy().to_string(),
            saves: dir.join("saves").to_string_lossy().to_string(),
            config: dir.join("config").to_string_lossy().to_string(),
            logs: dir.join("logs").to_string_lossy().to_string(),
            backups: dir.join("backups").join("saves").to_string_lossy().to_string(),
        }
    }

    fn summarize(
        &self,
        meta: &InstanceMeta,
        dir: &Path,
        base: Option<&BaseInfo>,
        global_active: Option<&std::collections::HashSet<String>>,
    ) -> InstanceSummary {
        let base_plugins = base.map(|b| b.plugins.as_slice()).unwrap_or(&[]);
        let load = compute_load_order_with_prefs(
            base_plugins,
            &meta.mods,
            global_active,
            &meta.plugin_order,
            &meta.disabled_plugins,
        );
        InstanceSummary {
            id: meta.id.clone(),
            name: meta.name.clone(),
            accent: meta.accent.clone(),
            created_at: meta.created_at,
            last_played_at: meta.last_played_at,
            mod_count: meta.mods.len(),
            enabled_mod_count: meta.mods.iter().filter(|m| m.enabled).count(),
            save_count: count_saves(dir),
            steam_saves: meta.steam_saves,
            save_mode: meta.effective_save_mode(),
            active_plugin_count: load.order.len(),
            missing_master_count: load.missing_masters.len(),
            play_time_ms: meta.play_time_ms,
        }
    }

    pub fn dashboard(&self) -> AppResult<Dashboard> {
        let base = self.base_info();
        let global_active = read_global_active_plugins();
        let mut instances = Vec::new();
        for id in self.list_instance_ids() {
            let Ok(meta) = self.load_meta(&id) else {
                continue;
            };
            let Ok(dir) = self.instance_dir(&id) else {
                continue;
            };
            instances.push(self.summarize(
                &meta,
                &dir,
                base.as_ref(),
                global_active.as_ref(),
            ));
        }
        instances.sort_by(|a, b| {
            b.last_played_at
                .unwrap_or(0)
                .cmp(&a.last_played_at.unwrap_or(0))
                .then_with(|| b.created_at.cmp(&a.created_at))
        });
        Ok(Dashboard {
            base,
            instances,
            data_root: self.root.to_string_lossy().to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            auto_snapshot_keep: crate::snapshots::default_auto_snapshot_keep(self),
        })
    }

    /// Daily playtime stats for every instance, plus the combined per-day list.
    pub fn play_stats(&self) -> AppResult<PlayStats> {
        let mut instances: Vec<InstancePlayStats> = Vec::new();
        let mut combined: BTreeMap<String, (u64, usize)> = BTreeMap::new();
        for id in self.list_instance_ids() {
            let Ok(meta) = self.load_meta(&id) else {
                continue;
            };
            let Ok(dir) = self.instance_dir(&id) else {
                continue;
            };
            let sessions = crate::playstats::load_sessions(&dir);
            let days = crate::playstats::aggregate_days(&sessions);
            for day in &days {
                let entry = combined.entry(day.date.clone()).or_insert((0, 0));
                entry.0 = entry.0.saturating_add(day.duration_ms);
                entry.1 += day.session_count;
            }
            instances.push(InstancePlayStats {
                instance_id: meta.id.clone(),
                name: meta.name.clone(),
                accent: meta.accent.clone(),
                total_ms: meta.play_time_ms,
                days,
                sessions,
            });
        }
        let days = combined
            .into_iter()
            .map(|(date, (duration_ms, session_count))| PlayDayStat {
                date,
                duration_ms,
                session_count,
            })
            .collect();
        Ok(PlayStats { days, instances })
    }

    pub fn instance_detail(&self, id: &str) -> AppResult<InstanceDetail> {
        let meta = self.load_meta(id)?;
        let dir = self.instance_dir(id)?;
        let base = self.base_info();
        let global_active = read_global_active_plugins();
        let base_plugins = base.as_ref().map(|b| b.plugins.as_slice()).unwrap_or(&[]);
        let load = compute_load_order_with_prefs(
            base_plugins,
            &meta.mods,
            global_active.as_ref(),
            &meta.plugin_order,
            &meta.disabled_plugins,
        );
        let saves = list_saves(&dir);
        let backups = list_backups(&dir);
        let summary = InstanceSummary {
            id: meta.id.clone(),
            name: meta.name.clone(),
            accent: meta.accent.clone(),
            created_at: meta.created_at,
            last_played_at: meta.last_played_at,
            mod_count: meta.mods.len(),
            enabled_mod_count: meta.mods.iter().filter(|m| m.enabled).count(),
            save_count: saves.len(),
            steam_saves: meta.steam_saves,
            save_mode: meta.effective_save_mode(),
            active_plugin_count: load.order.len(),
            missing_master_count: load.missing_masters.len(),
            play_time_ms: meta.play_time_ms,
        };
        let mut mods = meta.mods.clone();
        mods.reverse();
        // An instance that ships its own SKSE wins over the shared game root.
        let skse_mod = skse_from_mods(&meta, &dir);
        let base_has_skse = base.as_ref().map(|info| info.skse_present).unwrap_or(false);
        let (skse_source, skse_mod_name) = match (&skse_mod, base_has_skse) {
            (Some((name, _)), _) => ("instance".to_string(), Some(name.clone())),
            (None, true) => ("base".to_string(), None),
            (None, false) => (String::new(), None),
        };
        Ok(InstanceDetail {
            summary,
            mods,
            saves,
            backups,
            save_backup: meta.save_backup.clone(),
            auto_snapshot_keep: meta.auto_snapshot_keep,
            skse_source,
            skse_mod_name,
            active_plugins: load.order,
            missing_masters: load.missing_masters,
            paths: self.paths_for(&dir),
            latest_log: latest_log_info(&dir),
            base,
        })
    }

    fn active_plugin_order(&self, meta: &InstanceMeta) -> Vec<String> {
        let base = self.base_info();
        let global_active = read_global_active_plugins();
        let base_plugins = base.as_ref().map(|info| info.plugins.as_slice()).unwrap_or(&[]);
        compute_load_order_with_prefs(
            base_plugins,
            &meta.mods,
            global_active.as_ref(),
            &meta.plugin_order,
            &meta.disabled_plugins,
        )
        .order
    }

    /// Reads the newest save of an instance (by file modified time) together
    /// with its character header and a comparison of saved vs. active plugins.
    pub fn latest_save_detail(&self, id: &str) -> AppResult<Option<SaveDetail>> {
        let meta = self.load_meta(id)?;
        let dir = self.instance_dir(id)?;
        let saves = list_saves(&dir);
        let Some(latest) = saves.first() else {
            return Ok(None);
        };
        let order = self.active_plugin_order(&meta);
        read_save_detail(&dir, &latest.file_name, &order).map(Some)
    }

    /// Reads any save of an instance, used by the save detail page.
    pub fn save_detail(&self, id: &str, file_name: &str) -> AppResult<SaveDetail> {
        let meta = self.load_meta(id)?;
        let dir = self.instance_dir(id)?;
        let order = self.active_plugin_order(&meta);
        read_save_detail(&dir, file_name, &order)
    }

    pub fn create_instance(
        &self,
        name: &str,
        accent: &str,
        save_mode: &str,
    ) -> AppResult<InstanceDetail> {
        let name = sanitize_name(name)?;
        let accent = sanitize_accent(accent)?;
        let save_mode = match save_mode.trim() {
            "" | "new" => "new",
            "copy" => "copy",
            "mirror" => "mirror",
            other => {
                return Err(AppError::msg(crate::tr!("未知的存档来源：{}", other)));
            }
        };
        let base = self
            .base_info()
            .filter(|b| b.valid)
            .ok_or_else(|| {
                AppError::msg(crate::tr!("请先登记有效的游戏本体，再创建实例"))
            })?;
        let id = new_id("i");
        let dir = self.instance_dir(&id)?;
        if dir.exists() {
            return Err(AppError::msg(crate::tr!("生成的实例标识发生冲突，请重试")));
        }
        self.create_instance_dirs(&dir)?;
        // `copy` and `mirror` both start from the saves Steam Cloud already has.
        // `mirror` keeps syncing on every launch and exit afterwards.
        if save_mode != "new" {
            if let Err(error) = import_steam_cloud_saves(&dir) {
                if save_mode == "copy" {
                    // Do not leave a half-created instance behind when the user
                    // asked for a one-time copy but none could be imported.
                    let _ = fs::remove_dir_all(&dir);
                    return Err(error);
                }
                // A mirror instance may legitimately start with no cloud save
                // yet: it stays empty and the first in-game save is uploaded.
            }
        }
        seed_config_files(&dir, Path::new(&base.path), &id)?;
        let meta = InstanceMeta {
            id: id.clone(),
            name,
            accent,
            created_at: now_ms(),
            last_played_at: None,
            steam_saves: save_mode != "new",
            save_mode: save_mode.to_string(),
            mods: Vec::new(),
            plugin_order: Vec::new(),
            disabled_plugins: Vec::new(),
            play_time_ms: 0,
            save_backup: SaveBackupSettings::default(),
            auto_snapshot_keep: None,
        };
        self.save_meta(&meta)?;
        self.instance_detail(&id)
    }

    pub fn clone_instance(&self, id: &str) -> AppResult<InstanceDetail> {
        self.ensure_mutable(id)?;
        let source = self.load_meta(id)?;
        let source_dir = self.instance_dir(id)?;
        let new_id = new_id("i");
        let target_dir = self.instance_dir(&new_id)?;
        self.create_instance_dirs(&target_dir)?;
        for sub in [
            "mods",
            "config",
            "localappdata",
            "saves",
            "overwrite",
            "backups",
            "tools",
        ] {
            let from = source_dir.join(sub);
            if from.is_dir() {
                copy_dir_all(&from, &target_dir.join(sub))?;
            }
        }
        for file in ["order-snapshots.json", "presets.json", "tools.json"] {
            let from = source_dir.join(file);
            if from.is_file() {
                fs::copy(&from, target_dir.join(file)).with_context(|| {
                    crate::tr!("无法复制 {} 到 {}", from.display(), target_dir.join(file).display())
                })?;
            }
        }
        // tools.json stores absolute paths; point the copy's tools at its own folder.
        let tools_file = target_dir.join("tools.json");
        if tools_file.is_file() {
            if let Ok(text) = fs::read_to_string(&tools_file) {
                let replaced = text.replace(
                    &source_dir.to_string_lossy().to_string(),
                    &target_dir.to_string_lossy().to_string(),
                );
                let _ = crate::util::write_text(&tools_file, &replaced);
            }
        }
        let suffix = crate::tr!("（复制）");
        let max_base_chars = 48usize.saturating_sub(suffix.chars().count());
        let mut base_name: String = source.name.chars().take(max_base_chars).collect();
        base_name.push_str(&suffix);
        let meta = InstanceMeta {
            id: new_id.clone(),
            name: base_name,
            accent: source.accent.clone(),
            created_at: now_ms(),
            last_played_at: None,
            steam_saves: source.steam_saves,
            save_mode: source.effective_save_mode(),
            mods: source.mods.clone(),
            plugin_order: source.plugin_order.clone(),
            disabled_plugins: source.disabled_plugins.clone(),
            play_time_ms: 0,
            save_backup: source.save_backup.clone(),
            auto_snapshot_keep: source.auto_snapshot_keep,
        };
        self.save_meta(&meta)?;
        self.instance_detail(&new_id)
    }

    pub fn set_global_auto_snapshot_keep(&self, limit: u32) -> AppResult<Dashboard> {
        let mut config = self.load_config().unwrap_or_default();
        config.auto_snapshot_keep = Some(limit.clamp(1, crate::snapshots::MAX_AUTO_SNAPSHOT_KEEP));
        self.save_config(&config)?;
        self.dashboard()
    }

    pub fn set_instance_auto_snapshot_keep(
        &self,
        id: &str,
        limit: Option<u32>,
    ) -> AppResult<InstanceDetail> {
        self.ensure_mutable(id)?;
        let mut meta = self.load_meta(id)?;
        meta.auto_snapshot_keep = limit
            .filter(|value| *value > 0)
            .map(|value| value.clamp(1, crate::snapshots::MAX_AUTO_SNAPSHOT_KEEP));
        self.save_meta(&meta)?;
        self.instance_detail(id)
    }

    pub fn delete_instance(&self, id: &str) -> AppResult<()> {
        self.ensure_mutable(id)?;
        let dir = self.instance_dir(id)?;
        if !dir.is_dir() {
            return Err(AppError::msg(crate::tr!("实例不存在，或已被删除")));
        }
        fs::remove_dir_all(&dir).with_context(|| {
            crate::tr!("无法删除实例目录 {}", dir.display())
        })
    }

    pub fn update_instance(
        &self,
        id: &str,
        name: Option<String>,
        accent: Option<String>,
    ) -> AppResult<InstanceDetail> {
        self.ensure_mutable(id)?;
        let mut meta = self.load_meta(id)?;
        if let Some(name) = name {
            meta.name = sanitize_name(&name)?;
        }
        if let Some(accent) = accent {
            meta.accent = sanitize_accent(&accent)?;
        }
        self.save_meta(&meta)?;
        self.instance_detail(id)
    }

    pub fn install_mod(&self, id: &str, archive_path: &Path) -> AppResult<InstanceDetail> {
        self.ensure_mutable(id)?;
        let dir = self.instance_dir(id)?;
        let entry = install_archive(archive_path, &dir.join("mods"), &dir.join("config"))?;
        self.save_installed_mod(id, entry)
    }

    pub fn install_mod_with(
        &self,
        id: &str,
        archive_path: &Path,
        choices: &[ArchiveGroupChoice],
        progress: Option<&dyn Fn(u64, u64, usize, usize)>,
    ) -> AppResult<InstanceDetail> {
        self.ensure_mutable(id)?;
        let dir = self.instance_dir(id)?;
        let entry = install_archive_with_progress(
            archive_path,
            &dir.join("mods"),
            &dir.join("config"),
            choices,
            progress,
        )?;
        self.save_installed_mod(id, entry)
    }

    pub fn install_mod_fomod(
        &self,
        id: &str,
        archive_path: &Path,
        selected: &[String],
        progress: Option<&dyn Fn(u64, u64, usize, usize)>,
    ) -> AppResult<InstanceDetail> {
        self.ensure_mutable(id)?;
        let dir = self.instance_dir(id)?;
        let entry = install_archive_fomod(
            archive_path,
            &dir.join("mods"),
            &dir.join("config"),
            selected,
            progress,
        )?;
        self.save_installed_mod(id, entry)
    }

    /// Installs a downloaded archive with the extra options used by the Mod
    /// browser (custom display name, enabled flag and Nexus provenance).
    /// `fomod_selected = Some(...)` installs through the FOMOD plan, otherwise
    /// the normal group-classification plan is used.
    pub fn install_mod_download(
        &self,
        id: &str,
        archive_path: &Path,
        meta: &InstallModMeta,
        fomod_selected: Option<&[String]>,
        choices: &[ArchiveGroupChoice],
        progress: Option<&dyn Fn(u64, u64, usize, usize)>,
    ) -> AppResult<(InstanceDetail, String)> {
        self.ensure_mutable(id)?;
        let dir = self.instance_dir(id)?;
        let mut entry = match fomod_selected {
            Some(selected) => install_archive_fomod(
                archive_path,
                &dir.join("mods"),
                &dir.join("config"),
                selected,
                progress,
            )?,
            None => install_archive_with_progress(
                archive_path,
                &dir.join("mods"),
                &dir.join("config"),
                choices,
                progress,
            )?,
        };
        if let Some(name) = meta.name.as_deref().map(str::trim).filter(|name| !name.is_empty()) {
            entry.name = name.to_string();
        }
        entry.enabled = meta.enabled;
        entry.nexus_mod_id = meta.nexus_mod_id.clone();
        entry.nexus_mod_name = meta.nexus_mod_name.clone();
        entry.nexus_file_version_id = meta.nexus_file_version_id.clone();
        entry.nexus_version = meta.nexus_version.clone();
        entry.nexus_url = meta.nexus_url.clone();
        let mod_id = entry.id.clone();
        let detail = self.save_installed_mod(id, entry)?;
        Ok((detail, mod_id))
    }

    fn save_installed_mod(&self, id: &str, entry: ModEntry) -> AppResult<InstanceDetail> {
        let mut meta = self.load_meta(id)?;
        // `meta.mods` is stored from lowest to highest priority and shown in
        // reverse in the UI. Inserting at the front therefore places a newly
        // imported mod at the bottom of the list (largest number, lowest
        // priority) instead of silently overriding existing mods.
        meta.mods.insert(0, entry);
        self.save_meta(&meta)?;
        // A newly imported mod may satisfy a missing master of an existing
        // mod, or may itself need a master provided by an installed mod.
        Ok(self.repair_missing_masters(id)?.detail)
    }

    pub fn set_mod_enabled(&self, id: &str, mod_id: &str, enabled: bool) -> AppResult<InstanceDetail> {
        self.ensure_mutable(id)?;
        validate_mod_id(mod_id)?;
        let mut meta = self.load_meta(id)?;
        let entry = meta
            .mods
            .iter_mut()
            .find(|m| m.id == mod_id)
            .ok_or_else(|| {
                AppError::msg(crate::tr!("找不到这个 Mod"))
            })?;
        entry.enabled = enabled;
        self.save_meta(&meta)?;
        let detail = self.instance_detail(id)?;
        let _ = crate::snapshots::record_auto(self, id);
        Ok(detail)
    }

    pub fn move_mod(&self, id: &str, mod_id: &str, direction: i32) -> AppResult<InstanceDetail> {
        self.ensure_mutable(id)?;
        validate_mod_id(mod_id)?;
        if direction != 1 && direction != -1 {
            return Err(AppError::msg(crate::tr!("无效的排序方向")));
        }
        let mut meta = self.load_meta(id)?;
        let Some(index) = meta.mods.iter().position(|m| m.id == mod_id) else {
            return Err(AppError::msg(crate::tr!("找不到这个 Mod")));
        };
        let target = index as i64 + direction as i64;
        if target >= 0 && (target as usize) < meta.mods.len() {
            meta.mods.swap(index, target as usize);
            self.save_meta(&meta)?;
        }
        let detail = self.instance_detail(id)?;
        let _ = crate::snapshots::record_auto(self, id);
        Ok(detail)
    }

    /// Applies a full manual ordering. `ordered_ids` arrives in display order
    /// (highest priority first) and is reversed into the stored
    /// lowest-to-highest layout.
    pub fn reorder_mods(&self, id: &str, ordered_ids: Vec<String>) -> AppResult<InstanceDetail> {
        self.ensure_mutable(id)?;
        let mut meta = self.load_meta(id)?;
        if ordered_ids.len() != meta.mods.len() {
            return Err(AppError::msg(crate::tr!("Mod 顺序与当前实例不一致，请刷新后重试")));
        }
        let mut reordered: Vec<ModEntry> = Vec::with_capacity(meta.mods.len());
        for mod_id in ordered_ids.iter().rev() {
            let Some(index) = meta.mods.iter().position(|m| &m.id == mod_id) else {
                return Err(AppError::msg(crate::tr!("Mod 顺序与当前实例不一致，请刷新后重试")));
            };
            reordered.push(meta.mods.remove(index));
        }
        meta.mods = reordered;
        self.save_meta(&meta)?;
        let detail = self.instance_detail(id)?;
        let _ = crate::snapshots::record_auto(self, id);
        Ok(detail)
    }

    /// Saves a manual plugin order. `ordered` arrives in display order
    /// (top to bottom = load order). Unknown / missing plugins are ignored;
    /// missing active plugins are appended in their current order.
    pub fn reorder_plugins(&self, id: &str, ordered: Vec<String>) -> AppResult<InstanceDetail> {
        self.ensure_mutable(id)?;
        let detail = self.instance_detail(id)?;
        let active = detail.active_plugins;
        let lower_to_name: HashMap<String, String> = active
            .iter()
            .map(|name| (name.to_ascii_lowercase(), name.clone()))
            .collect();
        let mut seen: HashSet<String> = HashSet::new();
        let mut next: Vec<String> = Vec::with_capacity(active.len());
        for name in ordered {
            let lower = name.to_ascii_lowercase();
            if let Some(actual) = lower_to_name.get(&lower) {
                if seen.insert(lower) {
                    next.push(actual.clone());
                }
            }
        }
        for name in &active {
            if seen.insert(name.to_ascii_lowercase()) {
                next.push(name.clone());
            }
        }
        let mut meta = self.load_meta(id)?;
        meta.plugin_order = next;
        self.save_meta(&meta)?;
        let detail = self.instance_detail(id)?;
        let _ = crate::snapshots::record_auto(self, id);
        Ok(detail)
    }

    /// Switches one plugin on or off. Official masters cannot be disabled.
    pub fn set_plugin_enabled(
        &self,
        id: &str,
        plugin_name: &str,
        enabled: bool,
    ) -> AppResult<InstanceDetail> {
        self.ensure_mutable(id)?;
        let name = plugin_name.trim();
        if name.is_empty() {
            return Err(AppError::msg(crate::tr!("插件名不能为空")));
        }
        if !enabled && crate::plugins::OFFICIAL_ORDER.contains(&name.to_ascii_lowercase().as_str())
        {
            return Err(AppError::msg(crate::tr!("官方 master 插件不能禁用")));
        }
        let mut meta = self.load_meta(id)?;
        meta.disabled_plugins
            .retain(|plugin| !plugin.eq_ignore_ascii_case(name));
        if !enabled {
            meta.disabled_plugins.push(name.to_string());
        }
        self.save_meta(&meta)?;
        let detail = self.instance_detail(id)?;
        let _ = crate::snapshots::record_auto(self, id);
        Ok(detail)
    }

    /// Drops the manual plugin order and returns to the automatic order.
    pub fn auto_sort_plugins(&self, id: &str) -> AppResult<InstanceDetail> {
        self.ensure_mutable(id)?;
        let mut meta = self.load_meta(id)?;
        meta.plugin_order.clear();
        self.save_meta(&meta)?;
        let detail = self.instance_detail(id)?;
        let _ = crate::snapshots::record_auto(self, id);
        Ok(detail)
    }

    pub fn remove_mod(&self, id: &str, mod_id: &str) -> AppResult<InstanceDetail> {
        self.ensure_mutable(id)?;
        validate_mod_id(mod_id)?;
        let mut meta = self.load_meta(id)?;
        let Some(index) = meta.mods.iter().position(|m| m.id == mod_id) else {
            return Err(AppError::msg(crate::tr!("找不到这个 Mod")));
        };
        let dir = self.instance_dir(id)?;
        let mod_dir = dir.join("mods").join(mod_id);
        if mod_dir.exists() {
            fs::remove_dir_all(&mod_dir).with_context(|| {
                crate::tr!("无法删除 Mod 目录 {}", mod_dir.display())
            })?;
        }
        meta.mods.remove(index);
        self.save_meta(&meta)?;
        let detail = self.instance_detail(id)?;
        let _ = crate::snapshots::record_auto(self, id);
        Ok(detail)
    }

    pub fn backup_saves(&self, id: &str) -> AppResult<InstanceDetail> {
        let meta = self.load_meta(id)?;
        let dir = self.instance_dir(id)?;
        let backup = backup_saves(&dir, "manual", keep_auto_count(&meta.save_backup))?;
        if backup.is_none() {
            return Err(AppError::msg(crate::tr!("当前实例还没有可备份的存档")));
        }
        self.instance_detail(id)
    }

    pub fn update_save_backup_settings(
        &self,
        id: &str,
        settings: SaveBackupSettings,
    ) -> AppResult<InstanceDetail> {
        self.ensure_mutable(id)?;
        let mut meta = self.load_meta(id)?;
        meta.save_backup = SaveBackupSettings {
            auto_enabled: settings.auto_enabled,
            before_launch: settings.before_launch,
            during_game: settings.during_game,
            on_exit: settings.on_exit,
            interval_minutes: settings.interval_minutes.clamp(5, 720),
            keep_auto: settings.keep_auto.clamp(1, 100),
        };
        self.save_meta(&meta)?;
        self.instance_detail(id)
    }

    /// Deletes every save of the instance (never the backups). When automatic
    /// backups are enabled, one is taken first so a misclick stays recoverable.
    pub fn delete_all_saves(&self, id: &str) -> AppResult<InstanceDetail> {
        let meta = self.load_meta(id)?;
        if crate::runtime::is_instance_running(id) {
            return Err(AppError::msg(crate::tr!("游戏正在运行中，无法删除存档。请先停止游戏或退出后再试。")));
        }
        let dir = self.instance_dir(id)?;
        if meta.save_backup.auto_enabled {
            let _ = backup_saves(&dir, "auto", keep_auto_count(&meta.save_backup))?;
        }
        let removed = delete_all_saves(&dir)?;
        if removed == 0 {
            return Err(AppError::msg(crate::tr!("这个实例还没有存档")));
        }
        self.instance_detail(id)
    }

    pub fn rename_backup(&self, id: &str, backup_id: &str, name: &str) -> AppResult<InstanceDetail> {
        self.ensure_mutable(id)?;
        let _ = self.load_meta(id)?;
        let dir = self.instance_dir(id)?;
        rename_backup(&dir, backup_id, name)?;
        self.instance_detail(id)
    }

    pub fn delete_backup(&self, id: &str, backup_id: &str) -> AppResult<InstanceDetail> {
        self.ensure_mutable(id)?;
        let _ = self.load_meta(id)?;
        let dir = self.instance_dir(id)?;
        delete_backup(&dir, backup_id)?;
        self.instance_detail(id)
    }

    pub fn restore_backup(&self, id: &str, backup_id: &str) -> AppResult<InstanceDetail> {
        let _ = self.load_meta(id)?;
        if crate::runtime::is_instance_running(id) {
            return Err(AppError::msg(crate::tr!("游戏正在运行中，无法恢复备份。请先停止游戏或退出后再试。")));
        }
        let dir = self.instance_dir(id)?;
        restore_backup(&dir, backup_id)?;
        self.instance_detail(id)
    }

    /// Deletes one save (and its `.skse` co-save); when automatic backups are
    /// enabled, one is created first. Refuses while the game is running.
    pub fn delete_save(&self, id: &str, file_name: &str) -> AppResult<InstanceDetail> {
        let meta = self.load_meta(id)?;
        if crate::runtime::is_instance_running(id) {
            return Err(AppError::msg(crate::tr!("游戏正在运行中，无法删除存档。请先停止游戏或退出后再试。")));
        }
        let dir = self.instance_dir(id)?;
        validate_save_for_delete(&dir, file_name)?;
        if meta.save_backup.auto_enabled {
            let _ = backup_saves(&dir, "auto", keep_auto_count(&meta.save_backup))?;
        }
        delete_save(&dir, file_name)?;
        self.instance_detail(id)
    }

    /// Merges the saves of another instance into this one. Existing same-named
    /// saves in the target are kept; with automatic backups enabled the target
    /// is backed up first.
    pub fn import_saves(&self, id: &str, source_id: &str) -> AppResult<SaveImportResult> {
        self.ensure_mutable(id)?;
        if id == source_id {
            return Err(AppError::msg(crate::tr!("不能从当前实例自身导入存档")));
        }
        let _ = self.load_meta(id)?;
        let source_meta = self.load_meta(source_id)?;
        let target_dir = self.instance_dir(id)?;
        let source_dir = self.instance_dir(source_id)?;
        let target_meta = self.load_meta(id)?;
        if target_meta.save_backup.auto_enabled {
            let _ = backup_saves(&target_dir, "auto", keep_auto_count(&target_meta.save_backup))?;
        }
        let (imported, skipped) = import_saves_between(&source_dir, &target_dir)?;
        if imported == 0 && skipped == 0 {
            return Err(AppError::msg(crate::tr!("「{}」还没有存档可以导入", source_meta.name)));
        }
        let detail = self.instance_detail(id)?;
        Ok(SaveImportResult {
            imported,
            skipped,
            detail,
        })
    }

    /// Enables installed mods that provide currently missing master plugins and
    /// moves those providers below (lower priority than) the mods that need
    /// them, so the master plugin loads before its dependents.
    pub fn repair_missing_masters(&self, id: &str) -> AppResult<RepairResult> {
        self.ensure_mutable(id)?;
        let mut meta = self.load_meta(id)?;
        let base = self.base_info();
        let base_plugins = base.as_ref().map(|b| b.plugins.as_slice()).unwrap_or(&[]);
        let global_active = read_global_active_plugins();
        let mut enabled_mods: Vec<String> = Vec::new();
        let mut moved_mods: Vec<String> = Vec::new();
        let mut changed = false;

        for _round in 0..128 {
            let load = compute_load_order_with_prefs(
                base_plugins,
                &meta.mods,
                global_active.as_ref(),
                &meta.plugin_order,
                &meta.disabled_plugins,
            );
            if load.missing_masters.is_empty() {
                break;
            }
            let mut round_changed = false;
            for missing in &load.missing_masters {
                let master = missing.master.to_ascii_lowercase();
                // Prefer the highest-priority disabled mod that provides the
                // missing master plugin.
                let provider_index = meta
                    .mods
                    .iter()
                    .enumerate()
                    .rev()
                    .find(|(_, entry)| {
                        !entry.enabled
                            && entry
                                .effective_plugin_headers()
                                .iter()
                                .any(|plugin| plugin.name.eq_ignore_ascii_case(&master))
                    })
                    .map(|(index, _)| index);
                let Some(provider_index) = provider_index else {
                    continue;
                };
                meta.mods[provider_index].enabled = true;
                let provider_id = meta.mods[provider_index].id.clone();
                let provider_name = meta.mods[provider_index].name.clone();
                if !enabled_mods.contains(&provider_name) {
                    enabled_mods.push(provider_name.clone());
                }
                round_changed = true;
                changed = true;

                // Find the highest-priority enabled mod that needs this master
                // and make sure the provider loads before it.
                let dependent_index = meta
                    .mods
                    .iter()
                    .enumerate()
                    .filter(|(_, entry)| entry.id != provider_id && entry.enabled)
                    .filter(|(_, entry)| {
                        entry.effective_plugin_headers().iter().any(|plugin| {
                            plugin
                                .masters
                                .iter()
                                .any(|candidate| candidate.eq_ignore_ascii_case(&master))
                        })
                    })
                    .map(|(index, _)| index)
                    .min();
                if let Some(dependent_index) = dependent_index {
                    let current_index = meta
                        .mods
                        .iter()
                        .position(|entry| entry.id == provider_id)
                        .unwrap_or(provider_index);
                    if current_index > dependent_index {
                        let provider = meta.mods.remove(current_index);
                        meta.mods.insert(dependent_index, provider);
                        if !moved_mods.contains(&provider_name) {
                            moved_mods.push(provider_name);
                        }
                    }
                }
                // Recompute after each change because indices and active
                // plugins may have shifted.
                break;
            }
            if !round_changed {
                break;
            }
        }

        if changed {
            self.save_meta(&meta)?;
        }
        let detail = self.instance_detail(id)?;
        let _ = crate::snapshots::record_auto(self, id);
        Ok(RepairResult {
            enabled_mods,
            moved_mods,
            remaining_count: detail.missing_masters.len(),
            detail,
        })
    }

    pub fn latest_log(&self, id: &str) -> AppResult<Option<String>> {
        let _ = self.load_meta(id)?;
        let dir = self.instance_dir(id)?;
        Ok(read_latest_log(&dir))
    }

    pub fn config_base_path(&self) -> Option<PathBuf> {
        self.load_config()
            .ok()
            .and_then(|c| c.base_path)
            .map(PathBuf::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ModEntry, PluginRef};
    use std::io::Write;

    fn tes4_bytes() -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"TES4");
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&[0u8; 8]);
        out
    }

    fn fake_base(root: &Path) {
        fs::create_dir_all(root.join("Data")).unwrap();
        fs::write(root.join("SkyrimSE.exe"), b"MZ").unwrap();
        fs::write(root.join("skse64_loader.exe"), b"MZ").unwrap();
        fs::write(root.join("Data/Skyrim.esm"), tes4_bytes()).unwrap();
        fs::write(root.join("Data/Update.esm"), tes4_bytes()).unwrap();
    }

    fn make_store() -> (tempfile::TempDir, Store, PathBuf) {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join("base");
        fake_base(&base);
        let store = Store::new(temp.path().join("data"));
        store.ensure_root().unwrap();
        (temp, store, base)
    }

    fn enable_auto_backup(store: &Store, id: &str) {
        let mut settings = store.load_meta(id).unwrap().save_backup;
        settings.auto_enabled = true;
        store.update_save_backup_settings(id, settings).unwrap();
    }

    #[test]
    fn creates_instance_with_isolated_save_path() {
        let (_temp, store, base) = make_store();
        store.register_base(&base).unwrap();
        let detail = store.create_instance("纯净档", "frost", "new").unwrap();
        assert_eq!(detail.summary.name, "纯净档");
        assert_eq!(detail.summary.accent, "frost");
        let ini = fs::read_to_string(detail.paths.config + "/Skyrim.ini").unwrap();
        assert!(ini.contains(&format!("sLocalSavePath=Saves\\__HSL_{}__\\", detail.summary.id)));
        assert!(Path::new(&detail.paths.saves).is_dir());
        assert!(detail.summary.active_plugin_count >= 2);
        store.delete_instance(&detail.summary.id).unwrap();
        assert!(!Path::new(&detail.paths.root).exists());
    }

    #[test]
    fn clone_instance_uses_copy_suffix_and_copies_snapshot_state() {
        let (_temp, store, base) = make_store();
        store.register_base(&base).unwrap();
        let detail = store.create_instance("a", "frost", "new").unwrap();
        let id = detail.summary.id.clone();
        crate::snapshots::create_manual(&store, &id, "手动").unwrap();
        store.set_instance_auto_snapshot_keep(&id, Some(5)).unwrap();

        let copy = store.clone_instance(&id).unwrap();
        assert_eq!(copy.summary.name, "a（复制）");
        assert_ne!(copy.summary.id, id);
        assert_eq!(copy.auto_snapshot_keep, Some(5));
        assert!(Path::new(&copy.paths.root).join("order-snapshots.json").is_file());
    }

    #[test]
    fn moves_mods_with_priority_semantics() {
        let (_temp, store, base) = make_store();
        store.register_base(&base).unwrap();
        let detail = store.create_instance("排序", "gold", "new").unwrap();
        let id = detail.summary.id;
        let mut meta = store.load_meta(&id).unwrap();
        for n in 1..=3 {
            meta.mods.push(ModEntry {
                id: format!("m_test{n}"),
                name: format!("Mod {n}"),
                enabled: true,
                plugins: vec![],
                file_count: 0,
                size_bytes: 0,
                root_file_count: 0,
                source_archive: String::new(),
                installed_at: 0,
                plugin_headers: vec![],
                nexus_mod_id: None,
                nexus_mod_name: None,
                nexus_file_version_id: None,
                nexus_version: None,
                nexus_url: None,
            });
        }
        store.save_meta(&meta).unwrap();
        // Display order is high -> low.
        let detail = store.instance_detail(&id).unwrap();
        assert_eq!(detail.mods[0].name, "Mod 3");
        let moved = store.move_mod(&id, "m_test1", 1).unwrap();
        assert_eq!(moved.mods.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), vec!["Mod 3", "Mod 1", "Mod 2"]);
        store.delete_instance(&id).unwrap();
    }

    #[test]
    fn reorders_plugins_manually_and_can_disable_one_plugin() {
        let (_temp, store, base) = make_store();
        store.register_base(&base).unwrap();
        let detail = store.create_instance("插件排序", "frost", "new").unwrap();
        let id = detail.summary.id.clone();
        let mut meta = store.load_meta(&id).unwrap();
        for name in ["A.esp", "B.esp"] {
            meta.mods.push(ModEntry {
                id: format!("m_{name}"),
                name: name.to_string(),
                enabled: true,
                plugins: vec![name.to_string()],
                file_count: 0,
                size_bytes: 0,
                root_file_count: 0,
                source_archive: String::new(),
                installed_at: 0,
                plugin_headers: vec![],
                nexus_mod_id: None,
                nexus_mod_name: None,
                nexus_file_version_id: None,
                nexus_version: None,
                nexus_url: None,
            });
        }
        store.save_meta(&meta).unwrap();
        let before = store.instance_detail(&id).unwrap().active_plugins;
        assert!(before.iter().any(|name| name == "A.esp"));
        assert!(before.iter().any(|name| name == "B.esp"));

        // Move B before A in the manual order.
        let mut desired = before.clone();
        let bpos = desired.iter().position(|name| name == "B.esp").unwrap();
        let bname = desired.remove(bpos);
        let apos = desired.iter().position(|name| name == "A.esp").unwrap();
        desired.insert(apos, bname);
        let detail = store.reorder_plugins(&id, desired.clone()).unwrap();
        assert_eq!(detail.active_plugins, desired);
        assert_eq!(store.load_meta(&id).unwrap().plugin_order, desired);

        // Disabling one plugin removes it but keeps the rest in order.
        let detail = store.set_plugin_enabled(&id, "B.esp", false).unwrap();
        assert!(!detail.active_plugins.iter().any(|name| name == "B.esp"));
        assert_eq!(store.load_meta(&id).unwrap().disabled_plugins, vec!["B.esp".to_string()]);

        // Re-enable it, then reset to the automatic order.
        let detail = store.set_plugin_enabled(&id, "B.esp", true).unwrap();
        assert!(detail.active_plugins.iter().any(|name| name == "B.esp"));
        store.auto_sort_plugins(&id).unwrap();
        assert!(store.load_meta(&id).unwrap().plugin_order.is_empty());
        assert!(store.set_plugin_enabled(&id, "Skyrim.esm", false).is_err());
    }

    #[test]
    fn imports_saves_from_another_instance() {
        let (_temp, store, base) = make_store();
        store.register_base(&base).unwrap();
        let source = store.create_instance("来源", "frost", "new").unwrap();
        let target = store.create_instance("目标", "moss", "new").unwrap();
        let source_saves = PathBuf::from(&source.paths.saves);
        let target_saves = PathBuf::from(&target.paths.saves);
        fs::write(source_saves.join("SaveA.ess"), b"a").unwrap();
        fs::write(source_saves.join("SaveA.skse"), b"a-co").unwrap();
        fs::write(source_saves.join("SaveB.ess"), b"b").unwrap();
        fs::write(target_saves.join("SaveA.ess"), b"keep").unwrap();

        enable_auto_backup(&store, &target.summary.id);
        let result = store
            .import_saves(&target.summary.id, &source.summary.id)
            .unwrap();
        assert_eq!(result.imported, 1);
        assert_eq!(result.skipped, 1);
        assert_eq!(result.detail.summary.save_count, 2);
        assert_eq!(fs::read(target_saves.join("SaveA.ess")).unwrap(), b"keep");
        assert!(target_saves.join("SaveB.ess").is_file());
        // Importing over an instance that already has saves creates an
        // automatic backup before touching the target folder.
        let backups = list_backups(Path::new(&target.paths.root));
        assert_eq!(backups.len(), 1);
        assert_eq!(backups[0].kind, "auto");
        assert!(Path::new(&backups[0].id).is_relative());
        assert!(store.import_saves(&target.summary.id, &target.summary.id).is_err());
    }

    #[test]
    fn deletes_save_after_creating_an_automatic_backup() {
        let (_temp, store, base) = make_store();
        store.register_base(&base).unwrap();
        let detail = store.create_instance("删除存档", "frost", "new").unwrap();
        let id = detail.summary.id.clone();
        let saves = PathBuf::from(&detail.paths.saves);
        fs::write(saves.join("Save1.ess"), b"one").unwrap();
        fs::write(saves.join("Save1.skse"), b"one-co").unwrap();
        fs::write(saves.join("Save2.ess"), b"two").unwrap();

        enable_auto_backup(&store, &id);
        let updated = store.delete_save(&id, "Save1.ess").unwrap();
        assert_eq!(updated.summary.save_count, 1);
        assert_eq!(updated.saves.len(), 1);
        assert_eq!(updated.saves[0].file_name, "Save2.ess");
        assert!(!saves.join("Save1.ess").exists());
        assert!(!saves.join("Save1.skse").exists());
        assert!(saves.join("Save2.ess").is_file());
        assert_eq!(updated.backups.len(), 1);
        assert_eq!(updated.backups[0].kind, "auto");
        assert_eq!(updated.backups[0].file_count, 3);
        let backup_dir =
            crate::saves::backups_dir(Path::new(&detail.paths.root)).join(&updated.backups[0].id);
        assert!(backup_dir.join("Save1.ess").is_file());
        assert!(backup_dir.join("Save1.skse").is_file());

        // Invalid names never delete anything and never create extra backups.
        assert!(store.delete_save(&id, "../Save2.ess").is_err());
        assert!(store.delete_save(&id, "Save2.txt").is_err());
        assert!(store.delete_save(&id, "Missing.ess").is_err());
        assert!(saves.join("Save2.ess").is_file());
        assert_eq!(store.instance_detail(&id).unwrap().backups.len(), 1);
    }

    #[test]
    fn save_deletion_and_import_respect_auto_backup_switch() {
        let (_temp, store, base) = make_store();
        store.register_base(&base).unwrap();
        let source = store.create_instance("来源", "frost", "new").unwrap();
        let target = store.create_instance("目标", "moss", "new").unwrap();
        let source_saves = PathBuf::from(&source.paths.saves);
        let target_saves = PathBuf::from(&target.paths.saves);
        fs::write(source_saves.join("Imported.ess"), b"x").unwrap();
        fs::write(target_saves.join("Save1.ess"), b"one").unwrap();
        fs::write(target_saves.join("Save2.ess"), b"two").unwrap();

        // Automatic backup is off by default: deleting and importing must not
        // silently create an "auto" backup behind the user's back.
        assert!(!store.load_meta(&target.summary.id).unwrap().save_backup.auto_enabled);
        let after_delete = store.delete_save(&target.summary.id, "Save1.ess").unwrap();
        assert!(after_delete.backups.is_empty());
        let after_delete_all = store.delete_all_saves(&target.summary.id).unwrap();
        assert!(after_delete_all.saves.is_empty());
        assert!(after_delete_all.backups.is_empty());
        let imported = store
            .import_saves(&target.summary.id, &source.summary.id)
            .unwrap();
        assert_eq!(imported.imported, 1);
        assert!(imported.detail.backups.is_empty());
    }

    #[test]
    fn delete_all_saves_creates_auto_backup_when_enabled() {
        let (_temp, store, base) = make_store();
        store.register_base(&base).unwrap();
        let detail = store.create_instance("删除全部", "frost", "new").unwrap();
        let id = detail.summary.id.clone();
        let saves = PathBuf::from(&detail.paths.saves);
        fs::write(saves.join("Save1.ess"), b"one").unwrap();
        fs::write(saves.join("Save2.ess"), b"two").unwrap();
        enable_auto_backup(&store, &id);

        let updated = store.delete_all_saves(&id).unwrap();
        assert!(updated.saves.is_empty());
        assert_eq!(updated.backups.len(), 1);
        assert_eq!(updated.backups[0].kind, "auto");
    }

    #[test]
    fn newly_installed_mods_start_at_lowest_priority() {
        let (temp, store, base) = make_store();
        store.register_base(&base).unwrap();
        let detail = store.create_instance("排序测试", "frost", "new").unwrap();
        let id = detail.summary.id;
        let archives = temp.path().join("archives");
        fs::create_dir_all(&archives).unwrap();

        let make_archive = |name: &str| {
            let path = archives.join(format!("{name}.zip"));
            let file = fs::File::create(&path).unwrap();
            let mut writer = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            writer.start_file(format!("Data/{name}.esp"), options).unwrap();
            writer.write_all(&tes4_bytes()).unwrap();
            writer.finish().unwrap();
            path
        };

        let first = make_archive("FirstMod");
        let second = make_archive("SecondMod");
        let after_first = store.install_mod(&id, &first).unwrap();
        assert_eq!(after_first.mods.len(), 1);
        assert_eq!(after_first.mods[0].name, "FirstMod");

        let after_second = store.install_mod(&id, &second).unwrap();
        let names: Vec<&str> = after_second.mods.iter().map(|m| m.name.as_str()).collect();
        // The newest import sits at the bottom of the displayed list, so its
        // displayed priority number is the largest (2) and priority is lowest.
        assert_eq!(names, vec!["FirstMod", "SecondMod"]);
        assert_eq!(
            after_second.mods.iter().position(|m| m.name == "SecondMod").unwrap() + 1,
            2
        );

        // Moving the bottom mod up still raises its priority as before.
        let second_id = after_second.mods[1].id.clone();
        let moved = store.move_mod(&id, &second_id, 1).unwrap();
        let moved_names: Vec<&str> = moved.mods.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(moved_names, vec!["SecondMod", "FirstMod"]);
    }

    #[test]
    fn repair_enables_provider_mods_and_moves_them_before_dependents() {
        let (_temp, store, base) = make_store();
        store.register_base(&base).unwrap();
        let detail = store.create_instance("自动修复", "frost", "new").unwrap();
        let id = detail.summary.id;
        let mut meta = store.load_meta(&id).unwrap();
        meta.mods.push(ModEntry {
            id: "m_dependent".into(),
            name: "Dependent".into(),
            enabled: true,
            plugins: vec!["Dependent.esp".into()],
            file_count: 1,
            size_bytes: 1,
            root_file_count: 0,
            source_archive: String::new(),
            installed_at: 0,
            plugin_headers: vec![PluginRef {
                name: "Dependent.esp".into(),
                masters: vec!["MissingMaster.esm".into()],
                is_light: false,
            }],
            nexus_mod_id: None,
            nexus_mod_name: None,
            nexus_file_version_id: None,
            nexus_version: None,
            nexus_url: None,
        });
        meta.mods.push(ModEntry {
            id: "m_provider".into(),
            name: "Provider".into(),
            enabled: false,
            plugins: vec!["MissingMaster.esm".into()],
            file_count: 1,
            size_bytes: 1,
            root_file_count: 0,
            source_archive: String::new(),
            installed_at: 0,
            plugin_headers: vec![PluginRef {
                name: "MissingMaster.esm".into(),
                masters: vec![],
                is_light: false,
            }],
            nexus_mod_id: None,
            nexus_mod_name: None,
            nexus_file_version_id: None,
            nexus_version: None,
            nexus_url: None,
        });
        meta.mods.push(ModEntry {
            id: "m_unrelated".into(),
            name: "Unrelated".into(),
            enabled: false,
            plugins: vec!["Other.esp".into()],
            file_count: 1,
            size_bytes: 1,
            root_file_count: 0,
            source_archive: String::new(),
            installed_at: 0,
            plugin_headers: vec![PluginRef {
                name: "Other.esp".into(),
                masters: vec![],
                is_light: false,
            }],
            nexus_mod_id: None,
            nexus_mod_name: None,
            nexus_file_version_id: None,
            nexus_version: None,
            nexus_url: None,
        });
        store.save_meta(&meta).unwrap();
        let before = store.instance_detail(&id).unwrap();
        assert_eq!(before.summary.missing_master_count, 1);

        let result = store.repair_missing_masters(&id).unwrap();
        assert_eq!(result.enabled_mods, vec!["Provider"]);
        assert_eq!(result.moved_mods, vec!["Provider"]);
        assert_eq!(result.remaining_count, 0);
        assert_eq!(result.detail.summary.missing_master_count, 0);
        let repaired = store.load_meta(&id).unwrap();
        let provider_index = repaired.mods.iter().position(|m| m.name == "Provider").unwrap();
        let dependent_index = repaired.mods.iter().position(|m| m.name == "Dependent").unwrap();
        let unrelated = repaired.mods.iter().find(|m| m.name == "Unrelated").unwrap();
        assert!(repaired.mods[provider_index].enabled);
        assert!(provider_index < dependent_index);
        assert!(!unrelated.enabled);
        let names: Vec<&str> = result.detail.mods.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, vec!["Unrelated", "Dependent", "Provider"]);
    }

    #[test]
    fn error_report_contains_instance_and_missing_masters() {
        let (_temp, store, base) = make_store();
        store.register_base(&base).unwrap();
        let detail = store.create_instance("报告实例", "frost", "new").unwrap();
        let id = detail.summary.id;
        let mut meta = store.load_meta(&id).unwrap();
        let now = now_ms();
        meta.mods.push(ModEntry {
            id: "m_report".into(),
            name: "ReportMod".into(),
            enabled: true,
            plugins: vec!["Report.esp".into()],
            file_count: 1,
            size_bytes: 1,
            root_file_count: 0,
            source_archive: String::new(),
            installed_at: now,
            plugin_headers: vec![PluginRef {
                name: "Report.esp".into(),
                masters: vec!["ReportMissing.esm".into()],
                is_light: false,
            }],
            nexus_mod_id: None,
            nexus_mod_name: None,
            nexus_file_version_id: None,
            nexus_version: None,
            nexus_url: None,
        });
        store.save_meta(&meta).unwrap();

        let report =
            crate::report::build_error_report(&store, Some(&id), "启动失败", "缺少前置插件");
        assert!(report.contains("Hua Skyrim Launcher 错误报告"));
        assert!(report.contains("错误标题：启动失败"));
        assert!(report.contains("缺少前置插件"));
        assert!(report.contains("实例：报告实例"));
        assert!(report.contains("ReportMod"));
        assert!(report.contains("ReportMissing.esm"));

        let global = crate::report::build_error_report(&store, None, "本体错误", "无法识别本体");
        assert!(global.contains("启动器信息"));
        assert!(global.contains("无法识别本体"));
    }

    #[test]
    fn reorders_mods_from_display_order() {
        let (_temp, store, base) = make_store();
        store.register_base(&base).unwrap();
        let detail = store.create_instance("拖动排序", "gold", "new").unwrap();
        let id = detail.summary.id;
        let mut meta = store.load_meta(&id).unwrap();
        for n in 1..=3 {
            meta.mods.push(ModEntry {
                id: format!("m_test{n}"),
                name: format!("Mod {n}"),
                enabled: true,
                plugins: vec![],
                file_count: 0,
                size_bytes: 0,
                root_file_count: 0,
                source_archive: String::new(),
                installed_at: 0,
                plugin_headers: vec![],
                nexus_mod_id: None,
                nexus_mod_name: None,
                nexus_file_version_id: None,
                nexus_version: None,
                nexus_url: None,
            });
        }
        store.save_meta(&meta).unwrap();

        // Display order is high -> low, so the stored list reads in reverse.
        let detail = store.instance_detail(&id).unwrap();
        let displayed: Vec<&str> = detail.mods.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(displayed, vec!["Mod 3", "Mod 2", "Mod 1"]);

        let reordered = store
            .reorder_mods(
                &id,
                vec!["m_test1".to_string(), "m_test3".to_string(), "m_test2".to_string()],
            )
            .unwrap();
        let names: Vec<&str> = reordered.mods.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, vec!["Mod 1", "Mod 3", "Mod 2"]);

        // The stored layout stays lowest -> highest priority.
        let stored = store.load_meta(&id).unwrap();
        let stored_names: Vec<&str> = stored.mods.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(stored_names, vec!["Mod 2", "Mod 3", "Mod 1"]);

        // A stale list from the UI is rejected instead of silently dropping mods.
        assert!(store.reorder_mods(&id, vec!["m_test1".to_string()]).is_err());
    }

    #[test]
    fn instance_mod_skse_wins_over_the_shared_base() {
        let (_temp, store, base) = make_store();
        store.register_base(&base).unwrap();
        let detail = store.create_instance("SKSE 来源", "frost", "new").unwrap();
        let id = detail.summary.id.clone();
        let dir = store.instance_dir(&id).unwrap();

        // The fake base ships skse64_loader.exe, so this is the fallback source.
        let with_base = store.instance_detail(&id).unwrap();
        assert_eq!(with_base.skse_source, "base");
        assert!(with_base.skse_mod_name.is_none());

        let mut meta = store.load_meta(&id).unwrap();
        meta.mods.push(ModEntry {
            id: "m_skse".into(),
            name: "SKSE Pack".into(),
            enabled: true,
            plugins: vec![],
            file_count: 1,
            size_bytes: 1,
            root_file_count: 1,
            source_archive: String::new(),
            installed_at: 0,
            plugin_headers: vec![],
            nexus_mod_id: None,
            nexus_mod_name: None,
            nexus_file_version_id: None,
            nexus_version: None,
            nexus_url: None,
        });
        store.save_meta(&meta).unwrap();
        let mod_root = dir.join("mods").join("m_skse").join("root");
        fs::create_dir_all(&mod_root).unwrap();
        fs::write(mod_root.join("skse64_loader.exe"), b"MZ").unwrap();

        let with_mod = store.instance_detail(&id).unwrap();
        assert_eq!(with_mod.skse_source, "instance");
        assert_eq!(with_mod.skse_mod_name.as_deref(), Some("SKSE Pack"));

        // A disabled Mod must not provide SKSE.
        let mut meta = store.load_meta(&id).unwrap();
        meta.mods.iter_mut().for_each(|entry| entry.enabled = false);
        store.save_meta(&meta).unwrap();
        assert_eq!(store.instance_detail(&id).unwrap().skse_source, "base");
    }

    #[test]
    fn play_stats_combines_daily_sessions_across_instances() {
        let (_temp, store, base) = make_store();
        store.register_base(&base).unwrap();
        let a = store.create_instance("统计 A", "frost", "new").unwrap();
        let b = store.create_instance("统计 B", "moss", "new").unwrap();
        let a_dir = store.instance_dir(&a.summary.id).unwrap();
        let b_dir = store.instance_dir(&b.summary.id).unwrap();

        let start = 1_790_000_000_000i64;
        crate::playstats::record_session(&a_dir, start, start + 60_000);
        crate::playstats::record_session(&a_dir, start + 86_400_000, start + 86_400_000 + 360_000);
        crate::playstats::record_session(&b_dir, start, start + 30_000);

        let mut meta = store.load_meta(&a.summary.id).unwrap();
        meta.play_time_ms = 420_000;
        store.save_meta(&meta).unwrap();

        let stats = store.play_stats().unwrap();
        let inst_a = stats
            .instances
            .iter()
            .find(|item| item.instance_id == a.summary.id)
            .unwrap();
        assert_eq!(inst_a.total_ms, 420_000);
        assert_eq!(inst_a.sessions.len(), 2);
        assert_eq!(inst_a.days.len(), 2);
        assert_eq!(inst_a.days[0].duration_ms, 60_000);
        assert_eq!(inst_a.days[1].duration_ms, 360_000);
        let day_total: u64 = stats.days.iter().map(|day| day.duration_ms).sum();
        assert_eq!(day_total, 450_000);
    }

    #[cfg(windows)]
    #[test]
    fn locks_every_instance_mutation_while_the_game_is_running() {
        use std::process::{Command, Stdio};
        fn assert_locked<T>(result: AppResult<T>) {
            match result {
                Ok(_) => panic!("mutation must be rejected while the game is running"),
                Err(error) => {
                    let message = error.to_string();
                    assert!(message.contains("实例已锁定"), "unexpected message: {message}");
                }
            }
        }
        let (_temp, store, base) = make_store();
        store.register_base(&base).unwrap();
        let detail = store.create_instance("锁定测试", "frost", "new").unwrap();
        let id = detail.summary.id.clone();
        let root = store.root().to_path_buf();
        let mut child = Command::new("ping.exe")
            .args(["-n", "60", "127.0.0.1"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        crate::runtime::register_session(
            &id,
            child.id(),
            &root.join("launch.log"),
            &root,
            crate::util::now_ms(),
        )
        .unwrap();
        assert!(crate::runtime::is_instance_running(&id));

        assert_locked(store.update_instance(&id, Some("改名".into()), None));
        assert_locked(store.delete_instance(&id));
        assert_locked(store.clone_instance(&id));
        assert_locked(store.set_mod_enabled(&id, "missing", false));
        assert_locked(store.move_mod(&id, "missing", 1));
        assert_locked(store.reorder_mods(&id, Vec::new()));
        assert_locked(store.remove_mod(&id, "missing"));
        assert_locked(store.reorder_plugins(&id, Vec::new()));
        assert_locked(store.set_plugin_enabled(&id, "Test.esp", false));
        assert_locked(store.auto_sort_plugins(&id));
        assert_locked(store.repair_missing_masters(&id));
        assert_locked(store.set_instance_auto_snapshot_keep(&id, Some(5)));
        assert_locked(store.update_save_backup_settings(&id, detail.save_backup.clone()));
        // Backing up saves stays available while the game is running.
        fs::write(store.instance_dir(&id).unwrap().join("saves").join("live.ess"), b"save").unwrap();
        let backed_up = store.backup_saves(&id).unwrap();
        assert_eq!(backed_up.backups.len(), 1);
        assert_locked(store.import_saves(&id, "i_other"));
        assert_locked(crate::snapshots::create_manual(&store, &id, "锁定"));
        assert_locked(crate::snapshots::delete(&store, &id, "s_missing"));
        assert_locked(crate::snapshots::restore(&store, &id, "s_missing"));
        assert_locked(crate::presets::create(&store, &id, "锁定", "enb", ""));
        assert_locked(crate::presets::apply(&store, &id, "p_missing"));
        assert_locked(crate::presets::overwrite(&store, &id, "p_missing"));
        assert_locked(crate::presets::edit(&store, &id, "p_missing", Some("x"), None));
        assert_locked(crate::presets::delete(&store, &id, "p_missing"));
        assert_locked(crate::tools::save_tool(
            &store,
            &id,
            None,
            "锁定",
            "missing.exe",
            Vec::new(),
            "",
        ));
        assert_locked(crate::tools::delete_tool(&store, &id, "t_missing"));
        assert_eq!(store.load_meta(&id).unwrap().name, "锁定测试");

        crate::runtime::stop_game(&id).unwrap();
        let _ = child.wait();
        assert!(!crate::runtime::is_instance_running(&id));
        store.update_instance(&id, Some("已解锁".into()), None).unwrap();
        assert_eq!(store.load_meta(&id).unwrap().name, "已解锁");
    }
}
