use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::{AppError, AppResult};
use crate::http;
use crate::model::{ModBrowserConfig, SaveBackupSettings};
use crate::nexus::{NexusModDetail, NexusModSummary};
use crate::secrets;
use crate::store::Store;
use crate::util::{new_id, now_ms, read_json, write_json};

const CONFIG_FILE: &str = "ai.json";
const SYSTEM_PROMPT: &str = "你是「花际启动器」内置的 AI 助手，服务于《上古卷轴5：天际特别版》的 Mod 管理与启动器使用。你可以调用工具读取启动器的真实数据（实例、Mod、存档、统计、存储占用、错误日志、Mod 浏览设置），并在用户明确要求时修改启动器配置（实例名称与主题色、存档备份设置、Mod 启用状态与顺序、Mod 浏览与翻译设置）。回答默认使用简体中文，也可跟随用户使用的语言。涉及实例、Mod、存档或统计数据时必须先调用工具，不要编造。执行修改前先用一句话说明将要做什么；不要执行破坏性操作。工具返回错误时向用户解释原因并给出可行建议。回答应简洁、具体、可操作。";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct AiConfig {
    #[serde(default)]
    providers: Vec<AiProvider>,
    #[serde(default)]
    active_model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct AiProvider {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    base_url: String,
    #[serde(default)]
    models: Vec<AiModelInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AiModelInfo {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub context_length: Option<u64>,
    #[serde(default)]
    pub max_output: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiProviderView {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub has_key: bool,
    pub key_hint: Option<String>,
    pub models: Vec<AiModelInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiSettingsView {
    pub providers: Vec<AiProviderView>,
    pub active_model: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiProviderInput {
    pub id: Option<String>,
    pub name: String,
    pub base_url: String,
    /// None = keep the existing key, Some("") = clear, Some(value) = replace.
    pub api_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiChatMessage {
    pub id: String,
    pub role: String,
    pub content: String,
    pub created_at: i64,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub tool_summary: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiConversation {
    pub id: String,
    pub title: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub model: String,
    #[serde(default)]
    pub messages: Vec<AiChatMessage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiConversationSummary {
    pub id: String,
    pub title: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub model: String,
    pub message_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiChatResult {
    pub conversation: AiConversation,
    pub reply: String,
    pub tool_calls: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiRecommendedMod {
    #[serde(rename = "mod")]
    pub summary: NexusModSummary,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiRecommendationResult {
    pub profile: String,
    pub summary: String,
    pub request: String,
    pub model: String,
    pub items: Vec<AiRecommendedMod>,
}

fn config_path(root: &Path) -> PathBuf {
    root.join(CONFIG_FILE)
}

fn load_config(root: &Path) -> AiConfig {
    let path = config_path(root);
    if !path.is_file() {
        return AiConfig::default();
    }
    read_json::<AiConfig>(&path).unwrap_or_default()
}

fn save_config(root: &Path, config: &AiConfig) -> AppResult<()> {
    write_json(&config_path(root), config)
}

fn key_name(provider_id: &str) -> String {
    format!("ai_key_{provider_id}")
}

fn provider_key(root: &Path, provider_id: &str) -> Option<String> {
    secrets::get_secret(root, &key_name(provider_id))
}

fn normalize_base_url(input: &str) -> AppResult<String> {
    let value = input.trim().trim_end_matches('/').to_string();
    let lower = value.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) || value.contains(char::is_whitespace) {
        return Err(AppError::msg(crate::tr!(
            "供应商接口地址需要以 http:// 或 https:// 开头"
        )));
    }
    if value.len() > 500 {
        return Err(AppError::msg(crate::tr!("供应商接口地址过长")));
    }
    Ok(value)
}

pub fn settings_view(root: &Path) -> AiSettingsView {
    let config = load_config(root);
    let providers = config
        .providers
        .iter()
        .map(|provider| AiProviderView {
            id: provider.id.clone(),
            name: provider.name.clone(),
            base_url: provider.base_url.clone(),
            has_key: provider_key(root, &provider.id).is_some(),
            key_hint: secrets::mask_secret(root, &key_name(&provider.id)),
            models: provider.models.clone(),
        })
        .collect();
    AiSettingsView {
        providers,
        active_model: config.active_model,
    }
}

fn find_model<'a>(config: &'a AiConfig, reference: &str) -> AppResult<(&'a AiProvider, &'a AiModelInfo)> {
    let (provider_id, model_id) = reference
        .split_once("::")
        .ok_or_else(|| AppError::msg(crate::tr!("AI 模型引用格式不正确")))?;
    let provider = config
        .providers
        .iter()
        .find(|provider| provider.id == provider_id)
        .ok_or_else(|| AppError::msg(crate::tr!("AI 供应商不存在，可能已被删除")))?;
    let model = provider
        .models
        .iter()
        .find(|model| model.id == model_id)
        .ok_or_else(|| AppError::msg(crate::tr!("AI 模型不在当前供应商的列表中")))?;
    Ok((provider, model))
}

fn model_reference(provider_id: &str, model_id: &str) -> String {
    format!("{provider_id}::{model_id}")
}

pub fn save_provider(root: &Path, input: AiProviderInput) -> AppResult<AiSettingsView> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(AppError::msg(crate::tr!("请填写供应商名称")));
    }
    if name.chars().count() > 60 {
        return Err(AppError::msg(crate::tr!("供应商名称不能超过 60 个字符")));
    }
    let base_url = normalize_base_url(&input.base_url)?;
    let mut config = load_config(root);
    let existing = input
        .id
        .as_deref()
        .and_then(|id| config.providers.iter().position(|provider| provider.id == id));
    let provider_id = match existing {
        Some(index) => {
            let provider = &mut config.providers[index];
            provider.name = name.to_string();
            provider.base_url = base_url;
            provider.id.clone()
        }
        None => {
            let id = new_id("p");
            config.providers.push(AiProvider {
                id: id.clone(),
                name: name.to_string(),
                base_url,
                models: Vec::new(),
            });
            id
        }
    };
    if let Some(value) = input.api_key.as_deref() {
        let trimmed = value.trim();
        secrets::set_secret(
            root,
            &key_name(&provider_id),
            if trimmed.is_empty() { None } else { Some(trimmed) },
        )?;
    }
    save_config(root, &config)?;
    Ok(settings_view(root))
}

pub fn delete_provider(root: &Path, provider_id: &str) -> AppResult<AiSettingsView> {
    let mut config = load_config(root);
    let before = config.providers.len();
    config.providers.retain(|provider| provider.id != provider_id);
    if config.providers.len() == before {
        return Err(AppError::msg(crate::tr!("AI 供应商不存在，可能已被删除")));
    }
    if let Some(active) = config.active_model.clone() {
        if active.starts_with(&format!("{provider_id}::")) {
            config.active_model = None;
        }
    }
    let _ = secrets::set_secret(root, &key_name(provider_id), None);
    save_config(root, &config)?;
    Ok(settings_view(root))
}

fn num_field(value: &Value, keys: &[&str]) -> Option<u64> {
    for key in keys {
        if let Some(number) = value.get(*key) {
            if let Some(value) = number.as_u64() {
                return Some(value);
            }
            if let Some(value) = number.as_f64() {
                if value.is_finite() && value > 0.0 {
                    return Some(value.round() as u64);
                }
            }
        }
    }
    None
}

fn model_info_from_value(item: &Value) -> Option<AiModelInfo> {
    let id = ["id", "model", "name"]
        .iter()
        .find_map(|key| item.get(*key).and_then(Value::as_str))
        .map(str::trim)
        .filter(|id| !id.is_empty())?
        .to_string();
    let name = ["display_name", "name", "id"]
        .iter()
        .find_map(|key| item.get(*key).and_then(Value::as_str))
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(&id)
        .to_string();
    let top_provider = item.get("top_provider").unwrap_or(&Value::Null);
    let context_length = num_field(
        item,
        &[
            "context_length",
            "context_window",
            "max_input_tokens",
            "max_context_length",
            "context_size",
        ],
    )
    .or_else(|| num_field(top_provider, &["context_length", "max_input_tokens"]));
    let max_output = num_field(
        item,
        &["max_output_tokens", "max_completion_tokens", "max_tokens"],
    )
    .or_else(|| num_field(top_provider, &["max_completion_tokens", "max_output_tokens"]));
    Some(AiModelInfo {
        id,
        name,
        context_length,
        max_output,
    })
}

fn parse_models_response(value: &Value) -> Vec<AiModelInfo> {
    let items = value
        .get("data")
        .and_then(Value::as_array)
        .or_else(|| value.as_array());
    let mut seen: BTreeMap<String, AiModelInfo> = BTreeMap::new();
    if let Some(items) = items {
        for item in items {
            if let Some(info) = model_info_from_value(item) {
                seen.entry(info.id.clone()).or_insert(info);
            }
        }
    }
    seen.into_values().collect()
}

pub fn fetch_models(root: &Path, provider_id: &str) -> AppResult<Vec<AiModelInfo>> {
    let config = load_config(root);
    let provider = config
        .providers
        .iter()
        .find(|provider| provider.id == provider_id)
        .ok_or_else(|| AppError::msg(crate::tr!("AI 供应商不存在，可能已被删除")))?;
    let url = format!("{}/models", provider.base_url.trim_end_matches('/'));
    let mut headers: Vec<(String, String)> = vec![("Accept".into(), "application/json".into())];
    if let Some(key) = provider_key(root, provider_id) {
        headers.push(("Authorization".into(), format!("Bearer {key}")));
    }
    let response = http::request("GET", &url, &headers, None, 40)?;
    let text = response.text();
    if !(200..300).contains(&response.status) {
        return Err(AppError::msg(crate::tr!(
            "AI 请求失败（{}）：{}",
            response.status,
            error_excerpt(&text)
        )));
    }
    let value: Value = serde_json::from_str(&text).map_err(|_| {
        AppError::msg(crate::tr!("AI 响应格式异常：{}", error_excerpt(&text)))
    })?;
    let models = parse_models_response(&value);
    if models.is_empty() {
        return Err(AppError::msg(crate::tr!("供应商没有返回任何模型")));
    }
    Ok(models)
}

pub fn save_models(
    root: &Path,
    provider_id: &str,
    models: Vec<AiModelInfo>,
) -> AppResult<AiSettingsView> {
    let mut config = load_config(root);
    let Some(provider) = config
        .providers
        .iter_mut()
        .find(|provider| provider.id == provider_id)
    else {
        return Err(AppError::msg(crate::tr!("AI 供应商不存在，可能已被删除")));
    };
    let mut seen: BTreeMap<String, AiModelInfo> = BTreeMap::new();
    for model in models {
        let id = model.id.trim();
        if id.is_empty() {
            return Err(AppError::msg(crate::tr!("请填写模型 ID")));
        }
        if id.len() > 300 {
            return Err(AppError::msg(crate::tr!("模型 ID 过长")));
        }
        let name = if model.name.trim().is_empty() {
            id.to_string()
        } else {
            model.name.trim().to_string()
        };
        seen.insert(
            id.to_string(),
            AiModelInfo {
                id: id.to_string(),
                name,
                context_length: model.context_length.filter(|value| *value > 0),
                max_output: model.max_output.filter(|value| *value > 0),
            },
        );
    }
    provider.models = seen.into_values().collect();
    let valid_active = config
        .active_model
        .as_deref()
        .map(|reference| find_model(&config, reference).is_ok())
        .unwrap_or(false);
    if !valid_active {
        config.active_model = None;
    }
    save_config(root, &config)?;
    Ok(settings_view(root))
}

pub fn set_active_model(root: &Path, reference: Option<String>) -> AppResult<AiSettingsView> {
    let mut config = load_config(root);
    match reference.as_deref().map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) => {
            find_model(&config, value)?;
            config.active_model = Some(value.to_string());
        }
        None => config.active_model = None,
    }
    save_config(root, &config)?;
    Ok(settings_view(root))
}

/// Verifies that a `providerId::modelId` reference exists in the saved config.
pub fn ensure_model(root: &Path, reference: &str) -> AppResult<()> {
    let config = load_config(root);
    find_model(&config, reference.trim()).map(|_| ())
}

/// Uses the explicitly requested model, or falls back to the saved active one.
pub fn resolve_model(root: &Path, requested: Option<&str>) -> AppResult<String> {
    if let Some(value) = requested.map(str::trim).filter(|value| !value.is_empty()) {
        return Ok(value.to_string());
    }
    let config = load_config(root);
    match config.active_model.as_deref().map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) => Ok(value.to_string()),
        None => Err(AppError::msg(crate::tr!("请先选择 AI 模型"))),
    }
}

fn error_excerpt(body: &str) -> String {
    if let Ok(value) = serde_json::from_str::<Value>(body) {
        let message = value
            .get("error")
            .and_then(|error| {
                error
                    .get("message")
                    .and_then(Value::as_str)
                    .or_else(|| error.as_str())
            })
            .or_else(|| value.get("message").and_then(Value::as_str));
        if let Some(message) = message {
            return truncate_chars(message.trim(), 400);
        }
    }
    truncate_chars(body.trim(), 400)
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let mut value: String = text.chars().take(max).collect();
        value.push('…');
        value
    }
}

fn tail_chars(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max {
        text.to_string()
    } else {
        let skip = count - max;
        text.chars().skip(skip).collect()
    }
}

fn chat_completion(
    root: &Path,
    reference: &str,
    messages: &[Value],
    tools: Option<&[Value]>,
    temperature: Option<f64>,
) -> AppResult<Value> {
    let config = load_config(root);
    let (provider, model) = find_model(&config, reference)?;
    let url = format!("{}/chat/completions", provider.base_url.trim_end_matches('/'));
    let mut body = json!({
        "model": model.id,
        "messages": messages,
        "stream": false,
    });
    if let Some(tools) = tools {
        if !tools.is_empty() {
            body["tools"] = json!(tools);
            body["tool_choice"] = json!("auto");
        }
    }
    if let Some(temperature) = temperature {
        body["temperature"] = json!(temperature);
    }
    let mut headers: Vec<(String, String)> = vec![("Content-Type".into(), "application/json".into())];
    if let Some(key) = provider_key(root, &provider.id) {
        headers.push(("Authorization".into(), format!("Bearer {key}")));
    }
    let payload = serde_json::to_vec(&body)?;
    let response = http::request("POST", &url, &headers, Some(&payload), 180)?;
    let text = response.text();
    if !(200..300).contains(&response.status) {
        return Err(AppError::msg(crate::tr!(
            "AI 请求失败（{}）：{}",
            response.status,
            error_excerpt(&text)
        )));
    }
    let value: Value = serde_json::from_str(&text).map_err(|_| {
        AppError::msg(crate::tr!("AI 响应格式异常：{}", error_excerpt(&text)))
    })?;
    let message = value
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|choices| choices.first())
        .and_then(|choice| choice.get("message"))
        .cloned();
    if let Some(message) = message {
        if message.get("content").is_some() || message.get("tool_calls").is_some() {
            return Ok(message);
        }
    }
    Err(AppError::msg(crate::tr!(
        "AI 响应格式异常：{}",
        error_excerpt(&text)
    )))
}

fn extract_text(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|part| {
                part.get("text")
                    .and_then(Value::as_str)
                    .or_else(|| part.as_str())
            })
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    }
}

