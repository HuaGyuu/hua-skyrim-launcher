use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::{AppError, AppResult};
use crate::http;
use crate::model::ModBrowserConfig;
use crate::secrets;
use crate::translate::TranslationUsage;

pub const GAME_DOMAIN: &str = "skyrimspecialedition";
/// Nexus numeric game id for Skyrim Special Edition (required by modId filters).
const GAME_ID: &str = "1704";
const API_BASE: &str = "https://api.nexusmods.com/v3";
const GRAPHQL_URL: &str = "https://api.nexusmods.com/v2/graphql";
const SITE_BASE: &str = "https://www.nexusmods.com";
const APP_NAME: &str = "Hua-Skyrim-Launcher";
const APP_VERSION: &str = "0.3.4";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusModSummary {
    pub id: String,
    pub game_scoped_id: String,
    pub name: String,
    pub summary: String,
    pub version: String,
    pub author: String,
    pub category: String,
    pub thumbnail_url: String,
    pub endorsements: u64,
    pub downloads: u64,
    pub unique_downloads: u64,
    pub file_size_kb: u64,
    pub created_at: String,
    pub updated_at: String,
    pub adult: bool,
    pub supports_mod_managers: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusSearchResult {
    pub mods: Vec<NexusModSummary>,
    pub total: Option<u64>,
    pub page: u32,
    pub page_size: u32,
    pub has_more: bool,
}

/// One Skyrim Special Edition mod category (from the Nexus GraphQL facet).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct NexusCategory {
    pub name: String,
    pub count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusMainFile {
    pub id: String,
    pub game_scoped_id: String,
    pub is_primary: bool,
    pub supports_mod_managers: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusModDetail {
    pub id: String,
    pub game_scoped_id: String,
    pub name: String,
    pub author: String,
    pub version: String,
    pub description: String,
    pub category: String,
    pub tags: Vec<String>,
    /// Languages supported by the mod, from the Nexus "Language" tag category.
    #[serde(default)]
    pub languages: Vec<String>,
    pub downloads: u64,
    pub endorsements: u64,
    pub thumbnail_url: String,
    pub primary_image_url: String,
    pub gallery_images: Vec<NexusGalleryImage>,
    pub adult: bool,
    pub status: String,
    pub main_file_version: Option<NexusMainFile>,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusGalleryImage {
    pub id: String,
    pub url: String,
    pub thumbnail_url: String,
    pub title: String,
}

/// One mod file version. Also used for prerequisite candidates.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct NexusFileVersion {
    pub mod_uid: String,
    pub mod_id: String,
    pub mod_name: String,
    pub mod_author: String,
    pub mod_version: String,
    pub file_uid: String,
    pub file_name: String,
    pub version_uid: String,
    pub version_game_scoped_id: String,
    pub version_name: String,
    pub version: String,
    pub category: String,
    pub uploaded_at: String,
    pub is_primary: bool,
    /// False for file groups Nexus keeps available but no longer lists as active.
    #[serde(default = "default_true")]
    pub file_active: bool,
    pub supports_mod_managers: bool,
    pub security_scan_status: String,
    pub size_bytes: u64,
    pub description: String,
    pub mod_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusDependencyGroup {
    pub id: String,
    /// OR-alternatives: any one candidate satisfies this prerequisite.
    pub candidates: Vec<NexusFileVersion>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModBrowserSettingsView {
    #[serde(flatten)]
    pub config: ModBrowserConfig,
    pub has_nexus_key: bool,
    pub nexus_key_hint: Option<String>,
    pub has_microsoft_key: bool,
    pub microsoft_key_hint: Option<String>,
    pub microsoft_region: String,
    pub has_deepl_key: bool,
    pub deepl_key_hint: Option<String>,
    pub translation_usage: TranslationUsage,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModBrowserSettingsInput {
    pub download_dir: Option<String>,
    pub auto_enable: bool,
    pub translation_enabled: bool,
    pub translation_engine: String,
    pub translation_target: String,
    #[serde(default)]
    pub translation_model: Option<String>,
    #[serde(default)]
    pub recommend_model: Option<String>,
    pub auto_translate_list: bool,
    pub auto_translate_detail: bool,
    /// None = keep existing, Some("") = clear, Some(value) = replace.
    pub nexus_api_key: Option<String>,
    pub microsoft_api_key: Option<String>,
    pub microsoft_region: Option<String>,
    pub deepl_api_key: Option<String>,
}

pub fn nexus_key(root: &Path) -> Option<String> {
    secrets::get_secret(root, secrets::NEXUS_API_KEY)
}

fn auth_headers(key: Option<&str>, extra: &[(&str, String)]) -> Vec<(String, String)> {
    let mut headers = vec![
        ("Accept".to_string(), "application/json".to_string()),
        ("Application-Name".to_string(), APP_NAME.to_string()),
        ("Application-Version".to_string(), APP_VERSION.to_string()),
    ];
    if let Some(key) = key.filter(|value| !value.trim().is_empty()) {
        headers.push(("apikey".to_string(), key.trim().to_string()));
    }
    for (name, value) in extra {
        headers.push((name.to_string(), value.clone()));
    }
    headers
}

fn clean_detail(text: &str) -> String {
    text.trim().chars().take(260).collect()
}

fn api_error(status: u16, body: &Value) -> AppError {
    let detail = body
        .get("detail")
        .and_then(Value::as_str)
        .or_else(|| body.get("title").and_then(Value::as_str))
        .map(clean_detail)
        .unwrap_or_default();
    let message = match status {
        401 => crate::tr!("Nexus API Key 无效或未填写，请到「Mod 浏览 → 设置」检查"),
        403 => {
            if detail.is_empty() {
                crate::tr!("Nexus 拒绝了这个请求（可能没有权限或没有填写 API Key）")
            } else {
                crate::tr!("Nexus 拒绝了这个请求：{}", detail)
            }
        }
        404 => crate::tr!("Nexus 上找不到这个 Mod 或文件"),
        410 => crate::tr!("下载授权已过期，请重新打开网页获取"),
        429 => crate::tr!("Nexus 请求过于频繁，请稍后再试"),
        451 => crate::tr!("这个 Mod 需要年龄验证，请先在 Nexus 网页确认年龄设置"),
        500..=599 => crate::tr!("Nexus 服务器暂时出错（HTTP {}），请稍后重试", status),
        _ => {
            if detail.is_empty() {
                crate::tr!("Nexus 返回错误（HTTP {}）", status)
            } else {
                crate::tr!("Nexus 返回错误（HTTP {}）：{}", status, detail)
            }
        }
    };
    AppError::msg(message)
}

fn parse_json(response: &http::HttpResponse) -> Value {
    serde_json::from_slice(&response.body).unwrap_or(Value::Null)
}

const NEXUS_MAX_ATTEMPTS: u32 = 3;

/// Nexus 的 500/502/503/504 多为服务端临时故障，稍等后重试往往就能恢复。
fn transient_status(status: u16) -> bool {
    matches!(status, 500 | 502 | 503 | 504)
}

/// 发送一次 Nexus API 请求：遇到 5xx 时最多再重试两次（400ms / 800ms 退避）。
fn nexus_request(
    method: &str,
    url: &str,
    headers: &[(String, String)],
    body: Option<&[u8]>,
    timeout_secs: u64,
) -> AppResult<http::HttpResponse> {
    let mut attempt = 1;
    loop {
        let response = http::request(method, url, headers, body, timeout_secs)?;
        if !transient_status(response.status) || attempt >= NEXUS_MAX_ATTEMPTS {
            return Ok(response);
        }
        std::thread::sleep(std::time::Duration::from_millis(
            400 * u64::from(attempt),
        ));
        attempt += 1;
    }
}

fn request_api(
    method: &str,
    path: &str,
    key: Option<&str>,
    body: Option<&Value>,
    timeout_secs: u64,
) -> AppResult<Value> {
    let url = format!("{API_BASE}{path}");
    let mut headers = auth_headers(key, &[]);
    if body.is_some() {
        headers.push(("Content-Type".to_string(), "application/json".to_string()));
    }
    let body_bytes = body.map(|value| value.to_string().into_bytes());
    let response = nexus_request(
        method,
        &url,
        &headers,
        body_bytes.as_deref(),
        timeout_secs,
    )?;
    let value = parse_json(&response);
    if !(200..300).contains(&response.status) {
        return Err(api_error(response.status, &value));
    }
    Ok(value)
}

fn unwrap_data(value: &Value) -> &Value {
    value.get("data").unwrap_or(value)
}

fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn num(value: &Value, key: &str) -> u64 {
    value.get(key).and_then(Value::as_u64).unwrap_or(0)
}

fn bool_field(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn default_true() -> bool {
    true
}

pub fn search_mods(
    root: &Path,
    query: &str,
    sort: &str,
    page: u32,
    page_size: u32,
    include_adult: bool,
    only_mod_managers: bool,
    categories: &[String],
    tags: &[String],
    languages: &[String],
) -> AppResult<NexusSearchResult> {
    let page = page.max(1);
    let page_size = page_size.clamp(1, 50);
    if !categories.is_empty() || !tags.is_empty() || !languages.is_empty() {
        return search_mods_graphql(
            query,
            sort,
            page,
            page_size,
            include_adult,
            only_mod_managers,
            categories,
            tags,
            languages,
        );
    }
    let sort_field = match sort {
        "downloads" | "updated" | "new" | "endorsements" => sort,
        _ => "endorsements",
    };
    let mut filters = serde_json::Map::new();
    filters.insert("games".into(), json!([GAME_DOMAIN]));
    filters.insert(
        "adult".into(),
        json!(if include_adult { "include" } else { "exclude" }),
    );
    if only_mod_managers {
        filters.insert("supports_mod_managers".into(), json!(true));
    }
    let mut payload = serde_json::Map::new();
    let trimmed = query.trim();
    if !trimmed.is_empty() {
        payload.insert("query".into(), json!(trimmed));
    }
    payload.insert("filters".into(), Value::Object(filters));
    payload.insert(
        "sort".into(),
        json!({"field": sort_field, "direction": "desc"}),
    );
    payload.insert(
        "pagination".into(),
        json!({"type": "page", "page": page, "page_size": page_size}),
    );
    let key = nexus_key(root);
    let value = request_api(
        "POST",
        "/mods/search",
        key.as_deref(),
        Some(&Value::Object(payload)),
        40,
    )?;
    let data = unwrap_data(&value);
    let mods: Vec<NexusModSummary> = data
        .get("mods")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .map(|item| NexusModSummary {
                    id: text(item, "id"),
                    game_scoped_id: text(item, "game_scoped_id"),
                    name: text(item, "name"),
                    summary: text(item, "summary"),
                    version: text(item, "version"),
                    author: item
                        .get("author")
                        .map(|author| text(author, "name"))
                        .unwrap_or_default(),
                    category: item
                        .get("category")
                        .map(|category| text(category, "name"))
                        .unwrap_or_default(),
                    thumbnail_url: text(item, "thumbnail_url"),
                    endorsements: num(item, "endorsements"),
                    downloads: num(item, "downloads"),
                    unique_downloads: num(item, "unique_downloads"),
                    file_size_kb: num(item, "file_size_kilobytes"),
                    created_at: text(item, "created_at"),
                    updated_at: text(item, "updated_at"),
                    adult: bool_field(item, "adult"),
                    supports_mod_managers: bool_field(item, "supports_vortex")
                        || bool_field(item, "supports_mod_managers"),
                })
                .collect()
        })
        .unwrap_or_default();
    let meta = value.get("meta").cloned().unwrap_or(Value::Null);
    let total = meta
        .get("total_count")
        .and_then(Value::as_u64)
        .or_else(|| meta.get("total").and_then(Value::as_u64));
    let has_more = total
        .map(|count| (page as u64) * (page_size as u64) < count)
        .unwrap_or(mods.len() >= page_size as usize);
    Ok(NexusSearchResult {
        mods,
        total,
        page,
        page_size,
        has_more,
    })
}

fn graphql_request(query: &str, variables: Value, timeout_secs: u64) -> AppResult<Value> {
    let body = json!({ "query": query, "variables": variables }).to_string();
    let headers = vec![("Content-Type".to_string(), "application/json".to_string())];
    let response = nexus_request(
        "POST",
        GRAPHQL_URL,
        &headers,
        Some(body.as_bytes()),
        timeout_secs,
    )?;
    let value = parse_json(&response);
    if !(200..300).contains(&response.status) {
        return Err(api_error(response.status, &value));
    }
    if let Some(errors) = value.get("errors").and_then(Value::as_array) {
        if !errors.is_empty() {
            let detail = errors
                .iter()
                .filter_map(|error| error.get("message").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("; ");
            return Err(AppError::msg(crate::tr!("Nexus GraphQL 错误：{}", detail)));
        }
    }
    Ok(value.get("data").cloned().unwrap_or(Value::Null))
}

fn graphql_mod_summary(node: &Value) -> NexusModSummary {
    NexusModSummary {
        id: text(node, "id"),
        game_scoped_id: num(node, "modId").to_string(),
        name: text(node, "name"),
        summary: text(node, "summary"),
        version: text(node, "version"),
        author: text(node, "author"),
        category: text(node, "category"),
        thumbnail_url: text(node, "thumbnailUrl"),
        endorsements: num(node, "endorsements"),
        downloads: num(node, "downloads"),
        unique_downloads: num(node, "uniqueDownloads"),
        file_size_kb: num(node, "fileSize"),
        created_at: text(node, "createdAt"),
        updated_at: text(node, "updatedAt"),
        adult: bool_field(node, "adultContent"),
        supports_mod_managers: bool_field(node, "supportsVortex"),
    }
}

/// Builds one OR-group for a multi-value facet filter.
fn facet_filter_group(field: &str, values: &[String]) -> Option<Value> {
    let values: Vec<&str> = values
        .iter()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .collect();
    if values.is_empty() {
        return None;
    }
    if values.len() == 1 {
        let mut leaf = serde_json::Map::new();
        leaf.insert(
            field.to_string(),
            json!({ "value": values[0], "op": "EQUALS" }),
        );
        return Some(Value::Object(leaf));
    }
    let parts: Vec<Value> = values
        .iter()
        .map(|value| {
            let mut leaf = serde_json::Map::new();
            leaf.insert(
                field.to_string(),
                json!({ "value": value, "op": "EQUALS" }),
            );
            Value::Object(leaf)
        })
        .collect();
    let mut group = serde_json::Map::new();
    group.insert("op".into(), json!("OR"));
    group.insert("filter".into(), Value::Array(parts));
    Some(Value::Object(group))
}

/// GraphQL filter shared by search and random browsing. Different dimensions
/// (category / tag / language) are ANDed, while multiple values inside one
/// dimension are ORed.
fn build_mods_filter(
    query: &str,
    include_adult: bool,
    only_mod_managers: bool,
    categories: &[String],
    tags: &[String],
    languages: &[String],
) -> Value {
    let mut filter = serde_json::Map::new();
    filter.insert(
        "gameDomainName".into(),
        json!({ "value": GAME_DOMAIN, "op": "EQUALS" }),
    );
    let trimmed = query.trim();
    if !trimmed.is_empty() {
        filter.insert("name".into(), json!({ "value": trimmed, "op": "WILDCARD" }));
    }
    if !include_adult {
        filter.insert(
            "adultContent".into(),
            json!({ "value": false, "op": "EQUALS" }),
        );
    }
    if only_mod_managers {
        filter.insert(
            "supportsVortex".into(),
            json!({ "value": true, "op": "EQUALS" }),
        );
    }
    let mut groups: Vec<Value> = Vec::new();
    for (field, values) in [
        ("categoryName", categories),
        ("tag", tags),
        ("languageName", languages),
    ] {
        if let Some(group) = facet_filter_group(field, values) {
            groups.push(group);
        }
    }
    match groups.len() {
        0 => {}
        1 => {
            filter.insert("filter".into(), groups.remove(0));
        }
        _ => {
            filter.insert("filter".into(), Value::Array(groups));
        }
    }
    Value::Object(filter)
}

/// The v3 REST search cannot filter by category/tag/language. This GraphQL
/// query can, and returns real per-filter pages (totalCount is the total).
fn search_mods_graphql(
    query: &str,
    sort: &str,
    page: u32,
    page_size: u32,
    include_adult: bool,
    only_mod_managers: bool,
    categories: &[String],
    tags: &[String],
    languages: &[String],
) -> AppResult<NexusSearchResult> {
    let filter = build_mods_filter(
        query,
        include_adult,
        only_mod_managers,
        categories,
        tags,
        languages,
    );
    let sort_field = match sort {
        "downloads" => "downloads",
        "updated" => "updatedAt",
        "new" => "createdAt",
        _ => "endorsements",
    };
    let mut sort_entry = serde_json::Map::new();
    sort_entry.insert(sort_field.to_string(), json!({ "direction": "DESC" }));
    let variables = json!({
        "filter": filter,
        "sort": [Value::Object(sort_entry)],
        "count": page_size,
        "offset": (page - 1) * page_size,
    });
    let data = graphql_request(
        r#"
query SearchMods($filter: ModsFilter, $sort: [ModsSort!], $count: Int, $offset: Int) {
  mods(filter: $filter, sort: $sort, count: $count, offset: $offset) {
    totalCount
    nodes {
      id
      modId
      name
      summary
      version
      author
      category
      thumbnailUrl
      endorsements
      downloads
      fileSize
      createdAt
      updatedAt
      adultContent
      supportsVortex
    }
  }
}
"#,
        variables,
        40,
    )?;
    let mods_value = data.get("mods").cloned().unwrap_or(Value::Null);
    let nodes = mods_value
        .get("nodes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mods: Vec<NexusModSummary> = nodes.iter().map(graphql_mod_summary).collect();
    let total = mods_value.get("totalCount").and_then(Value::as_u64);
    let has_more = total
        .map(|count| (page as u64) * (page_size as u64) < count)
        .unwrap_or(mods.len() >= page_size as usize);
    Ok(NexusSearchResult {
        mods,
        total,
        page,
        page_size,
        has_more,
    })
}

/// Translation mods have no structured link to the original mod in the Nexus
/// GraphQL schema. Search by the original name plus the "Translation" and
/// language tags, and return the candidates most-endorsed first.
pub fn search_translation_mods(
    _root: &Path,
    name: &str,
    language: &str,
) -> AppResult<NexusSearchResult> {
    let name = name.trim();
    let language = language.trim();
    let mut filter = serde_json::Map::new();
    filter.insert(
        "gameDomainName".into(),
        json!({ "value": GAME_DOMAIN, "op": "EQUALS" }),
    );
    filter.insert(
        "adultContent".into(),
        json!({ "value": false, "op": "EQUALS" }),
    );
    if !name.is_empty() {
        filter.insert("name".into(), json!({ "value": name, "op": "WILDCARD" }));
    }
    let mut groups = vec![json!({ "tag": { "value": "Translation", "op": "EQUALS" } })];
    if !language.is_empty() {
        groups.push(json!({ "tag": { "value": language, "op": "EQUALS" } }));
    }
    filter.insert("filter".into(), Value::Array(groups));
    let variables = json!({
        "filter": Value::Object(filter),
        "sort": [ { "endorsements": { "direction": "DESC" } } ],
        "count": 24u32,
    });
    let data = graphql_request(
        r#"
query TranslationMods($filter: ModsFilter, $sort: [ModsSort!], $count: Int) {
  mods(filter: $filter, sort: $sort, count: $count) {
    totalCount
    nodes {
      id
      modId
      name
      summary
      version
      author
      category
      thumbnailUrl
      endorsements
      downloads
      fileSize
      createdAt
      updatedAt
      adultContent
      supportsVortex
    }
  }
}
"#,
        variables,
        40,
    )?;
    let mods_value = data.get("mods").cloned().unwrap_or(Value::Null);
    let nodes = mods_value
        .get("nodes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mods: Vec<NexusModSummary> = nodes.iter().map(graphql_mod_summary).collect();
    let total = mods_value.get("totalCount").and_then(Value::as_u64);
    Ok(NexusSearchResult {
        mods,
        total,
        page: 1,
        page_size: 24,
        has_more: false,
    })
}

static RANDOM_CURSOR: AtomicU64 = AtomicU64::new(0);

/// Returns one random page of 12 mods for the "random mod" screen.
pub fn random_mods(root: &Path, include_adult: bool) -> AppResult<NexusSearchResult> {
    const PAGE_SIZE: u32 = 12;
    let _ = root;
    let probe = search_mods_graphql(
        "",
        "endorsements",
        1,
        1,
        include_adult,
        false,
        &[],
        &[],
        &[],
    )?;
    let total = probe.total.unwrap_or(0);
    if total == 0 {
        return Ok(probe);
    }
    let max_page = ((total + PAGE_SIZE as u64 - 1) / PAGE_SIZE as u64).max(1) as u32;
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0);
    let counter = RANDOM_CURSOR.fetch_add(1, Ordering::Relaxed);
    let mixed = nanos ^ counter.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let page = (mixed % max_page as u64 + 1) as u32;
    let mut result = search_mods_graphql(
        "",
        "endorsements",
        page,
        PAGE_SIZE,
        include_adult,
        false,
        &[],
        &[],
        &[],
    )?;
    if result.mods.is_empty() {
        result = search_mods_graphql(
            "",
            "endorsements",
            1,
            PAGE_SIZE,
            include_adult,
            false,
            &[],
            &[],
            &[],
        )?;
    }
    Ok(result)
}

/// One facet list (category / tag / language) with the number of mods using it.
fn list_facet(root: &Path, include_adult: bool, facet: &str) -> AppResult<Vec<NexusCategory>> {
    let _ = root;
    let mut filter = serde_json::Map::new();
    filter.insert(
        "gameDomainName".into(),
        json!({ "value": GAME_DOMAIN, "op": "EQUALS" }),
    );
    if !include_adult {
        filter.insert(
            "adultContent".into(),
            json!({ "value": false, "op": "EQUALS" }),
        );
    }
    let mut facets = serde_json::Map::new();
    facets.insert(facet.to_string(), json!([]));
    let data = graphql_request(
        r#"
query SkyrimCategories($filter: ModsFilter, $facets: ModsFacet) {
  mods(filter: $filter, facets: $facets, count: 1) {
    facets { facet value count }
  }
}
"#,
        json!({
            "filter": Value::Object(filter),
            "facets": Value::Object(facets),
        }),
        40,
    )?;
    let facets = data
        .get("mods")
        .and_then(|mods| mods.get("facets"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut categories: Vec<NexusCategory> = facets
        .iter()
        .filter(|entry| text(entry, "facet") == facet)
        .map(|facet| NexusCategory {
            name: text(facet, "value"),
            count: num(facet, "count"),
        })
        .filter(|category| !category.name.is_empty())
        .collect();
    categories.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    Ok(categories)
}

/// Full Skyrim Special Edition category list (count is the number of mods).
pub fn list_categories(root: &Path, include_adult: bool) -> AppResult<Vec<NexusCategory>> {
    list_facet(root, include_adult, "categoryName")
}

/// Tag list, e.g. Gameplay, Textures, Translation, Chinese...
pub fn list_tags(root: &Path, include_adult: bool) -> AppResult<Vec<NexusCategory>> {
    list_facet(root, include_adult, "tag")
}

/// Language list, e.g. English, Simplified Chinese, Russian...
pub fn list_languages(root: &Path, include_adult: bool) -> AppResult<Vec<NexusCategory>> {
    list_facet(root, include_adult, "languageName")
}

/// Reads the language tags (Tag parent id 1015 = "Language") of one mod.
fn fetch_mod_languages(mod_id: &str) -> AppResult<Vec<String>> {
    let variables = json!({
        "filter": {
            "gameId": { "value": GAME_ID, "op": "EQUALS" },
            "modId": { "value": mod_id, "op": "EQUALS" }
        }
    });
    let data = graphql_request(
        r#"
query ModLanguages($filter: ModsFilter) {
  mods(filter: $filter, count: 1) {
    nodes {
      tags { name parentId }
    }
  }
}
"#,
        variables,
        30,
    )?;
    let nodes = data
        .get("mods")
        .and_then(|mods| mods.get("nodes"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut languages = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for node in &nodes {
        let Some(tags) = node.get("tags").and_then(Value::as_array) else {
            continue;
        };
        for tag in tags {
            if text(tag, "parentId") != "1015" {
                continue;
            }
            let name = text(tag, "name");
            if !name.is_empty() && seen.insert(name.clone()) {
                languages.push(name);
            }
        }
    }
    Ok(languages)
}

pub fn get_mod(root: &Path, mod_id: &str) -> AppResult<NexusModDetail> {
    let mod_id = mod_id.trim();
    if mod_id.is_empty() || !mod_id.chars().all(|c| c.is_ascii_digit()) {
        return Err(AppError::msg(crate::tr!("Mod ID 格式不正确")));
    }
    let key = nexus_key(root);
    let value = request_api(
        "GET",
        &format!("/games/{GAME_DOMAIN}/mods/{mod_id}"),
        key.as_deref(),
        None,
        40,
    )?;
    let item = unwrap_data(&value);
    let main = item.get("main_file_version").and_then(|main| {
        if main.is_null() {
            return None;
        }
        Some(NexusMainFile {
            id: text(main, "id"),
            game_scoped_id: text(main, "game_scoped_id"),
            is_primary: bool_field(main, "is_primary"),
            supports_mod_managers: bool_field(main, "supports_mod_managers"),
        })
    });
    let stats = item.get("stats").cloned().unwrap_or(Value::Null);
    let primary_image = item.get("primary_image").cloned().unwrap_or(Value::Null);
    let gallery_images = item
        .get("gallery_images")
        .and_then(Value::as_array)
        .map(|images| {
            images
                .iter()
                .filter_map(|image| {
                    let url = text(image, "url");
                    if url.is_empty() {
                        return None;
                    }
                    Some(NexusGalleryImage {
                        id: text(image, "id"),
                        url,
                        thumbnail_url: text(image, "thumbnail_url"),
                        title: text(image, "title"),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(NexusModDetail {
        id: text(item, "id"),
        game_scoped_id: text(item, "game_scoped_id"),
        name: text(item, "name"),
        author: text(item, "author"),
        version: text(item, "version"),
        description: text(item, "description"),
        category: item
            .get("category")
            .map(|category| text(category, "name"))
            .unwrap_or_default(),
        tags: item
            .get("tags")
            .and_then(Value::as_array)
            .map(|tags| tags.iter().map(|tag| text(tag, "name")).collect())
            .unwrap_or_default(),
        languages: fetch_mod_languages(mod_id).unwrap_or_default(),
        downloads: num(&stats, "downloads"),
        endorsements: num(&stats, "endorsements"),
        thumbnail_url: text(&primary_image, "thumbnail_url"),
        primary_image_url: text(&primary_image, "url"),
        gallery_images,
        adult: bool_field(item, "adult_content"),
        status: text(item, "status"),
        main_file_version: main,
        url: format!("{SITE_BASE}/{GAME_DOMAIN}/mods/{mod_id}"),
    })
}

fn version_from_json(
    item: &Value,
    mod_uid: &str,
    mod_id: &str,
    mod_name: &str,
    mod_author: &str,
    mod_version: &str,
) -> NexusFileVersion {
    let file = item.get("file").cloned().unwrap_or(Value::Null);
    let file_uid = text(&file, "id");
    let file_name = text(&file, "name");
    let category = text(item, "category");
    let version_name = text(item, "name");
    let version = text(item, "version");
    NexusFileVersion {
        mod_uid: mod_uid.to_string(),
        mod_id: mod_id.to_string(),
        mod_name: mod_name.to_string(),
        mod_author: mod_author.to_string(),
        mod_version: mod_version.to_string(),
        file_uid,
        file_name,
        version_uid: text(item, "id"),
        version_game_scoped_id: text(item, "game_scoped_id"),
        version_name,
        version,
        category,
        uploaded_at: text(item, "uploaded_at"),
        is_primary: bool_field(item, "is_primary"),
        file_active: true,
        supports_mod_managers: bool_field(item, "supports_mod_managers"),
        security_scan_status: text(item, "security_scan_status"),
        size_bytes: num(item, "size_in_bytes"),
        description: item
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        mod_url: format!("{SITE_BASE}/{GAME_DOMAIN}/mods/{mod_id}?tab=files"),
    }
}

/// Lists every version of every active file of a mod. The main/primary version
/// is sorted first, then newer uploads.
pub fn list_file_versions(
    root: &Path,
    mod_uid: &str,
    mod_id: &str,
    mod_name: &str,
    mod_author: &str,
    mod_version: &str,
    primary_version_uid: &str,
) -> AppResult<Vec<NexusFileVersion>> {
    let key = nexus_key(root);
    let key = key.as_deref();
    let files_value = request_api("GET", &format!("/mods/{mod_uid}/files"), key, None, 40)?;
    let files = unwrap_data(&files_value)
        .get("mod_files")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut versions: Vec<NexusFileVersion> = Vec::new();
    for file in &files {
        let is_active = file
            .get("is_active")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let versions_count = num(file, "versions_count");
        if versions_count == 0 {
            continue;
        }
        let file_id = text(file, "id");
        let Ok(value) = request_api(
            "GET",
            &format!("/mod-files/{file_id}/versions"),
            key,
            None,
            40,
        ) else {
            continue;
        };
        let items = unwrap_data(&value)
            .get("versions")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for item in &items {
            let mut version =
                version_from_json(item, mod_uid, mod_id, mod_name, mod_author, mod_version);
            if version.version_uid == primary_version_uid {
                version.is_primary = true;
            }
            version.file_active = is_active;
            versions.push(version);
        }
    }
    versions.sort_by(|a, b| {
        b.is_primary
            .cmp(&a.is_primary)
            .then_with(|| b.file_active.cmp(&a.file_active))
            .then_with(|| b.uploaded_at.cmp(&a.uploaded_at))
    });
    if versions.is_empty() {
        return Err(AppError::msg(crate::tr!(
            "这个 Mod 没有可用的文件版本（或 API Key 无权限读取）"
        )));
    }
    Ok(versions)
}

pub fn get_dependencies(root: &Path, version_uid: &str) -> AppResult<Vec<NexusDependencyGroup>> {
    let key = nexus_key(root);
    let value = request_api(
        "GET",
        &format!("/mod-file-versions/{version_uid}/dependencies/ranges/materialized"),
        key.as_deref(),
        None,
        45,
    )?;
    let data = unwrap_data(&value);
    let definitions = data
        .get("dependencies")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut groups = Vec::new();
    for definition in &definitions {
        let mut candidates: Vec<NexusFileVersion> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let files = definition
            .get("candidate_mod_files")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for file in &files {
            let mod_value = file.get("mod").cloned().unwrap_or(Value::Null);
            let mod_uid = text(&mod_value, "id");
            let mod_id = text(&mod_value, "game_scoped_id");
            let mod_name = text(&mod_value, "name");
            let file_uid = text(file, "id");
            let file_name = text(file, "name");
            let versions = file
                .get("candidate_versions")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            for version_item in &versions {
                let mut version =
                    version_from_json(version_item, &mod_uid, &mod_id, &mod_name, "", "");
                version.file_uid = file_uid.clone();
                version.file_name = file_name.clone();
                if version.version_uid.is_empty()
                    || !seen.insert(version.version_uid.clone())
                {
                    continue;
                }
                candidates.push(version);
            }
        }
        candidates.sort_by(|a, b| {
            b.is_primary
                .cmp(&a.is_primary)
                .then_with(|| b.uploaded_at.cmp(&a.uploaded_at))
        });
        if !candidates.is_empty() {
            groups.push(NexusDependencyGroup {
                id: text(definition, "id"),
                candidates,
            });
        }
    }
    Ok(groups)
}

fn encode_query(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Builds the Nexus file page for the selected mod file. The launcher only
/// opens this page in the browser; it no longer handles nxm links itself.
fn mod_page_url(mod_id: &str, file_id: Option<&str>) -> String {
    let mut url = format!("{SITE_BASE}/{GAME_DOMAIN}/mods/{mod_id}?tab=files");
    if let Some(file_id) = file_id.filter(|value| !value.is_empty()) {
        url.push_str(&format!("&file_id={}", encode_query(file_id)));
    }
    url
}

pub fn open_mod_page(root: &Path, mod_id: &str, file_id: Option<&str>) -> AppResult<()> {
    let _ = root;
    http::open_url(&mod_page_url(mod_id, file_id))
}

fn mod_website_url(mod_id: &str) -> String {
    format!("{SITE_BASE}/{GAME_DOMAIN}/mods/{mod_id}")
}

fn mod_translations_url(mod_id: &str) -> String {
    format!("{SITE_BASE}/{GAME_DOMAIN}/mods/{mod_id}?tab=translations")
}

pub fn open_mod_website(root: &Path, mod_id: &str) -> AppResult<()> {
    let _ = root;
    http::open_url(&mod_website_url(mod_id))
}

pub fn open_mod_translations(root: &Path, mod_id: &str) -> AppResult<()> {
    let _ = root;
    http::open_url(&mod_translations_url(mod_id))
}

fn api_key_page_url() -> String {
    format!("{SITE_BASE}/settings/api-keys")
}

/// 在浏览器打开 Nexus 的 API Keys 设置页（查看或申请个人 API Key）。
pub fn open_api_key_page(root: &Path) -> AppResult<()> {
    let _ = root;
    http::open_url(&api_key_page_url())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_search_and_mod_json() {
        let summary = json!({
            "id": "7318624284988",
            "game_scoped_id": "12604",
            "name": "SkyUI",
            "summary": "Elegant interface",
            "version": "6.12",
            "author": {"id": "1", "name": "schlangster"},
            "category": {"id": "42", "name": "User Interface"},
            "thumbnail_url": "https://example.com/a.png",
            "endorsements": 10,
            "downloads": 20,
            "unique_downloads": 15,
            "file_size_kilobytes": 2624,
            "created_at": "2017-10-01T11:55:43Z",
            "updated_at": "2026-12-06T13:45:35Z",
            "adult": false,
            "supports_vortex": true
        });
        assert_eq!(text(&summary, "name"), "SkyUI");
        assert_eq!(num(&summary, "downloads"), 20);
        assert_eq!(text(&summary["author"], "name"), "schlangster");
        let version = version_from_json(
            &json!({
                "id": "7318625124138",
                "game_scoped_id": "851754",
                "name": "SkyUI",
                "version": "6.12",
                "category": "main",
                "uploaded_at": "2026-12-06T13:45:35Z",
                "is_primary": true,
                "supports_mod_managers": true,
                "security_scan_status": "cleared",
                "size_in_bytes": 2686976,
                "file": {"id": "7318625124138", "name": "SkyUI"}
            }),
            "7318624284988",
            "12604",
            "SkyUI",
            "SkyUI Team",
            "6.12",
        );
        assert_eq!(version.version_game_scoped_id, "851754");
        assert_eq!(version.file_uid, "7318625124138");
        assert_eq!(version.size_bytes, 2686976);
        assert!(version.supports_mod_managers);
    }

    #[test]
    fn encodes_query_values() {
        assert_eq!(encode_query("a+b/c"), "a%2Bb%2Fc");
    }

    #[test]
    fn builds_mod_page_url_for_the_selected_file() {
        assert_eq!(
            mod_page_url("19080", Some("848092")),
            "https://www.nexusmods.com/skyrimspecialedition/mods/19080?tab=files&file_id=848092"
        );
        assert_eq!(
            mod_page_url("19080", None),
            "https://www.nexusmods.com/skyrimspecialedition/mods/19080?tab=files"
        );
    }

    #[test]
    fn builds_mod_website_url() {
        assert_eq!(
            mod_website_url("19080"),
            "https://www.nexusmods.com/skyrimspecialedition/mods/19080"
        );
        assert_eq!(
            mod_translations_url("19080"),
            "https://www.nexusmods.com/skyrimspecialedition/mods/19080?tab=translations"
        );
    }

    #[test]
    fn builds_api_key_page_url() {
        assert_eq!(
            api_key_page_url(),
            "https://www.nexusmods.com/settings/api-keys"
        );
    }

    #[test]
    fn retries_only_transient_server_errors() {
        assert!(transient_status(500));
        assert!(transient_status(502));
        assert!(transient_status(503));
        assert!(transient_status(504));
        assert!(!transient_status(429));
        assert!(!transient_status(404));
        assert!(!transient_status(200));
    }

    #[test]
    fn reports_server_errors_as_temporary() {
        let message = api_error(500, &json!({})).to_string();
        assert!(message.contains("HTTP 500"));
        assert!(message.contains("稍后重试"));
    }

    #[test]
    fn retries_transient_server_errors_up_to_three_attempts() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&hits);
        std::thread::spawn(move || {
            for _ in 0..3 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                let _ = stream.write_all(
                    b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 4\r\nConnection: close\r\n\r\noops",
                );
                counter.fetch_add(1, Ordering::SeqCst);
            }
        });
        let url = format!("http://{addr}/test");
        let response = nexus_request("GET", &url, &[], None, 5).unwrap();
        assert_eq!(response.status, 500);
        assert_eq!(hits.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn maps_graphql_mod_summary() {
        let node = json!({
            "id": "7318624284988",
            "modId": 12604,
            "name": "SkyUI",
            "summary": "Elegant interface",
            "version": "6.12",
            "author": "SkyUI Team",
            "category": "User Interface",
            "thumbnailUrl": "https://example.com/a.png",
            "endorsements": 512764,
            "downloads": 27128669,
            "fileSize": 2624,
            "createdAt": "2017-10-01T11:55:43Z",
            "updatedAt": "2026-12-06T13:45:35Z",
            "adultContent": false,
            "supportsVortex": true
        });
        let summary = graphql_mod_summary(&node);
        assert_eq!(summary.id, "7318624284988");
        assert_eq!(summary.game_scoped_id, "12604");
        assert_eq!(summary.name, "SkyUI");
        assert_eq!(summary.category, "User Interface");
        assert_eq!(summary.downloads, 27128669);
        assert_eq!(summary.file_size_kb, 2624);
        assert!(summary.supports_mod_managers);
    }

    #[test]
    fn builds_multi_value_facet_filters() {
        let categories = vec!["Textures".to_string(), "Armour".to_string()];
        let tags = vec!["Chinese".to_string()];
        let languages = vec!["English".to_string(), "Simplified Chinese".to_string()];
        let filter = build_mods_filter("", false, false, &categories, &tags, &languages);
        assert_eq!(
            filter
                .get("gameDomainName")
                .and_then(|value| value.get("value"))
                .and_then(Value::as_str),
            Some(GAME_DOMAIN)
        );
        let groups = filter
            .get("filter")
            .and_then(Value::as_array)
            .expect("three facet groups");
        assert_eq!(groups.len(), 3);
        assert_eq!(groups[0].get("op").and_then(Value::as_str), Some("OR"));
        assert_eq!(
            groups[0]
                .get("filter")
                .and_then(Value::as_array)
                .map(Vec::len),
            Some(2)
        );
        assert_eq!(
            groups[2]
                .get("filter")
                .and_then(Value::as_array)
                .map(Vec::len),
            Some(2)
        );
        let plain = build_mods_filter("", true, false, &[], &[], &[]);
        assert!(plain.get("filter").is_none());
        assert!(plain.get("adultContent").is_none());
    }
}
