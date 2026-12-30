//! Persisted Mod favorites, grouped into user-defined collections.
//!
//! Stored as `mod-favorites.json` in the launcher data root so favorites are
//! shared by all instances. Each entry keeps a small snapshot of the Nexus mod
//! so the favorites page works without another Nexus request.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::nexus::NexusModSummary;
use crate::util::{new_id, now_ms, read_json, write_json};

const FAVORITES_FILE: &str = "mod-favorites.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteMod {
    #[serde(flatten)]
    pub summary: NexusModSummary,
    pub added_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteCollection {
    pub id: String,
    pub name: String,
    pub created_at: i64,
    #[serde(default)]
    pub mods: Vec<FavoriteMod>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FavoritesFile {
    #[serde(default)]
    collections: Vec<FavoriteCollection>,
}

fn load(root: &Path) -> FavoritesFile {
    let path = root.join(FAVORITES_FILE);
    if !path.is_file() {
        return FavoritesFile::default();
    }
    read_json::<FavoritesFile>(&path).unwrap_or_default()
}

fn save(root: &Path, file: &FavoritesFile) -> AppResult<()> {
    write_json(&root.join(FAVORITES_FILE), file)
}

pub fn list(root: &Path) -> AppResult<Vec<FavoriteCollection>> {
    let mut collections = load(root).collections;
    collections.sort_by_key(|collection| collection.created_at);
    Ok(collections)
}

pub fn create_collection(root: &Path, name: &str) -> AppResult<Vec<FavoriteCollection>> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::msg(crate::tr!("收藏夹名称不能为空")));
    }
    if name.chars().count() > 40 {
        return Err(AppError::msg(crate::tr!("收藏夹名称不能超过 40 个字符")));
    }
    let mut file = load(root);
    if file
        .collections
        .iter()
        .any(|collection| collection.name.eq_ignore_ascii_case(name))
    {
        return Err(AppError::msg(crate::tr!("已经有同名收藏夹")));
    }
    file.collections.push(FavoriteCollection {
        id: new_id("fc"),
        name: name.to_string(),
        created_at: now_ms(),
        mods: Vec::new(),
    });
    save(root, &file)?;
    list(root)
}

pub fn delete_collection(root: &Path, collection_id: &str) -> AppResult<Vec<FavoriteCollection>> {
    let mut file = load(root);
    let before = file.collections.len();
    file.collections.retain(|collection| collection.id != collection_id);
    if file.collections.len() == before {
        return Err(AppError::msg(crate::tr!("找不到这个收藏夹")));
    }
    save(root, &file)?;
    list(root)
}

/// Makes the mod belong exactly to the given collection ids. This lets the
/// detail-page dialog add it to or remove it from several collections at once.
pub fn set_mod_collections(
    root: &Path,
    summary: &NexusModSummary,
    collection_ids: &[String],
) -> AppResult<Vec<FavoriteCollection>> {
    if summary.game_scoped_id.trim().is_empty() {
        return Err(AppError::msg(crate::tr!("Mod ID 格式不正确")));
    }
    let wanted: std::collections::HashSet<&str> =
        collection_ids.iter().map(|id| id.as_str()).collect();
    let mut file = load(root);
    let mut changed = false;
    for collection in &mut file.collections {
        let present = collection
            .mods
            .iter()
            .any(|item| item.summary.game_scoped_id == summary.game_scoped_id);
        let keep = wanted.contains(collection.id.as_str());
        if keep && !present {
            collection.mods.push(FavoriteMod {
                summary: summary.clone(),
                added_at: now_ms(),
            });
            changed = true;
        } else if !keep && present {
            collection
                .mods
                .retain(|item| item.summary.game_scoped_id != summary.game_scoped_id);
            changed = true;
        }
    }
    if changed {
        save(root, &file)?;
    }
    list(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(mod_id: &str, name: &str) -> NexusModSummary {
        NexusModSummary {
            id: format!("uid-{mod_id}"),
            game_scoped_id: mod_id.to_string(),
            name: name.to_string(),
            summary: "summary".to_string(),
            version: "1.0".to_string(),
            author: "author".to_string(),
            category: "Gameplay".to_string(),
            thumbnail_url: String::new(),
            endorsements: 1,
            downloads: 2,
            unique_downloads: 3,
            file_size_kb: 4,
            created_at: String::new(),
            updated_at: String::new(),
            adult: false,
            supports_mod_managers: true,
        }
    }

    #[test]
    fn favorites_collections_round_trip() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let first = create_collection(root, "必装").unwrap();
        let second = create_collection(root, "画面").unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(second.len(), 2);
        assert!(create_collection(root, "必装").is_err());

        let mod_a = summary("123", "Mod A");
        let collections = set_mod_collections(
            root,
            &mod_a,
            &[first[0].id.clone(), second[1].id.clone()],
        )
        .unwrap();
        assert!(collections
            .iter()
            .all(|collection| collection.mods.len() == 1));

        let collections = set_mod_collections(root, &mod_a, &[second[1].id.clone()]).unwrap();
        assert_eq!(collections[0].mods.len(), 0);
        assert_eq!(collections[1].mods.len(), 1);

        let collections = delete_collection(root, &second[1].id).unwrap();
        assert_eq!(collections.len(), 1);
        assert!(delete_collection(root, "missing").is_err());
    }
}