struct ParsedToolCall {
    id: String,
    name: String,
    arguments: String,
}

fn parse_tool_calls(message: &Value) -> Vec<ParsedToolCall> {
    let mut calls = Vec::new();
    if let Some(items) = message.get("tool_calls").and_then(Value::as_array) {
        for (index, item) in items.iter().enumerate() {
            let function = item.get("function").cloned().unwrap_or(Value::Null);
            let name = function.get("name").and_then(Value::as_str).unwrap_or("").to_string();
            if name.is_empty() {
                continue;
            }
            let arguments = match function.get("arguments") {
                Some(Value::String(text)) => text.clone(),
                Some(other) => other.to_string(),
                None => "{}".to_string(),
            };
            calls.push(ParsedToolCall {
                id: item
                    .get("id")
                    .and_then(Value::as_str)
                    .filter(|id| !id.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("call_{index}")),
                name,
                arguments,
            });
        }
    }
    calls
}

fn arg_str(args: &Value, key: &str) -> Option<String> {
    match args.get(key) {
        Some(Value::String(text)) => Some(text.clone()),
        Some(Value::Number(number)) => Some(number.to_string()),
        _ => None,
    }
}

fn required_str(args: &Value, key: &str) -> AppResult<String> {
    arg_str(args, key)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| AppError::msg(crate::tr!("缺少参数：{}", key)))
}

fn arg_bool(args: &Value, key: &str) -> Option<bool> {
    args.get(key).and_then(Value::as_bool)
}

fn truncate_json_strings(value: &mut Value, max: usize) {
    match value {
        Value::String(text) => {
            if text.chars().count() > max {
                *text = truncate_chars(text, max);
            }
        }
        Value::Array(items) => {
            for item in items {
                truncate_json_strings(item, max);
            }
        }
        Value::Object(map) => {
            for item in map.values_mut() {
                truncate_json_strings(item, max);
            }
        }
        _ => {}
    }
}

fn tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "type": "function",
            "function": {
                "name": "get_launcher_overview",
                "description": "读取启动器概览：游戏本体、所有实例摘要、运行状态与版本。",
                "parameters": { "type": "object", "properties": {}, "additionalProperties": false }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "get_instance_detail",
                "description": "读取一个实例的详情：Mod 列表与启用状态、插件加载顺序、缺失前置、存档、存档备份设置。",
                "parameters": {
                    "type": "object",
                    "properties": { "instanceId": { "type": "string", "description": "实例 ID，来自 get_launcher_overview" } },
                    "required": ["instanceId"],
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "get_play_stats",
                "description": "读取每日游玩时长与各实例的总时长。",
                "parameters": { "type": "object", "properties": {}, "additionalProperties": false }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "get_storage_usage",
                "description": "读取数据目录、各实例与 Mod 的磁盘占用。",
                "parameters": { "type": "object", "properties": {}, "additionalProperties": false }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "get_error_center",
                "description": "读取实例错误中心：兼容性预检、诊断发现与日志摘要。",
                "parameters": {
                    "type": "object",
                    "properties": { "instanceId": { "type": "string" } },
                    "required": ["instanceId"],
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "read_latest_log",
                "description": "读取实例最近一次启动日志的末尾内容，用于排查启动失败。",
                "parameters": {
                    "type": "object",
                    "properties": { "instanceId": { "type": "string" } },
                    "required": ["instanceId"],
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "get_mod_browser_settings",
                "description": "读取 Mod 浏览设置：翻译开关、翻译引擎、目标语言、AI 翻译模型、自动翻译等。",
                "parameters": { "type": "object", "properties": {}, "additionalProperties": false }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "search_nexus_mods",
                "description": "在 Nexus Mods 搜索 Skyrim Special Edition Mod，返回真实 Mod 列表。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "query": { "type": "string", "description": "搜索关键词" },
                        "limit": { "type": "integer", "description": "返回数量，1-12，默认 8" },
                        "sort": { "type": "string", "enum": ["endorsements", "downloads", "updated", "new"], "description": "排序，默认 endorsements" }
                    },
                    "required": ["query"],
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "get_nexus_mod",
                "description": "读取一个 Nexus Mod 的详情（简介、标签、下载与点赞数）。modId 使用搜索结果里的 gameScopedId。",
                "parameters": {
                    "type": "object",
                    "properties": { "modId": { "type": "string" } },
                    "required": ["modId"],
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "update_instance",
                "description": "修改实例的名称、主题色（gold/frost/ember/moss/violet/rose）或存档备份设置。只传需要修改的字段。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "instanceId": { "type": "string" },
                        "name": { "type": "string" },
                        "accent": { "type": "string" },
                        "saveBackup": {
                            "type": "object",
                            "properties": {
                                "autoEnabled": { "type": "boolean" },
                                "beforeLaunch": { "type": "boolean" },
                                "duringGame": { "type": "boolean" },
                                "onExit": { "type": "boolean" },
                                "intervalMinutes": { "type": "integer" },
                                "keepAuto": { "type": "integer" }
                            },
                            "additionalProperties": false
                        }
                    },
                    "required": ["instanceId"],
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "set_mod_enabled",
                "description": "启用或停用一个实例里的 Mod。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "instanceId": { "type": "string" },
                        "modId": { "type": "string", "description": "Mod ID（m_ 开头），不是 Mod 名称" },
                        "enabled": { "type": "boolean" }
                    },
                    "required": ["instanceId", "modId", "enabled"],
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "reorder_mods",
                "description": "把实例的 Mod 调整为用户指定的优先级顺序（从高到低）；必须包含当前全部 Mod ID。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "instanceId": { "type": "string" },
                        "modIds": { "type": "array", "items": { "type": "string" } }
                    },
                    "required": ["instanceId", "modIds"],
                    "additionalProperties": false
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "update_mod_browser_settings",
                "description": "修改 Mod 浏览设置：翻译开关、翻译引擎（microsoft/deepl/ai）、目标语言（app/zh-Hans/en-US/ja/ko）、AI 翻译模型（模型引用）、自动翻译列表/详情、下载后自动启用。只传需要修改的字段。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "translationEnabled": { "type": "boolean" },
                        "translationEngine": { "type": "string", "enum": ["microsoft", "deepl", "ai"] },
                        "translationTarget": { "type": "string", "enum": ["app", "zh-Hans", "en-US", "ja", "ko"] },
                        "translationModel": { "type": "string", "description": "供应商ID::模型ID 形式的模型引用，空字符串表示清除" },
                        "autoTranslateList": { "type": "boolean" },
                        "autoTranslateDetail": { "type": "boolean" },
                        "autoEnable": { "type": "boolean" }
                    },
                    "additionalProperties": false
                }
            }
        }),
    ]
}

fn recommendation_tools() -> Vec<Value> {
    tool_definitions()
        .into_iter()
        .filter(|tool| {
            matches!(
                tool.pointer("/function/name").and_then(Value::as_str),
                Some("get_launcher_overview")
                    | Some("get_instance_detail")
                    | Some("search_nexus_mods")
                    | Some("get_nexus_mod")
            )
        })
        .collect()
}

struct ToolContext<'a> {
    root: &'a Path,
    store: Store,
    found: &'a mut BTreeMap<String, NexusModSummary>,
}

impl<'a> ToolContext<'a> {
    fn new(root: &'a Path, found: &'a mut BTreeMap<String, NexusModSummary>) -> Self {
        Self {
            root,
            store: Store::new(root.to_path_buf()),
            found,
        }
    }

    fn execute(&mut self, name: &str, args: &Value) -> String {
        match self.run(name, args) {
            Ok(value) => value.to_string(),
            Err(error) => json!({ "error": error.to_string() }).to_string(),
        }
    }

    fn remember(&mut self, summary: NexusModSummary) {
        self.found.insert(summary.game_scoped_id.clone(), summary.clone());
        self.found.insert(summary.id.clone(), summary);
    }

    fn run(&mut self, name: &str, args: &Value) -> AppResult<Value> {
        match name {
            "get_launcher_overview" => {
                let dashboard = self.store.dashboard()?;
                let mut value = serde_json::to_value(&dashboard)?;
                let runtime = crate::runtime::status();
                value["running"] = serde_json::to_value(runtime.running)?;
                Ok(value)
            }
            "get_instance_detail" => {
                let id = required_str(args, "instanceId")?;
                let detail = self.store.instance_detail(&id)?;
                let mods: Vec<Value> = detail
                    .mods
                    .iter()
                    .map(|entry| {
                        json!({
                            "id": entry.id,
                            "name": entry.name,
                            "enabled": entry.enabled,
                            "plugins": entry.plugins,
                            "sizeBytes": entry.size_bytes,
                            "nexusModId": entry.nexus_mod_id,
                        })
                    })
                    .collect();
                let saves: Vec<Value> = serde_json::to_value(&detail.saves)?
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .take(25)
                    .collect();
                Ok(json!({
                    "summary": detail.summary,
                    "mods": mods,
                    "activePlugins": detail.active_plugins,
                    "missingMasters": detail.missing_masters,
                    "saves": saves,
                    "saveBackup": detail.save_backup,
                    "autoSnapshotKeep": detail.auto_snapshot_keep,
                    "skseSource": detail.skse_source,
                    "skseModName": detail.skse_mod_name,
                }))
            }
            "get_play_stats" => {
                let stats = self.store.play_stats()?;
                let days: Vec<Value> = stats
                    .days
                    .iter()
                    .map(|day| {
                        json!({
                            "date": day.date,
                            "durationMs": day.duration_ms,
                            "sessionCount": day.session_count,
                        })
                    })
                    .collect();
                let instances: Vec<Value> = stats
                    .instances
                    .iter()
                    .map(|item| {
                        let recent: Vec<Value> = item
                            .days
                            .iter()
                            .rev()
                            .take(30)
                            .rev()
                            .map(|day| json!({"date": day.date, "durationMs": day.duration_ms, "sessionCount": day.session_count}))
                            .collect();
                        json!({
                            "instanceId": item.instance_id,
                            "name": item.name,
                            "totalMs": item.total_ms,
                            "recentDays": recent,
                        })
                    })
                    .collect();
                Ok(json!({ "days": days, "instances": instances }))
            }
            "get_storage_usage" => Ok(serde_json::to_value(crate::storage::usage(&self.store))?),
            "get_error_center" => {
                let id = required_str(args, "instanceId")?;
                let report = crate::diagnostics::error_center(&self.store, &id)?;
                let mut value = serde_json::to_value(report)?;
                truncate_json_strings(&mut value, 6000);
                Ok(value)
            }
            "read_latest_log" => {
                let id = required_str(args, "instanceId")?;
                let dir = self.store.instance_dir(&id)?;
                let log = crate::launch::read_latest_log(&dir).unwrap_or_default();
                Ok(json!({ "instanceId": id, "log": tail_chars(&log, 16000) }))
            }
            "get_mod_browser_settings" => Ok(serde_json::to_value(self.store.mod_browser_config()?)?),
            "search_nexus_mods" => {
                let query = required_str(args, "query")?;
                let limit = args
                    .get("limit")
                    .and_then(Value::as_u64)
                    .unwrap_or(8)
                    .clamp(1, 12) as u32;
                let sort = arg_str(args, "sort").unwrap_or_else(|| "endorsements".to_string());
                let sort = match sort.as_str() {
                    "downloads" | "updated" | "new" | "endorsements" => sort,
                    _ => "endorsements".to_string(),
                };
                let result = crate::nexus::search_mods(
                    self.root,
                    &query,
                    &sort,
                    1,
                    limit,
                    false,
                    false,
                    &[],
                    &[],
                    &[],
                )?;
                let mods: Vec<Value> = result
                    .mods
                    .iter()
                    .map(|item| {
                        self.found.insert(item.game_scoped_id.clone(), item.clone());
                        self.found.insert(item.id.clone(), item.clone());
                        json!({
                            "gameScopedId": item.game_scoped_id,
                            "id": item.id,
                            "name": item.name,
                            "summary": truncate_chars(&item.summary, 240),
                            "author": item.author,
                            "version": item.version,
                            "category": item.category,
                            "endorsements": item.endorsements,
                            "downloads": item.downloads,
                            "adult": item.adult,
                        })
                    })
                    .collect();
                Ok(json!({ "query": query, "total": result.total, "mods": mods }))
            }
            "get_nexus_mod" => {
                let mod_id = required_str(args, "modId")?;
                let detail = crate::nexus::get_mod(self.root, &mod_id)?;
                let summary = summary_from_detail(&detail);
                self.remember(summary);
                Ok(json!({
                    "gameScopedId": detail.game_scoped_id,
                    "id": detail.id,
                    "name": detail.name,
                    "author": detail.author,
                    "version": detail.version,
                    "category": detail.category,
                    "tags": detail.tags,
                    "endorsements": detail.endorsements,
                    "downloads": detail.downloads,
                    "adult": detail.adult,
                    "description": truncate_chars(&detail.description, 1800),
                }))
            }
            "update_instance" => {
                let id = required_str(args, "instanceId")?;
                let name = arg_str(args, "name");
                let accent = arg_str(args, "accent");
                if name.is_none() && accent.is_none() && args.get("saveBackup").is_none() {
                    return Err(AppError::msg(crate::tr!("没有需要修改的字段")));
                }
                if let Some(name) = name {
                    self.store.update_instance(&id, Some(name), None)?;
                }
                if let Some(accent) = accent {
                    self.store.update_instance(&id, None, Some(accent))?;
                }
                if let Some(patch_value) = args.get("saveBackup").filter(|value| !value.is_null()) {
                    #[derive(Deserialize, Default)]
                    #[serde(rename_all = "camelCase")]
                    struct SaveBackupPatch {
                        auto_enabled: Option<bool>,
                        before_launch: Option<bool>,
                        during_game: Option<bool>,
                        on_exit: Option<bool>,
                        interval_minutes: Option<u32>,
                        keep_auto: Option<u32>,
                    }
                    let patch: SaveBackupPatch = serde_json::from_value(patch_value.clone())
                        .map_err(|error| AppError::msg(crate::tr!("参数格式不正确：{}", error)))?;
                    let mut settings: SaveBackupSettings = self.store.load_meta(&id)?.save_backup;
                    if let Some(value) = patch.auto_enabled {
                        settings.auto_enabled = value;
                    }
                    if let Some(value) = patch.before_launch {
                        settings.before_launch = value;
                    }
                    if let Some(value) = patch.during_game {
                        settings.during_game = value;
                    }
                    if let Some(value) = patch.on_exit {
                        settings.on_exit = value;
                    }
                    if let Some(value) = patch.interval_minutes {
                        settings.interval_minutes = value;
                    }
                    if let Some(value) = patch.keep_auto {
                        settings.keep_auto = value;
                    }
                    self.store.update_save_backup_settings(&id, settings)?;
                }
                let detail = self.store.instance_detail(&id)?;
                Ok(json!({"summary": detail.summary, "saveBackup": detail.save_backup}))
            }
            "set_mod_enabled" => {
                let id = required_str(args, "instanceId")?;
                let mod_id = required_str(args, "modId")?;
                let enabled = arg_bool(args, "enabled")
                    .ok_or_else(|| AppError::msg(crate::tr!("缺少参数：{}", "enabled")))?;
                let detail = self.store.set_mod_enabled(&id, &mod_id, enabled)?;
                let entry = detail.mods.iter().find(|entry| entry.id == mod_id);
                Ok(json!({
                    "instanceId": id,
                    "modId": mod_id,
                    "name": entry.map(|entry| entry.name.clone()),
                    "enabled": enabled,
                }))
            }
            "reorder_mods" => {
                let id = required_str(args, "instanceId")?;
                let ids: Vec<String> = args
                    .get("modIds")
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(|item| item.as_str().map(str::to_string))
                            .collect()
                    })
                    .ok_or_else(|| AppError::msg(crate::tr!("缺少参数：{}", "modIds")))?;
                let detail = self.store.reorder_mods(&id, ids)?;
                Ok(json!({
                    "instanceId": id,
                    "mods": detail.mods.iter().map(|entry| json!({"id": entry.id, "name": entry.name})).collect::<Vec<_>>(),
                }))
            }
            "update_mod_browser_settings" => {
                let mut config: ModBrowserConfig = self.store.mod_browser_config()?;
                if let Some(value) = arg_bool(args, "translationEnabled") {
                    config.translation_enabled = value;
                }
                if let Some(value) = arg_bool(args, "autoTranslateList") {
                    config.auto_translate_list = value;
                }
                if let Some(value) = arg_bool(args, "autoTranslateDetail") {
                    config.auto_translate_detail = value;
                }
                if let Some(value) = arg_bool(args, "autoEnable") {
                    config.auto_enable = value;
                }
                if let Some(value) = arg_str(args, "translationEngine") {
                    let engine = value.trim().to_ascii_lowercase();
                    if !matches!(engine.as_str(), "microsoft" | "deepl" | "ai") {
                        return Err(AppError::msg(crate::tr!("不支持的翻译引擎：{}", engine)));
                    }
                    config.translation_engine = engine;
                }
                if let Some(value) = arg_str(args, "translationTarget") {
                    match value.trim() {
                        "app" => config.translation_target = "app".to_string(),
                        "zh-Hans" => config.translation_target = "zh-Hans".to_string(),
                        "en-US" => config.translation_target = "en-US".to_string(),
                        "ja" => config.translation_target = "ja".to_string(),
                        "ko" => config.translation_target = "ko".to_string(),
                        other => return Err(AppError::msg(crate::tr!("不支持的翻译目标语言：{}", other))),
                    }
                }
                if args.get("translationModel").is_some() {
                    match arg_str(args, "translationModel") {
                        Some(reference) if !reference.trim().is_empty() => {
                            let ai_config = load_config(self.root);
                            find_model(&ai_config, reference.trim())?;
                            config.translation_model = Some(reference.trim().to_string());
                        }
                        _ => config.translation_model = None,
                    }
                }
                let saved = self.store.save_mod_browser_config(config)?;
                Ok(serde_json::to_value(saved)?)
            }
            other => Err(AppError::msg(crate::tr!("未知的 AI 工具：{}", other))),
        }
    }
}

fn describe_tool(name: &str, _args: &Value) -> String {
    match name {
        "get_launcher_overview" => crate::tr!("读取启动器概览"),
        "get_instance_detail" => crate::tr!("读取实例详情"),
        "get_play_stats" => crate::tr!("读取游玩统计"),
        "get_storage_usage" => crate::tr!("读取存储占用"),
        "get_error_center" => crate::tr!("读取错误中心"),
        "read_latest_log" => crate::tr!("读取最近启动日志"),
        "get_mod_browser_settings" => crate::tr!("读取 Mod 浏览设置"),
        "search_nexus_mods" => crate::tr!("搜索 Nexus Mod"),
        "get_nexus_mod" => crate::tr!("读取 Nexus Mod 详情"),
        "update_instance" => crate::tr!("修改实例设置"),
        "set_mod_enabled" => crate::tr!("修改 Mod 启用状态"),
        "reorder_mods" => crate::tr!("调整 Mod 顺序"),
        "update_mod_browser_settings" => crate::tr!("修改 Mod 浏览设置"),
        other => other.to_string(),
    }
}

fn run_tool_loop(
    root: &Path,
    reference: &str,
    mut working: Vec<Value>,
    tools: &[Value],
    found: &mut BTreeMap<String, NexusModSummary>,
) -> AppResult<(String, Vec<String>)> {
    let mut summaries = Vec::new();
    for _ in 0..8 {
        let message = chat_completion(root, reference, &working, Some(tools), None)?;
        let content = extract_text(message.get("content").unwrap_or(&Value::Null));
        let calls = parse_tool_calls(&message);
        if calls.is_empty() {
            return Ok((content, summaries));
        }
        let tool_calls: Vec<Value> = calls
            .iter()
            .map(|call| {
                json!({
                    "id": call.id,
                    "type": "function",
                    "function": { "name": call.name, "arguments": call.arguments },
                })
            })
            .collect();
        let mut assistant = json!({"role": "assistant", "content": content});
        assistant["tool_calls"] = json!(tool_calls);
        working.push(assistant);
        for call in &calls {
            let args: Value = serde_json::from_str(&call.arguments).unwrap_or(Value::Null);
            let result = {
                let mut context = ToolContext::new(root, found);
                context.execute(&call.name, &args)
            };
            summaries.push(describe_tool(&call.name, &args));
            working.push(json!({
                "role": "tool",
                "tool_call_id": call.id,
                "content": result,
            }));
        }
    }
    Err(AppError::msg(crate::tr!("AI 工具调用次数过多，已停止")))
}

fn conversations_path(root: &Path) -> PathBuf {
    root.join("ai").join("conversations.json")
}

fn load_conversations(root: &Path) -> Vec<AiConversation> {
    let path = conversations_path(root);
    if !path.is_file() {
        return Vec::new();
    }
    read_json::<Vec<AiConversation>>(&path).unwrap_or_default()
}

fn save_conversations(root: &Path, conversations: &[AiConversation]) -> AppResult<()> {
    write_json(&conversations_path(root), &conversations)
}

pub fn list_conversations(root: &Path) -> Vec<AiConversationSummary> {
    let mut list: Vec<AiConversationSummary> = load_conversations(root)
        .into_iter()
        .map(|conversation| AiConversationSummary {
            id: conversation.id,
            title: conversation.title,
            created_at: conversation.created_at,
            updated_at: conversation.updated_at,
            model: conversation.model,
            message_count: conversation.messages.len(),
        })
        .collect();
    list.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    list
}

pub fn get_conversation(root: &Path, id: &str) -> AppResult<AiConversation> {
    load_conversations(root)
        .into_iter()
        .find(|conversation| conversation.id == id)
        .ok_or_else(|| AppError::msg(crate::tr!("对话不存在，或已被删除")))
}

pub fn delete_conversation(root: &Path, id: &str) -> AppResult<()> {
    let mut conversations = load_conversations(root);
    let before = conversations.len();
    conversations.retain(|conversation| conversation.id != id);
    if conversations.len() == before {
        return Err(AppError::msg(crate::tr!("对话不存在，或已被删除")));
    }
    save_conversations(root, &conversations)
}

fn conversation_title(message: &str) -> String {
    let first = message
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("新对话");
    let count = first.chars().count();
    if count > 26 {
        let mut title: String = first.chars().take(26).collect();
        title.push('…');
        title
    } else {
        first.to_string()
    }
}

fn history_messages(conversation: &AiConversation) -> Vec<Value> {
    let start = conversation.messages.len().saturating_sub(30);
    conversation.messages[start..]
        .iter()
        .filter(|message| message.role == "user" || message.role == "assistant")
        .filter(|message| !message.content.trim().is_empty())
        .map(|message| json!({"role": message.role, "content": message.content}))
        .collect()
}

fn system_message() -> Value {
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M");
    json!({"role": "system", "content": format!("{SYSTEM_PROMPT}\n当前时间：{now}（本地时间）。")})
}

pub fn send_message(
    root: &Path,
    conversation_id: Option<&str>,
    reference: &str,
    text: &str,
) -> AppResult<AiChatResult> {
    let message = text.trim();
    if message.is_empty() {
        return Err(AppError::msg(crate::tr!("请输入要发送给 AI 的内容")));
    }
    let config = load_config(root);
    find_model(&config, reference)?;
    let mut conversations = load_conversations(root);
    let existing = conversation_id
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(|id| {
            conversations
                .iter()
                .position(|conversation| conversation.id == id)
                .ok_or_else(|| AppError::msg(crate::tr!("对话不存在，或已被删除")))
        })
        .transpose()?;
    let now = now_ms();
    let mut conversation = match existing {
        Some(index) => conversations[index].clone(),
        None => AiConversation {
            id: new_id("c"),
            title: conversation_title(message),
            created_at: now,
            updated_at: now,
            model: reference.to_string(),
            messages: Vec::new(),
        },
    };
    let mut working = vec![system_message()];
    working.extend(history_messages(&conversation));
    working.push(json!({"role": "user", "content": message}));
    let mut found = BTreeMap::new();
    let (reply, tool_summaries) = run_tool_loop(
        root,
        reference,
        working,
        &tool_definitions(),
        &mut found,
    )?;
    if reply.trim().is_empty() {
        return Err(AppError::msg(crate::tr!("AI 模型没有返回内容")));
    }
    let finished = now_ms();
    conversation.messages.push(AiChatMessage {
        id: new_id("m"),
        role: "user".to_string(),
        content: message.to_string(),
        created_at: now,
        model: None,
        tool_summary: Vec::new(),
    });
    conversation.messages.push(AiChatMessage {
        id: new_id("m"),
        role: "assistant".to_string(),
        content: reply.clone(),
        created_at: finished,
        model: Some(reference.to_string()),
        tool_summary: tool_summaries.clone(),
    });
    conversation.model = reference.to_string();
    conversation.updated_at = finished;
    match existing {
        Some(index) => conversations[index] = conversation.clone(),
        None => conversations.push(conversation.clone()),
    }
    save_conversations(root, &conversations)?;
    Ok(AiChatResult {
        conversation,
        reply,
        tool_calls: tool_summaries,
    })
}

fn strip_code_fences(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.starts_with("```") {
        let mut lines = trimmed.lines();
        lines.next();
        let body: Vec<&str> = lines.collect();
        let mut text = body.join("\n");
        if let Some(index) = text.rfind("```") {
            text.truncate(index);
        }
        return text.trim().to_string();
    }
    trimmed.to_string()
}

fn extract_json_value(text: &str) -> Option<Value> {
    let cleaned = strip_code_fences(text);
    if let Ok(value) = serde_json::from_str::<Value>(&cleaned) {
        return Some(value);
    }
    let start = cleaned.find(['{', '['])?;
    let end = cleaned.rfind(['}', ']'])?;
    if end <= start {
        return None;
    }
    serde_json::from_str::<Value>(&cleaned[start..=end]).ok()
}

fn parse_translation_array(text: &str, expected: usize) -> AppResult<Vec<String>> {
    let cleaned = strip_code_fences(text);
    let value = serde_json::from_str::<Value>(&cleaned)
        .ok()
        .or_else(|| extract_json_value(&cleaned))
        .ok_or_else(|| AppError::msg(crate::tr!("AI 返回的翻译结果无法解析")))?;
    let values = value
        .as_array()
        .ok_or_else(|| AppError::msg(crate::tr!("AI 返回的翻译结果无法解析")))?;
    if values.len() != expected {
        return Err(AppError::msg(crate::tr!(
            "AI 返回的翻译结果数量不匹配"
        )));
    }
    Ok(values
        .iter()
        .map(|value| value.as_str().map(str::to_string).unwrap_or_default())
        .collect())
}

fn target_language_name(target: &str) -> &'static str {
    match target {
        "zh-Hans" => "简体中文",
        "en-US" => "English",
        "ja" => "日本語",
        "ko" => "한국어",
        _ => "简体中文",
    }
}

/// Translates a batch of strings with the configured chat model. The model is
/// asked for a JSON array with the same length and order, which is checked
/// before the result is accepted.
pub fn translate_texts(
    root: &Path,
    reference: &str,
    target: &str,
    texts: &[String],
) -> AppResult<Vec<String>> {
    if texts.is_empty() {
        return Ok(Vec::new());
    }
    let language = target_language_name(target);
    let system = format!(
        "你是专业的游戏 Mod 本地化翻译。把用户提供的 JSON 字符串数组逐项翻译成{language}，保持相同的顺序和长度。保留 Mod 名称、人名、地名、代码、占位符、标点与换行；不要添加解释。只输出 JSON 字符串数组本身，不要使用 Markdown 代码块。"
    );
    let payload = serde_json::to_string(texts)?;
    let mut last_error = String::new();
    for attempt in 0..2 {
        let mut messages = vec![
            json!({"role": "system", "content": system}),
            json!({"role": "user", "content": payload}),
        ];
        if attempt > 0 {
            messages.push(json!({
                "role": "user",
                "content": "上一次的回复无法解析或数量不一致。请只输出长度相同的 JSON 字符串数组，不要任何其他文字。"
            }));
        }
        let message = chat_completion(root, reference, &messages, None, Some(0.2))?;
        let content = extract_text(message.get("content").unwrap_or(&Value::Null));
        match parse_translation_array(&content, texts.len()) {
            Ok(values) if values.iter().any(|value| !value.trim().is_empty()) => return Ok(values),
            Ok(_) => last_error = crate::tr!("AI 返回的翻译结果为空"),
            Err(error) => last_error = error.to_string(),
        }
    }
    Err(AppError::msg(last_error))
}

fn summary_from_detail(detail: &NexusModDetail) -> NexusModSummary {
    NexusModSummary {
        id: detail.id.clone(),
        game_scoped_id: detail.game_scoped_id.clone(),
        name: detail.name.clone(),
        summary: truncate_chars(&detail.description, 240),
        version: detail.version.clone(),
        author: detail.author.clone(),
        category: detail.category.clone(),
        thumbnail_url: detail.thumbnail_url.clone(),
        endorsements: detail.endorsements,
        downloads: detail.downloads,
        unique_downloads: 0,
        file_size_kb: 0,
        created_at: String::new(),
        updated_at: String::new(),
        adult: detail.adult,
        supports_mod_managers: true,
    }
}

fn instance_profile(store: &Store, instance_id: &str) -> AppResult<(String, Vec<String>)> {
    let detail = store.instance_detail(instance_id)?;
    let mut installed_ids = Vec::new();
    let mut names = Vec::new();
    for entry in detail.mods.iter().rev() {
        if let Some(id) = entry.nexus_mod_id.as_deref() {
            installed_ids.push(id.to_string());
        }
        names.push(format!(
            "{}（{}）{}",
            entry.name,
            if entry.enabled { "启用" } else { "停用" },
            entry
                .nexus_mod_id
                .as_deref()
                .map(|id| format!(" [Nexus ID {id}]"))
                .unwrap_or_default()
        ));
    }
    let mut text = format!(
        "实例「{}」共有 {} 个 Mod（启用 {} 个）。已安装 Mod（按优先级从高到低）：\n",
        detail.summary.name,
        detail.mods.len(),
        detail.summary.enabled_mod_count
    );
    for (index, line) in names.iter().take(180).enumerate() {
        text.push_str(&format!("{}. {line}\n", index + 1));
    }
    if names.len() > 180 {
        text.push_str(&format!("……其余 {} 个 Mod 未列出\n", names.len() - 180));
    }
    if !detail.active_plugins.is_empty() {
        text.push_str(&format!(
            "激活插件（前 50 个）：{}\n",
            detail.active_plugins.iter().take(50).cloned().collect::<Vec<_>>().join("、")
        ));
    }
    if !detail.missing_masters.is_empty() {
        let missing = detail
            .missing_masters
            .iter()
            .map(|item| format!("{} 需要 {}", item.plugin, item.master))
            .collect::<Vec<_>>()
            .join("、");
        text.push_str(&format!("缺失前置：{missing}\n"));
    }
    Ok((text, installed_ids))
}

fn parse_recommendations(
    root: &Path,
    found: &mut BTreeMap<String, NexusModSummary>,
    final_text: &str,
) -> AppResult<(String, String, Vec<AiRecommendedMod>)> {
    let value = extract_json_value(final_text)
        .ok_or_else(|| AppError::msg(crate::tr!("AI 返回的推荐结果无法解析：{}", truncate_chars(final_text, 200))))?;
    let profile = value.get("profile").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let summary = value.get("summary").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let raw_items = value
        .get("recommendations")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut items: Vec<AiRecommendedMod> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for item in raw_items.into_iter().take(12) {
        let mod_id = item
            .get("modId")
            .and_then(|value| value.as_str().map(str::to_string).or_else(|| value.as_u64().map(|n| n.to_string())))
            .or_else(|| item.get("gameScopedId").and_then(Value::as_str).map(str::to_string))
            .unwrap_or_default();
        let mod_id = mod_id.trim().to_string();
        if mod_id.is_empty() || seen.iter().any(|id| id == &mod_id) {
            continue;
        }
        let reason = item.get("reason").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let summary_value = if let Some(found) = found.get(&mod_id) {
            Some(found.clone())
        } else {
            crate::nexus::get_mod(root, &mod_id)
                .ok()
                .map(|detail| summary_from_detail(&detail))
        };
        if let Some(summary_value) = summary_value {
            seen.push(mod_id);
            items.push(AiRecommendedMod {
                summary: summary_value,
                reason: if reason.is_empty() { crate::tr!("AI 推荐") } else { reason },
            });
        }
    }
    Ok((profile, summary, items))
}

/// Asks the configured model to analyze the instance's Mods (and an optional
/// user request) and recommend real Nexus Mods. Candidate Mods come from the
/// `search_nexus_mods` / `get_nexus_mod` tools, never invented by the model.
pub fn recommend_mods(
    root: &Path,
    instance_id: &str,
    request: &str,
    reference: &str,
) -> AppResult<AiRecommendationResult> {
    let config = load_config(root);
    find_model(&config, reference)?;
    let store = Store::new(root.to_path_buf());
    let (profile_text, installed) = instance_profile(&store, instance_id)?;
    let request = request.trim();
    let instruction = if request.is_empty() {
        "玩家没有指定额外需求。请根据实例中已安装的 Mod 与插件，自动分析玩家喜欢的类型、玩法与风格，然后推荐契合的新 Mod。".to_string()
    } else {
        format!("玩家额外需求：{request}\n请结合实例中已有的 Mod 与这条需求推荐新 Mod。")
    };
    let installed_text = if installed.is_empty() {
        "当前实例没有登记 Nexus Mod ID。".to_string()
    } else {
        format!("已安装的 Nexus Mod ID（不要推荐）：{}", installed.join("、"))
    };
    let prompt = format!(
        "{profile_text}\n{instruction}\n{installed_text}\n\n工作步骤：\n1. 先调用 search_nexus_mods 搜索至少 2 组不同关键词（例如玩法、画质、UI、随从、任务等），也可以对候选调用 get_nexus_mod 查看详情。搜索结果只返回真实 Mod，不要推荐搜索结果以外的 Mod；不要推荐已经安装的 Mod（同 Nexus ID 或同名）。\n2. 推荐 4-8 个适合该玩家的 Skyrim Special Edition Mod。\n3. 最终只输出一个 JSON 对象，不要使用 Markdown 代码块，格式为：{{\"profile\":\"玩家偏好分析\",\"summary\":\"推荐思路总结\",\"recommendations\":[{{\"modId\":\"搜索结果里的 gameScopedId\",\"reason\":\"为什么适合这位玩家（简体中文，1-2 句）\"}}]}}。"
    );
    let working = vec![
        json!({"role": "system", "content": "你是花际启动器的 Skyrim Mod 推荐专家。必须使用工具搜索真实的 Nexus Mods 候选，再根据玩家实例与需求推荐；不要编造 Mod 或 Mod ID。只输出要求的 JSON 对象。"}),
        json!({"role": "user", "content": prompt}),
    ];
    let mut found = BTreeMap::new();
    let (final_text, _summaries) = run_tool_loop(
        root,
        reference,
        working,
        &recommendation_tools(),
        &mut found,
    )?;
    let (profile, summary, items) = parse_recommendations(root, &mut found, &final_text)?;
    if profile.is_empty() && summary.is_empty() && items.is_empty() {
        return Err(AppError::msg(crate::tr!("AI 未返回可用的 Mod 推荐")));
    }
    Ok(AiRecommendationResult {
        profile,
        summary,
        request: request.to_string(),
        model: reference.to_string(),
        items,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{InstanceMeta, ModEntry, SaveBackupSettings};
    use std::fs;

    fn setup_store() -> (tempfile::TempDir, Store) {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::new(temp.path().join("data"));
        store.ensure_root().unwrap();
        (temp, store)
    }

    fn setup_instance(store: &Store, id: &str, name: &str) -> PathBuf {
        let dir = store.instance_dir(id).unwrap();
        for sub in ["mods/m_a/Data", "config", "overwrite/data", "saves", "backups/saves", "logs"] {
            fs::create_dir_all(dir.join(sub)).unwrap();
        }
        let meta = InstanceMeta {
            id: id.to_string(),
            name: name.to_string(),
            accent: "frost".to_string(),
            created_at: 1,
            last_played_at: None,
            steam_saves: false,
            save_mode: "new".to_string(),
            mods: vec![ModEntry {
                id: "m_a".to_string(),
                name: "甲".to_string(),
                enabled: true,
                plugins: vec!["a.esp".to_string()],
                file_count: 2,
                size_bytes: 8000,
                root_file_count: 0,
                source_archive: "a.zip".to_string(),
                installed_at: 1,
                plugin_headers: vec![],
                nexus_mod_id: None,
                nexus_mod_name: None,
                nexus_file_version_id: None,
                nexus_version: None,
                nexus_url: None,
            }],
            plugin_order: vec![],
            disabled_plugins: vec![],
            play_time_ms: 0,
            save_backup: SaveBackupSettings::default(),
            auto_snapshot_keep: None,
        };
        store.save_meta(&meta).unwrap();
        dir
    }

    #[test]
    fn provider_models_and_active_model_roundtrip() {
        let (_temp, store) = setup_store();
        let root = store.root();
        let view = save_provider(
            root,
            AiProviderInput {
                id: None,
                name: "本地测试".to_string(),
                base_url: "http://127.0.0.1:3425/v1/".to_string(),
                api_key: Some("secret-key".to_string()),
            },
        )
        .unwrap();
        assert_eq!(view.providers.len(), 1);
        let provider = &view.providers[0];
        assert_eq!(provider.base_url, "http://127.0.0.1:3425/v1");
        assert!(provider.has_key);
        assert_eq!(provider.key_hint.as_deref(), Some("••••-key"));
        let raw = fs::read_to_string(store.root().join(CONFIG_FILE)).unwrap();
        assert!(!raw.contains("secret-key"));

        let view = save_models(
            root,
            &provider.id,
            vec![AiModelInfo {
                id: "group/cheap".to_string(),
                name: "先便宜".to_string(),
                context_length: Some(1_048_576),
                max_output: Some(393_216),
            }],
        )
        .unwrap();
        assert_eq!(view.providers[0].models.len(), 1);
        let reference = model_reference(&provider.id, "group/cheap");
        let view = set_active_model(root, Some(reference.clone())).unwrap();
        assert_eq!(view.active_model.as_deref(), Some(reference.as_str()));
        assert!(set_active_model(root, Some("p_missing::x".to_string())).is_err());

        let view = save_provider(
            root,
            AiProviderInput {
                id: Some(provider.id.clone()),
                name: "改名".to_string(),
                base_url: "http://127.0.0.1:3425/v1".to_string(),
                api_key: None,
            },
        )
        .unwrap();
        assert_eq!(view.providers[0].name, "改名");
        assert!(view.providers[0].has_key);
        let view = save_models(root, &provider.id, vec![]).unwrap();
        assert_eq!(view.providers[0].models.len(), 0);
        assert!(view.active_model.is_none());
        let view = delete_provider(root, &provider.id).unwrap();
        assert!(view.providers.is_empty());
        assert!(secrets::get_secret(root, &key_name(&provider.id)).is_none());
    }

    #[test]
    fn parses_model_metadata_variants() {
        let value = json!({
            "data": [
                {"id": "group/cheap", "display_name": "先便宜", "context_length": 1048576, "max_output_tokens": 393216},
                {"id": "plain", "context_window": 131072, "top_provider": {"context_length": 65536, "max_completion_tokens": 8192}},
                {"name": "only-name", "max_input_tokens": 32000},
                {"id": ""}
            ]
        });
        let models = parse_models_response(&value);
        assert_eq!(models.len(), 3);
        let cheap = models.iter().find(|model| model.id == "group/cheap").unwrap();
        assert_eq!(cheap.name, "先便宜");
        assert_eq!(cheap.context_length, Some(1_048_576));
        assert_eq!(cheap.max_output, Some(393_216));
        let plain = models.iter().find(|model| model.id == "plain").unwrap();
        assert_eq!(plain.context_length, Some(131_072));
        let only_name = models.iter().find(|model| model.id == "only-name").unwrap();
        assert_eq!(only_name.context_length, Some(32_000));
    }

    #[test]
    fn tool_calls_read_and_modify_launcher_state() {
        let (temp, store) = setup_store();
        setup_instance(&store, "i_one", "测试一");
        let root = store.root();
        let mut found = BTreeMap::new();
        let mut context = ToolContext::new(root, &mut found);
        let overview = context.execute("get_launcher_overview", &json!({}));
        let overview: Value = serde_json::from_str(&overview).unwrap();
        assert_eq!(overview["instances"][0]["name"], "测试一");

        let detail: Value = serde_json::from_str(&context.execute(
            "get_instance_detail",
            &json!({"instanceId": "i_one"}),
        ))
        .unwrap();
        assert_eq!(detail["mods"][0]["name"], "甲");
        assert_eq!(detail["mods"][0]["id"], "m_a");

        let updated: Value = serde_json::from_str(&context.execute(
            "update_instance",
            &json!({"instanceId": "i_one", "name": "新名字", "accent": "gold", "saveBackup": {"autoEnabled": true, "onExit": true, "intervalMinutes": 30}}),
        ))
        .unwrap();
        assert_eq!(updated["summary"]["name"], "新名字");
        assert_eq!(updated["summary"]["accent"], "gold");
        assert_eq!(updated["saveBackup"]["autoEnabled"], true);
        assert_eq!(updated["saveBackup"]["intervalMinutes"], 30);
        let meta = store.load_meta("i_one").unwrap();
        assert_eq!(meta.name, "新名字");
        assert_eq!(meta.accent, "gold");
        assert!(meta.save_backup.auto_enabled);

        let changed: Value = serde_json::from_str(&context.execute(
            "set_mod_enabled",
            &json!({"instanceId": "i_one", "modId": "m_a", "enabled": false}),
        ))
        .unwrap();
        assert_eq!(changed["enabled"], false);
        assert!(!store.load_meta("i_one").unwrap().mods[0].enabled);

        let settings: Value = serde_json::from_str(&context.execute(
            "update_mod_browser_settings",
            &json!({"translationEnabled": true, "translationEngine": "ai", "translationTarget": "zh-Hans", "autoTranslateList": true}),
        ))
        .unwrap();
        assert_eq!(settings["translationEngine"], "ai");
        assert_eq!(store.mod_browser_config().unwrap().translation_engine, "ai");
        assert_eq!(store.mod_browser_config().unwrap().translation_target, "zh-Hans");

        let missing = context.execute("get_instance_detail", &json!({"instanceId": "i_missing"}));
        let missing: Value = serde_json::from_str(&missing).unwrap();
        assert!(missing["error"].as_str().unwrap().contains("实例不存在"));
        drop(context);
        let _ = temp;
    }

    #[test]
    fn parses_translation_and_recommendation_payloads() {
        assert_eq!(
            parse_translation_array("```json\n[\"甲\", \"乙\"]\n```", 2).unwrap(),
            vec!["甲", "乙"]
        );
        assert!(parse_translation_array("[\"只有一条\"]", 2).is_err());
        assert_eq!(
            parse_translation_array("结果：[\"A\"] 完毕", 1).unwrap(),
            vec!["A"]
        );

        let (temp, _store) = setup_store();
        let mut found = BTreeMap::new();
        found.insert(
            "123".to_string(),
            NexusModSummary {
                id: "uid-1".to_string(),
                game_scoped_id: "123".to_string(),
                name: "SkyUI".to_string(),
                summary: "界面".to_string(),
                version: "5.2".to_string(),
                author: "作者".to_string(),
                category: "UI".to_string(),
                thumbnail_url: String::new(),
                endorsements: 100,
                downloads: 200,
                unique_downloads: 0,
                file_size_kb: 0,
                created_at: String::new(),
                updated_at: String::new(),
                adult: false,
                supports_mod_managers: true,
            },
        );
        let text = "```json\n{\"profile\":\"喜欢 UI\",\"summary\":\"推荐界面 Mod\",\"recommendations\":[{\"modId\":123,\"reason\":\"更顺手\"},{\"modId\":\"123\",\"reason\":\"重复\"}]}\n```";
        let (profile, summary, items) = parse_recommendations(temp.path(), &mut found, text).unwrap();
        assert_eq!(profile, "喜欢 UI");
        assert_eq!(summary, "推荐界面 Mod");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].summary.name, "SkyUI");
        assert_eq!(items[0].reason, "更顺手");
        assert!(parse_recommendations(temp.path(), &mut found, "不是 JSON").is_err());
    }

    /// End-to-end test against a real OpenAI-compatible endpoint. It runs only
    /// when HSL_AI_TEST_URL (and optionally KEY/MODEL) are set.
    #[test]
    fn live_endpoint_chat_tools_and_translation() {
        let Ok(base_url) = std::env::var("HSL_AI_TEST_URL") else {
            return;
        };
        let key = std::env::var("HSL_AI_TEST_KEY").unwrap_or_default();
        let model_id = std::env::var("HSL_AI_TEST_MODEL").unwrap_or_else(|_| "group/cheap".to_string());
        let (temp, store) = setup_store();
        setup_instance(&store, "i_live", "联调实例");
        let root = store.root();
        let view = save_provider(
            root,
            AiProviderInput {
                id: None,
                name: "联调".to_string(),
                base_url,
                api_key: Some(key),
            },
        )
        .unwrap();
        let provider_id = view.providers[0].id.clone();
        let models = fetch_models(root, &provider_id).unwrap();
        let model = models
            .iter()
            .find(|model| model.id == model_id)
            .cloned()
            .unwrap_or(AiModelInfo {
                id: model_id.clone(),
                name: model_id.clone(),
                context_length: None,
                max_output: None,
            });
        assert!(model.context_length.is_some(), "model metadata should include a context length");
        save_models(root, &provider_id, vec![model]).unwrap();
        let reference = model_reference(&provider_id, &model_id);
        let view = set_active_model(root, Some(reference.clone())).unwrap();
        assert_eq!(view.active_model.as_deref(), Some(reference.as_str()));

        let result = send_message(
            root,
            None,
            &reference,
            "请调用工具读取我的实例列表，然后只告诉我实例名称和 Mod 数量。",
        )
        .unwrap();
        assert!(!result.reply.trim().is_empty());
        assert!(result.tool_calls.iter().any(|name| name == "读取启动器概览"));
        assert_eq!(result.conversation.messages.len(), 2);
        let conversations = list_conversations(root);
        assert_eq!(conversations.len(), 1);
        let loaded = get_conversation(root, &result.conversation.id).unwrap();
        assert_eq!(loaded.messages[1].content, result.reply);

        let mut config = store.mod_browser_config().unwrap();
        config.translation_engine = "ai".to_string();
        config.translation_target = "zh-Hans".to_string();
        config.translation_model = Some(reference.clone());
        store.save_mod_browser_config(config).unwrap();
        let translated = crate::translate::translate_texts(
            root,
            "ai",
            "zh-Hans",
            &["Elegant inventory interface".to_string(), "Dragonborn".to_string()],
        )
        .unwrap();
        assert_eq!(translated.translations.len(), 2);
        assert!(!translated.translations[0].trim().is_empty());

        delete_conversation(root, &result.conversation.id).unwrap();
        assert!(list_conversations(root).is_empty());
        let _ = temp;
    }

    /// Recommends real Nexus Mods through the configured model and a copied
    /// Nexus API key. It runs only when HSL_AI_NEXUS_SECRETS points at a valid
    /// secrets.json, and never reads or writes the launcher's real instances.
    #[test]
    fn live_recommendation_when_nexus_secrets_available() {
        let Ok(secrets_path) = std::env::var("HSL_AI_NEXUS_SECRETS") else {
            return;
        };
        let Ok(base_url) = std::env::var("HSL_AI_TEST_URL") else {
            return;
        };
        let key = std::env::var("HSL_AI_TEST_KEY").unwrap_or_default();
        let model_id = std::env::var("HSL_AI_TEST_MODEL").unwrap_or_else(|_| "group/cheap".to_string());
        let (temp, store) = setup_store();
        setup_instance(&store, "i_one", "推荐测试");
        let root = store.root();
        fs::copy(&secrets_path, root.join("secrets.json")).unwrap();
        let view = save_provider(
            root,
            AiProviderInput {
                id: None,
                name: "联调".to_string(),
                base_url,
                api_key: Some(key),
            },
        )
        .unwrap();
        let provider_id = view.providers[0].id.clone();
        let models = fetch_models(root, &provider_id).unwrap();
        let model = models
            .iter()
            .find(|model| model.id == model_id)
            .cloned()
            .unwrap();
        save_models(root, &provider_id, vec![model]).unwrap();
        let reference = model_reference(&provider_id, &model_id);
        set_active_model(root, Some(reference.clone())).unwrap();

        let result = recommend_mods(
            root,
            "i_one",
            "想找画质提升和界面优化类 Mod",
            &reference,
        )
        .unwrap();
        assert!(
            !result.items.is_empty(),
            "expected real recommendations, profile={} summary={}",
            result.profile,
            result.summary
        );
        assert!(result.items.len() <= 12);
        assert!(result.items.iter().all(|item| !item.summary.name.trim().is_empty()));
        let _ = temp;
    }
}
