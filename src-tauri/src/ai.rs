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
const SYSTEM_PROMPT: &str = "你是「花际启动器」内置的 AI 助手，服务于《上古卷轴5：天际特别版》的 Mod 管理与启动器使用。你可以调用工具读取启动器的真实数据（实例、Mod、存档、统计、存储占用、错误日志、Mod 浏览设置），并在用户明确要求时修改启动器配置（实例名称与主题色、存档备份设置、Mod 启用状态与顺序、Mod 浏览与翻译设置）。用户可以在消息里粘贴图片（例如报错截图、界面截图或 Mod 页面截图），请先仔细查看图片内容，结合图片回答；涉及实例、Mod、存档或统计数据时仍需先调用工具，不要编造。回答默认使用简体中文，也可跟随用户使用的语言。涉及实例、Mod、存档或统计数据时必须先调用工具，不要编造。执行修改前先用一句话说明将要做什么；不要执行破坏性操作。工具返回错误时向用户解释原因并给出可行建议。用户明确要求成人/NSFW 类 Mod 时，调用 search_nexus_mods 要传 includeAdult=true，并优先选择真正的成人内容，不要用普通随从或剧情 Mod 充数。回答应简洁、具体、可操作。";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct AiConfig {
    #[serde(default)]
    providers: Vec<AiProvider>,
    #[serde(default)]
    active_model: Option<String>,
    /// 思考强度：auto / none / minimal / low / medium / high / xhigh / max，
    /// 聊天、推荐与翻译共用；具体模型支持哪些档位由供应商的模型信息决定。
    #[serde(default)]
    thinking_effort: Option<String>,
}

fn normalize_thinking_effort(input: Option<&str>) -> AppResult<String> {
    let value = input.map(str::trim).filter(|value| !value.is_empty()).unwrap_or("auto");
    if value.eq_ignore_ascii_case("auto") {
        return Ok("auto".to_string());
    }
    normalize_effort_token(value)
        .map(str::to_string)
        .ok_or_else(|| AppError::msg(crate::tr!("不支持的思考强度：{}", value)))
}

fn thinking_effort_of(config: &AiConfig) -> String {
    normalize_thinking_effort(config.thinking_effort.as_deref()).unwrap_or_else(|_| "auto".to_string())
}

/// Canonical reasoning-effort tokens. Providers may name the levels slightly
/// differently, so aliases are folded into these values.
fn normalize_effort_token(input: &str) -> Option<&'static str> {
    match input.trim().to_ascii_lowercase().as_str() {
        "none" | "off" | "disabled" => Some("none"),
        "minimal" | "min" => Some("minimal"),
        "low" => Some("low"),
        "medium" | "med" => Some("medium"),
        "high" => Some("high"),
        "xhigh" | "x-high" | "extra-high" | "extra_high" => Some("xhigh"),
        "max" | "maximum" => Some("max"),
        _ => None,
    }
}

/// Levels used when a provider's model list does not declare any. Keeping the
/// previous low/medium/high fallback avoids taking effort control away from
/// OpenAI/Anthropic/Gemini endpoints that omit this metadata.
fn fallback_reasoning_efforts() -> Vec<String> {
    vec!["low".to_string(), "medium".to_string(), "high".to_string()]
}

fn supported_reasoning_efforts(model: &AiModelInfo) -> Vec<String> {
    if model.reasoning_efforts.is_empty() {
        fallback_reasoning_efforts()
    } else {
        model.reasoning_efforts.clone()
    }
}

/// The configured effort only applies when the selected model supports it;
/// otherwise the request falls back to "auto" instead of sending an invalid
/// value to the provider.
fn thinking_effort_for_model(model: &AiModelInfo, configured: &str) -> String {
    if configured == "auto" {
        return "auto".to_string();
    }
    if supported_reasoning_efforts(model).iter().any(|level| level == configured) {
        configured.to_string()
    } else {
        "auto".to_string()
    }
}

fn default_protocol() -> String {
    "openai".to_string()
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
    /// `openai`, `anthropic` or `gemini`.
    #[serde(default = "default_protocol")]
    protocol: String,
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
    /// Reasoning-effort levels declared by the provider's model list (for
    /// example `reasoning_levels` or `supported_reasoning_levels`). Empty means
    /// the provider did not declare any; the UI and backend then use the
    /// legacy low/medium/high fallback.
    #[serde(default)]
    pub reasoning_efforts: Vec<String>,
}

/// Token usage reported by the last model response. `cached_tokens` is the
/// part of `prompt_tokens` served from the provider's prompt cache.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AiUsage {
    #[serde(default)]
    pub prompt_tokens: u64,
    #[serde(default)]
    pub completion_tokens: u64,
    #[serde(default)]
    pub total_tokens: u64,
    #[serde(default)]
    pub cached_tokens: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiProviderView {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub protocol: String,
    pub has_key: bool,
    pub key_hint: Option<String>,
    pub models: Vec<AiModelInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiSettingsView {
    pub providers: Vec<AiProviderView>,
    pub active_model: Option<String>,
    pub thinking_effort: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AiProviderInput {
    pub id: Option<String>,
    /// Provider ID chosen when creating a provider. Empty lets the backend
    /// generate one; editing keeps the existing ID.
    #[serde(default)]
    pub provider_id: Option<String>,
    pub name: String,
    pub base_url: String,
    #[serde(default)]
    pub protocol: Option<String>,
    #[serde(default)]
    pub models: Option<Vec<AiModelInfo>>,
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
    /// 模型在回答前输出的思考过程，仅用于界面展示。
    #[serde(default)]
    pub reasoning: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<AiUsage>,
    /// 用户随消息粘贴的图片；保存在会话里，后续轮次也会一并发送给模型。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<AiImageAttachment>,
}

/// 用户消息里附带的一张图片，`data` 为不含 data URL 前缀的 base64。
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AiImageAttachment {
    pub media_type: String,
    pub data: String,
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
    #[serde(default)]
    pub usage: Option<AiUsage>,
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
    /// `auto` analyzes every instance; `request` follows only the user's text.
    pub mode: String,
    pub instances: Vec<String>,
    pub profile: String,
    pub summary: String,
    pub request: String,
    pub model: String,
    /// Number of distinct favorite Mods included in auto analysis.
    #[serde(default)]
    pub favorite_count: usize,
    pub items: Vec<AiRecommendedMod>,
}

/// Events emitted while a chat reply is streaming to the UI.
pub enum AiStreamEvent {
    Content(String),
    Reasoning(String),
    /// A tool round finished; the pending answer restarts with the final reply.
    Reset,
    Tool(String),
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
            protocol: if provider.protocol.is_empty() {
                default_protocol()
            } else {
                provider.protocol.clone()
            },
            has_key: provider_key(root, &provider.id).is_some(),
            key_hint: secrets::mask_secret(root, &key_name(&provider.id)),
            models: provider.models.clone(),
        })
        .collect();
    let thinking_effort = thinking_effort_of(&config);
    AiSettingsView {
        providers,
        active_model: config.active_model,
        thinking_effort,
    }
}

pub fn set_thinking_effort(root: &Path, effort: Option<&str>) -> AppResult<AiSettingsView> {
    let value = normalize_thinking_effort(effort)?;
    let mut config = load_config(root);
    config.thinking_effort = Some(value);
    save_config(root, &config)?;
    Ok(settings_view(root))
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

#[cfg(test)]
fn model_reference(provider_id: &str, model_id: &str) -> String {
    format!("{provider_id}::{model_id}")
}

fn normalize_protocol(input: Option<&str>) -> AppResult<String> {
    match input.map(str::trim).filter(|value| !value.is_empty()).unwrap_or("openai") {
        "openai" => Ok("openai".to_string()),
        "anthropic" => Ok("anthropic".to_string()),
        "gemini" => Ok("gemini".to_string()),
        other => Err(AppError::msg(crate::tr!("不支持的 API 协议：{}", other))),
    }
}

fn normalize_provider_id(input: &str) -> AppResult<String> {
    let value = input.trim();
    let mut chars = value.chars();
    let valid_start = chars.next().is_some_and(|ch| ch.is_ascii_lowercase());
    let valid_rest = chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '_');
    if !valid_start || !valid_rest || value.len() > 40 {
        return Err(AppError::msg(crate::tr!(
            "Provider ID 需以小写字母开头，只能包含小写字母、数字、- 和 _，且不超过 40 个字符"
        )));
    }
    Ok(value.to_string())
}

fn normalize_models(models: Vec<AiModelInfo>) -> AppResult<Vec<AiModelInfo>> {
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
                reasoning_efforts: normalize_effort_list(model.reasoning_efforts),
            },
        );
    }
    Ok(seen.into_values().collect())
}

fn normalize_effort_list(values: Vec<String>) -> Vec<String> {
    let mut result: Vec<String> = Vec::new();
    for raw in values {
        let Some(token) = normalize_effort_token(&raw) else {
            continue;
        };
        if !result.iter().any(|existing| existing == token) {
            result.push(token.to_string());
        }
    }
    result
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
    let protocol = normalize_protocol(input.protocol.as_deref())?;
    let models = match input.models {
        Some(models) => Some(normalize_models(models)?),
        None => None,
    };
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
            provider.protocol = protocol;
            if let Some(models) = models.clone() {
                provider.models = models;
            }
            provider.id.clone()
        }
        None => {
            let id = match input.provider_id.as_deref().map(str::trim).filter(|value| !value.is_empty()) {
                Some(value) => {
                    let id = normalize_provider_id(value)?;
                    if config.providers.iter().any(|provider| provider.id == id) {
                        return Err(AppError::msg(crate::tr!("Provider ID「{}」已存在", id)));
                    }
                    id
                }
                None => new_id("p"),
            };
            config.providers.push(AiProvider {
                id: id.clone(),
                name: name.to_string(),
                base_url,
                protocol,
                models: models.unwrap_or_default(),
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
    let store = Store::new(root.to_path_buf());
    if let Ok(mut mod_config) = store.mod_browser_config() {
        let prefix = format!("{provider_id}::");
        let mut changed = false;
        if mod_config.translation_model.as_deref().is_some_and(|value| value.starts_with(&prefix)) {
            mod_config.translation_model = None;
            changed = true;
        }
        if mod_config.recommend_model.as_deref().is_some_and(|value| value.starts_with(&prefix)) {
            mod_config.recommend_model = None;
            changed = true;
        }
        if changed {
            let _ = store.save_mod_browser_config(mod_config);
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
        reasoning_efforts: reasoning_efforts_from_value(item),
    })
}

fn push_effort(out: &mut Vec<String>, raw: &str) {
    let Some(token) = normalize_effort_token(raw) else {
        return;
    };
    if !out.iter().any(|existing| existing == token) {
        out.push(token.to_string());
    }
}

fn collect_effort_values(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Array(items) => {
            for item in items {
                match item {
                    Value::String(raw) => push_effort(out, raw),
                    Value::Object(_) => {
                        let mut found = false;
                        for key in ["effort", "level", "value", "name", "id"] {
                            if let Some(raw) = item.get(key).and_then(Value::as_str) {
                                push_effort(out, raw);
                                found = true;
                                break;
                            }
                            if let Some(nested) = item.get(key).filter(|value| !value.is_string()) {
                                let before = out.len();
                                collect_effort_values(nested, out);
                                if out.len() > before {
                                    found = true;
                                    break;
                                }
                            }
                        }
                        let _ = found;
                    }
                    _ => {}
                }
            }
        }
        Value::String(raw) => {
            for token in raw.split([',', ';', '/', ' ']) {
                push_effort(out, token);
            }
        }
        _ => {}
    }
}

/// Reads declared reasoning-effort levels from the many shapes providers use:
/// top-level lists (strings or objects such as `{ "effort": "high" }`) and
/// nested capability objects. Unknown tokens are ignored.
fn reasoning_efforts_from_value(item: &Value) -> Vec<String> {
    let mut efforts: Vec<String> = Vec::new();
    for key in [
        "reasoning_levels",
        "supported_reasoning_levels",
        "reasoning_efforts",
        "supported_reasoning_efforts",
        "thinking_levels",
        "supported_thinking_levels",
        "thinking_efforts",
        "effort_levels",
        "supported_effort_levels",
    ] {
        if let Some(value) = item.get(key) {
            collect_effort_values(value, &mut efforts);
        }
    }
    if efforts.is_empty() {
        for pointer in [
            "/capabilities/effort/levels",
            "/capabilities/effort/supported",
            "/capabilities/reasoning/efforts",
            "/capabilities/reasoning/levels",
            "/capabilities/thinking/efforts",
            "/capabilities/thinking/levels",
            "/capabilities/thinking/effort/levels",
            "/reasoning/efforts",
            "/reasoning/levels",
            "/thinking/efforts",
            "/thinking/levels",
            "/thinking/effort/levels",
        ] {
            if let Some(value) = item.pointer(pointer) {
                collect_effort_values(value, &mut efforts);
            }
        }
    }
    efforts.truncate(12);
    efforts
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

fn parse_gemini_models_response(value: &Value) -> Vec<AiModelInfo> {
    let items = value
        .get("models")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut seen: BTreeMap<String, AiModelInfo> = BTreeMap::new();
    for item in items {
        let raw = item.get("name").and_then(Value::as_str).unwrap_or("").trim();
        let id = raw.strip_prefix("models/").unwrap_or(raw);
        if id.is_empty() {
            continue;
        }
        let name = item
            .get("displayName")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(id)
            .to_string();
        seen.entry(id.to_string()).or_insert(AiModelInfo {
            id: id.to_string(),
            name,
            context_length: num_field(&item, &["inputTokenLimit", "contextLength"]),
            max_output: num_field(&item, &["outputTokenLimit", "maxOutputTokens"]),
            reasoning_efforts: reasoning_efforts_from_value(&item),
        });
    }
    seen.into_values().collect()
}

fn anthropic_base(base_url: &str) -> String {
    let trimmed = base_url.trim_end_matches('/');
    let trimmed = trimmed.strip_suffix("/messages").unwrap_or(trimmed);
    if trimmed.ends_with("/v1") {
        trimmed.to_string()
    } else {
        format!("{trimmed}/v1")
    }
}

fn gemini_base(base_url: &str) -> String {
    let trimmed = base_url.trim_end_matches('/');
    let trimmed = trimmed.strip_suffix("/models").unwrap_or(trimmed);
    if trimmed.ends_with("/v1beta") || trimmed.ends_with("/v1") || trimmed.ends_with("/v1alpha") {
        trimmed.to_string()
    } else {
        format!("{trimmed}/v1beta")
    }
}

fn list_models_for(provider: &AiProvider, key: Option<&str>) -> AppResult<Vec<AiModelInfo>> {
    let base = provider.base_url.trim_end_matches('/');
    let protocol = if provider.protocol.is_empty() {
        "openai"
    } else {
        provider.protocol.as_str()
    };
    let (url, headers) = match protocol {
        "anthropic" => {
            let mut headers: Vec<(String, String)> = vec![
                ("Accept".into(), "application/json".into()),
                ("anthropic-version".into(), "2023-06-01".into()),
            ];
            if let Some(key) = key {
                headers.push(("x-api-key".into(), key.to_string()));
            }
            (format!("{}/models?limit=1000", anthropic_base(base)), headers)
        }
        "gemini" => {
            let mut headers: Vec<(String, String)> = vec![("Accept".into(), "application/json".into())];
            if let Some(key) = key {
                headers.push(("x-goog-api-key".into(), key.to_string()));
            }
            (format!("{}/models?pageSize=1000", gemini_base(base)), headers)
        }
        _ => {
            let mut headers: Vec<(String, String)> = vec![("Accept".into(), "application/json".into())];
            if let Some(key) = key {
                headers.push(("Authorization".into(), format!("Bearer {key}")));
            }
            (format!("{base}/models"), headers)
        }
    };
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
    let models = if protocol == "gemini" {
        let parsed = parse_gemini_models_response(&value);
        if parsed.is_empty() {
            parse_models_response(&value)
        } else {
            parsed
        }
    } else {
        parse_models_response(&value)
    };
    if models.is_empty() {
        return Err(AppError::msg(crate::tr!("供应商没有返回任何模型")));
    }
    Ok(models)
}

pub fn fetch_models(root: &Path, provider_id: &str) -> AppResult<Vec<AiModelInfo>> {
    let mut config = load_config(root);
    let provider = config
        .providers
        .iter()
        .find(|provider| provider.id == provider_id)
        .ok_or_else(|| AppError::msg(crate::tr!("AI 供应商不存在，可能已被删除")))?
        .clone();
    let key = provider_key(root, provider_id);
    let models = list_models_for(&provider, key.as_deref())?;
    // Refresh stored capability metadata (context window, output limit,
    // reasoning levels) from the provider's model list so effort presets are
    // read from real capabilities instead of staying at old hard-coded values.
    if let Some(stored) = config.providers.iter_mut().find(|item| item.id == provider_id) {
        let mut changed = false;
        for model in &mut stored.models {
            let Some(fetched) = models.iter().find(|item| item.id == model.id) else {
                continue;
            };
            if fetched.context_length.is_some() && fetched.context_length != model.context_length {
                model.context_length = fetched.context_length;
                changed = true;
            }
            if fetched.max_output.is_some() && fetched.max_output != model.max_output {
                model.max_output = fetched.max_output;
                changed = true;
            }
            if !fetched.reasoning_efforts.is_empty()
                && fetched.reasoning_efforts != model.reasoning_efforts
            {
                model.reasoning_efforts = fetched.reasoning_efforts.clone();
                changed = true;
            }
        }
        if changed {
            save_config(root, &config)?;
        }
    }
    Ok(models)
}

/// Fetches models for a provider form before it is saved. An empty API key
/// falls back to the stored key when editing an existing provider.
pub fn fetch_models_preview(root: &Path, input: AiProviderInput) -> AppResult<Vec<AiModelInfo>> {
    let base_url = normalize_base_url(&input.base_url)?;
    let protocol = normalize_protocol(input.protocol.as_deref())?;
    let key = match input.api_key.as_deref() {
        Some(value) if !value.trim().is_empty() => Some(value.trim().to_string()),
        Some(_) => None,
        None => input
            .id
            .as_deref()
            .and_then(|id| provider_key(root, id)),
    };
    let provider = AiProvider {
        id: String::new(),
        name: input.name,
        base_url,
        protocol,
        models: Vec::new(),
    };
    list_models_for(&provider, key.as_deref())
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
    provider.models = normalize_models(models)?;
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

pub(crate) fn error_excerpt(body: &str) -> String {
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

struct ChatReply {
    message: Value,
    usage: Option<AiUsage>,
    reasoning: String,
}

fn post_json(
    url: &str,
    headers: &[(String, String)],
    body: &Value,
    timeout_secs: u64,
) -> AppResult<Value> {
    let payload = serde_json::to_vec(body)?;
    let response = http::request("POST", url, headers, Some(&payload), timeout_secs)?;
    let text = response.text();
    if !(200..300).contains(&response.status) {
        return Err(AppError::msg(crate::tr!(
            "AI 请求失败（{}）：{}",
            response.status,
            error_excerpt(&text)
        )));
    }
    serde_json::from_str(&text).map_err(|_| {
        AppError::msg(crate::tr!("AI 响应格式异常：{}", error_excerpt(&text)))
    })
}

fn openai_usage(value: Option<&Value>) -> Option<AiUsage> {
    let usage = value?;
    let prompt = usage
        .get("prompt_tokens")
        .or_else(|| usage.get("input_tokens"))
        .and_then(Value::as_u64)?;
    let completion = usage
        .get("completion_tokens")
        .or_else(|| usage.get("output_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let total = usage
        .get("total_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(prompt + completion);
    let cached = usage
        .pointer("/prompt_tokens_details/cached_tokens")
        .and_then(Value::as_u64)
        .or_else(|| usage.get("prompt_cache_hit_tokens").and_then(Value::as_u64))
        .or_else(|| usage.get("cached_tokens").and_then(Value::as_u64))
        .unwrap_or(0);
    Some(AiUsage {
        prompt_tokens: prompt,
        completion_tokens: completion,
        total_tokens: total,
        cached_tokens: cached.min(prompt),
    })
}

fn anthropic_usage(value: Option<&Value>) -> Option<AiUsage> {
    let usage = value?;
    let input = usage.get("input_tokens").and_then(Value::as_u64)?;
    let output = usage.get("output_tokens").and_then(Value::as_u64).unwrap_or(0);
    let cache_read = usage.get("cache_read_input_tokens").and_then(Value::as_u64).unwrap_or(0);
    let cache_created = usage
        .get("cache_creation_input_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let prompt = input + cache_read + cache_created;
    Some(AiUsage {
        prompt_tokens: prompt,
        completion_tokens: output,
        total_tokens: prompt + output,
        cached_tokens: cache_read.min(prompt),
    })
}

fn gemini_usage(value: Option<&Value>) -> Option<AiUsage> {
    let usage = value?;
    let prompt = usage.get("promptTokenCount").and_then(Value::as_u64)?;
    let completion = usage
        .get("candidatesTokenCount")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let total = usage
        .get("totalTokenCount")
        .and_then(Value::as_u64)
        .unwrap_or(prompt + completion);
    let cached = usage
        .get("cachedContentTokenCount")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    Some(AiUsage {
        prompt_tokens: prompt,
        completion_tokens: completion,
        total_tokens: total,
        cached_tokens: cached.min(prompt),
    })
}

fn openai_chat_completion(
    provider: &AiProvider,
    model: &AiModelInfo,
    key: Option<&str>,
    messages: &[Value],
    tools: Option<&[Value]>,
    temperature: Option<f64>,
    effort: &str,
) -> AppResult<ChatReply> {
    let url = format!("{}/chat/completions", provider.base_url.trim_end_matches('/'));
    let mut body = json!({
        "model": model.id,
        "messages": messages,
        "stream": false,
    });
    if let Some(tools) = tools.filter(|tools| !tools.is_empty()) {
        body["tools"] = json!(tools);
        body["tool_choice"] = json!("auto");
    }
    if let Some(temperature) = temperature.filter(|_| effort == "auto") {
        body["temperature"] = json!(temperature);
    }
    if effort != "auto" {
        body["reasoning_effort"] = json!(effort);
    }
    let mut headers: Vec<(String, String)> = vec![("Content-Type".into(), "application/json".into())];
    if let Some(key) = key {
        headers.push(("Authorization".into(), format!("Bearer {key}")));
    }
    let value = post_json(&url, &headers, &body, 180)?;
    let message = value
        .pointer("/choices/0/message")
        .cloned()
        .filter(|message| message.get("content").is_some() || message.get("tool_calls").is_some())
        .ok_or_else(|| {
            AppError::msg(crate::tr!("AI 响应格式异常：{}", error_excerpt(&value.to_string())))
        })?;
    let reasoning = message
        .get("reasoning_content")
        .or_else(|| message.get("reasoning"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    Ok(ChatReply {
        message,
        usage: openai_usage(value.get("usage")),
        reasoning,
    })
}

fn anthropic_thinking_budget(effort: &str) -> Option<u64> {
    match effort {
        "minimal" => Some(1024),
        "low" => Some(1024),
        "medium" => Some(4096),
        "high" => Some(8192),
        "xhigh" => Some(16384),
        "max" => Some(24576),
        _ => None,
    }
}

fn gemini_thinking_budget(effort: &str) -> Option<u64> {
    match effort {
        "none" => Some(0),
        "minimal" => Some(512),
        "low" => Some(1024),
        "medium" => Some(8192),
        "high" => Some(24576),
        "xhigh" | "max" => Some(32768),
        _ => None,
    }
}

fn anthropic_messages(messages: &[Value]) -> (String, Vec<Value>) {
    let mut system = String::new();
    let mut out: Vec<Value> = Vec::new();
    let mut tool_results: Vec<Value> = Vec::new();
    for message in messages {
        let role = message.get("role").and_then(Value::as_str).unwrap_or("");
        match role {
            "system" => {
                if let Some(text) = message.get("content").and_then(Value::as_str) {
                    if !text.trim().is_empty() {
                        if !system.is_empty() {
                            system.push_str("\n\n");
                        }
                        system.push_str(text);
                    }
                }
            }
            "tool" => {
                let id = message.get("tool_call_id").and_then(Value::as_str).unwrap_or("");
                let content = message.get("content").and_then(Value::as_str).unwrap_or("");
                tool_results.push(json!({
                    "type": "tool_result",
                    "tool_use_id": id,
                    "content": content,
                }));
            }
            "assistant" => {
                if !tool_results.is_empty() {
                    out.push(json!({"role": "user", "content": std::mem::take(&mut tool_results)}));
                }
                let mut blocks: Vec<Value> = Vec::new();
                if let Some(text) = message.get("content").and_then(Value::as_str) {
                    if !text.trim().is_empty() {
                        blocks.push(json!({"type": "text", "text": text}));
                    }
                }
                if let Some(calls) = message.get("tool_calls").and_then(Value::as_array) {
                    for call in calls {
                        let function = call.get("function").cloned().unwrap_or(Value::Null);
                        let name = function.get("name").and_then(Value::as_str).unwrap_or("");
                        let id = call.get("id").and_then(Value::as_str).unwrap_or("");
                        let arguments = function
                            .get("arguments")
                            .and_then(Value::as_str)
                            .unwrap_or("{}");
                        let input: Value = serde_json::from_str(arguments).unwrap_or_else(|_| json!({}));
                        blocks.push(json!({
                            "type": "tool_use",
                            "id": id,
                            "name": name,
                            "input": input,
                        }));
                    }
                }
                if blocks.is_empty() {
                    blocks.push(json!({"type": "text", "text": ""}));
                }
                out.push(json!({"role": "assistant", "content": blocks}));
            }
            "user" => {
                if !tool_results.is_empty() {
                    out.push(json!({"role": "user", "content": std::mem::take(&mut tool_results)}));
                }
                let content = match message.get("content") {
                    Some(Value::Array(parts)) => {
                        let mut blocks: Vec<Value> = Vec::new();
                        for part in parts {
                            match part.get("type").and_then(Value::as_str).unwrap_or("") {
                                "text" => {
                                    if let Some(text) = part.get("text").and_then(Value::as_str) {
                                        if !text.trim().is_empty() {
                                            blocks.push(json!({"type": "text", "text": text}));
                                        }
                                    }
                                }
                                "image_url" => {
                                    if let Some(url) = part.pointer("/image_url/url").and_then(Value::as_str) {
                                        if let Ok(image) = parse_image_data_url(url) {
                                            blocks.push(json!({
                                                "type": "image",
                                                "source": {
                                                    "type": "base64",
                                                    "media_type": image.media_type,
                                                    "data": image.data,
                                                }
                                            }));
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                        if blocks.is_empty() {
                            json!("")
                        } else {
                            Value::Array(blocks)
                        }
                    }
                    Some(other) => other.clone(),
                    None => json!(""),
                };
                out.push(json!({"role": "user", "content": content}));
            }
            _ => {}
        }
    }
    if !tool_results.is_empty() {
        out.push(json!({"role": "user", "content": tool_results}));
    }
    (system, out)
}

fn anthropic_tools(tools: &[Value]) -> Vec<Value> {
    tools
        .iter()
        .filter_map(|tool| {
            let function = tool.get("function")?;
            let name = function.get("name").and_then(Value::as_str)?;
            let mut input_schema = function
                .get("parameters")
                .cloned()
                .unwrap_or_else(|| json!({"type": "object"}));
            if input_schema.get("type").is_none() {
                input_schema["type"] = json!("object");
            }
            Some(json!({
                "name": name,
                "description": function.get("description").cloned().unwrap_or_else(|| json!("")),
                "input_schema": input_schema,
            }))
        })
        .collect()
}

fn anthropic_chat_completion(
    provider: &AiProvider,
    model: &AiModelInfo,
    key: Option<&str>,
    messages: &[Value],
    tools: Option<&[Value]>,
    temperature: Option<f64>,
    effort: &str,
) -> AppResult<ChatReply> {
    let (system, converted) = anthropic_messages(messages);
    let budget = anthropic_thinking_budget(effort);
    let mut max_tokens = model
        .max_output
        .map(|value| value.clamp(256, 16_000))
        .unwrap_or(8192);
    if let Some(budget) = budget {
        max_tokens = max_tokens.max(budget + 2048).min(32_000);
    }
    let mut body = json!({
        "model": model.id,
        "max_tokens": max_tokens,
        "messages": converted,
    });
    if !system.is_empty() {
        body["system"] = json!(system);
    }
    if let Some(budget) = budget {
        body["thinking"] = json!({"type": "enabled", "budget_tokens": budget});
    }
    if let Some(tools) = tools.filter(|tools| !tools.is_empty()) {
        body["tools"] = json!(anthropic_tools(tools));
    }
    if let Some(temperature) = temperature.filter(|_| budget.is_none()) {
        body["temperature"] = json!(temperature);
    }
    let url = format!("{}/messages", anthropic_base(&provider.base_url));
    let mut headers: Vec<(String, String)> = vec![
        ("Content-Type".into(), "application/json".into()),
        ("anthropic-version".into(), "2023-06-01".into()),
    ];
    if let Some(key) = key {
        headers.push(("x-api-key".into(), key.to_string()));
    }
    let value = post_json(&url, &headers, &body, 180)?;
    let mut texts: Vec<String> = Vec::new();
    let mut thinking: Vec<String> = Vec::new();
    let mut tool_calls: Vec<Value> = Vec::new();
    if let Some(blocks) = value.get("content").and_then(Value::as_array) {
        for (index, block) in blocks.iter().enumerate() {
            match block.get("type").and_then(Value::as_str) {
                Some("text") => {
                    if let Some(text) = block.get("text").and_then(Value::as_str) {
                        texts.push(text.to_string());
                    }
                }
                Some("thinking") => {
                    if let Some(text) = block.get("thinking").and_then(Value::as_str) {
                        if !text.is_empty() {
                            thinking.push(text.to_string());
                        }
                    }
                }
                Some("tool_use") => {
                    let name = block.get("name").and_then(Value::as_str).unwrap_or("");
                    if name.is_empty() {
                        continue;
                    }
                    let id = block
                        .get("id")
                        .and_then(Value::as_str)
                        .filter(|value| !value.is_empty())
                        .map(str::to_string)
                        .unwrap_or_else(|| format!("call_{index}"));
                    let input = block.get("input").cloned().unwrap_or_else(|| json!({}));
                    tool_calls.push(json!({
                        "id": id,
                        "type": "function",
                        "function": {"name": name, "arguments": input.to_string()},
                    }));
                }
                _ => {}
            }
        }
    }
    let mut message = json!({"role": "assistant", "content": texts.join("")});
    if !tool_calls.is_empty() {
        message["tool_calls"] = json!(tool_calls);
    }
    Ok(ChatReply {
        message,
        usage: anthropic_usage(value.get("usage")),
        reasoning: thinking.join("\n\n"),
    })
}

fn sanitize_gemini_schema(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.remove("additionalProperties");
            for item in map.values_mut() {
                sanitize_gemini_schema(item);
            }
        }
        Value::Array(items) => {
            for item in items {
                sanitize_gemini_schema(item);
            }
        }
        _ => {}
    }
}

fn gemini_tools(tools: &[Value]) -> Value {
    let declarations: Vec<Value> = tools
        .iter()
        .filter_map(|tool| {
            let function = tool.get("function")?;
            let name = function.get("name").and_then(Value::as_str)?;
            let mut parameters = function
                .get("parameters")
                .cloned()
                .unwrap_or_else(|| json!({"type": "object"}));
            sanitize_gemini_schema(&mut parameters);
            Some(json!({
                "name": name,
                "description": function.get("description").cloned().unwrap_or_else(|| json!("")),
                "parameters": parameters,
            }))
        })
        .collect();
    json!([{ "functionDeclarations": declarations }])
}

fn gemini_contents(messages: &[Value]) -> (String, Vec<Value>) {
    let mut system = String::new();
    let mut contents: Vec<Value> = Vec::new();
    let mut pending_parts: Vec<Value> = Vec::new();
    let mut tool_names: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for message in messages {
        let role = message.get("role").and_then(Value::as_str).unwrap_or("");
        match role {
            "system" => {
                if let Some(text) = message.get("content").and_then(Value::as_str) {
                    if !text.trim().is_empty() {
                        if !system.is_empty() {
                            system.push_str("\n\n");
                        }
                        system.push_str(text);
                    }
                }
            }
            "tool" => {
                let id = message.get("tool_call_id").and_then(Value::as_str).unwrap_or("");
                let name = tool_names
                    .get(id)
                    .cloned()
                    .unwrap_or_else(|| id.to_string());
                let content = message.get("content").and_then(Value::as_str).unwrap_or("");
                let parsed: Value = serde_json::from_str(content)
                    .unwrap_or_else(|_| json!({"result": content}));
                let response = if parsed.is_object() {
                    parsed
                } else {
                    json!({"result": parsed})
                };
                pending_parts.push(json!({
                    "functionResponse": {"name": name, "response": response}
                }));
            }
            "assistant" => {
                if !pending_parts.is_empty() {
                    contents.push(json!({"role": "user", "parts": std::mem::take(&mut pending_parts)}));
                }
                let mut parts: Vec<Value> = Vec::new();
                if let Some(text) = message.get("content").and_then(Value::as_str) {
                    if !text.trim().is_empty() {
                        parts.push(json!({"text": text}));
                    }
                }
                if let Some(calls) = message.get("tool_calls").and_then(Value::as_array) {
                    for call in calls {
                        let function = call.get("function").cloned().unwrap_or(Value::Null);
                        let name = function.get("name").and_then(Value::as_str).unwrap_or("");
                        let id = call.get("id").and_then(Value::as_str).unwrap_or("");
                        let arguments = function
                            .get("arguments")
                            .and_then(Value::as_str)
                            .unwrap_or("{}");
                        let args: Value = serde_json::from_str(arguments).unwrap_or_else(|_| json!({}));
                        tool_names.insert(id.to_string(), name.to_string());
                        parts.push(json!({"functionCall": {"name": name, "args": args}}));
                    }
                }
                if parts.is_empty() {
                    parts.push(json!({"text": ""}));
                }
                contents.push(json!({"role": "model", "parts": parts}));
            }
            "user" => {
                if !pending_parts.is_empty() {
                    contents.push(json!({"role": "user", "parts": std::mem::take(&mut pending_parts)}));
                }
                let mut parts: Vec<Value> = Vec::new();
                match message.get("content") {
                    Some(Value::Array(items)) => {
                        for item in items {
                            match item.get("type").and_then(Value::as_str).unwrap_or("") {
                                "text" => {
                                    if let Some(text) = item.get("text").and_then(Value::as_str) {
                                        if !text.is_empty() {
                                            parts.push(json!({"text": text}));
                                        }
                                    }
                                }
                                "image_url" => {
                                    if let Some(url) = item.pointer("/image_url/url").and_then(Value::as_str) {
                                        if let Ok(image) = parse_image_data_url(url) {
                                            parts.push(json!({
                                                "inlineData": {
                                                    "mimeType": image.media_type,
                                                    "data": image.data,
                                                }
                                            }));
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    _ => {
                        let text = message.get("content").and_then(Value::as_str).unwrap_or("");
                        parts.push(json!({"text": text}));
                    }
                }
                if parts.is_empty() {
                    parts.push(json!({"text": ""}));
                }
                contents.push(json!({"role": "user", "parts": parts}));
            }
            _ => {}
        }
    }
    if !pending_parts.is_empty() {
        contents.push(json!({"role": "user", "parts": pending_parts}));
    }
    (system, contents)
}

fn gemini_chat_completion(
    provider: &AiProvider,
    model: &AiModelInfo,
    key: Option<&str>,
    messages: &[Value],
    tools: Option<&[Value]>,
    temperature: Option<f64>,
    effort: &str,
) -> AppResult<ChatReply> {
    let (system, contents) = gemini_contents(messages);
    let mut body = json!({"contents": contents});
    if !system.is_empty() {
        body["systemInstruction"] = json!({"parts": [{"text": system}]});
    }
    let mut generation = serde_json::Map::new();
    if let Some(temperature) = temperature {
        generation.insert("temperature".into(), json!(temperature));
    }
    if let Some(budget) = gemini_thinking_budget(effort) {
        generation.insert(
            "thinkingConfig".into(),
            json!({"thinkingBudget": budget, "includeThoughts": true}),
        );
    }
    if !generation.is_empty() {
        body["generationConfig"] = Value::Object(generation);
    }
    if let Some(tools) = tools.filter(|tools| !tools.is_empty()) {
        body["tools"] = gemini_tools(tools);
        body["toolConfig"] = json!({"functionCallingConfig": {"mode": "AUTO"}});
    }
    let url = format!(
        "{}/models/{}:generateContent",
        gemini_base(&provider.base_url),
        model.id
    );
    let mut headers: Vec<(String, String)> = vec![("Content-Type".into(), "application/json".into())];
    if let Some(key) = key {
        headers.push(("x-goog-api-key".into(), key.to_string()));
    }
    let value = post_json(&url, &headers, &body, 180)?;
    let parts = value
        .pointer("/candidates/0/content/parts")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut texts: Vec<String> = Vec::new();
    let mut thinking: Vec<String> = Vec::new();
    let mut tool_calls: Vec<Value> = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        if let Some(text) = part.get("text").and_then(Value::as_str) {
            if part.get("thought").and_then(Value::as_bool).unwrap_or(false) {
                if !text.is_empty() {
                    thinking.push(text.to_string());
                }
            } else {
                texts.push(text.to_string());
            }
        }
        if let Some(call) = part.get("functionCall") {
            let name = call.get("name").and_then(Value::as_str).unwrap_or("");
            if name.is_empty() {
                continue;
            }
            let args = call.get("args").cloned().unwrap_or_else(|| json!({}));
            tool_calls.push(json!({
                "id": format!("call_{index}"),
                "type": "function",
                "function": {"name": name, "arguments": args.to_string()},
            }));
        }
    }
    let mut message = json!({"role": "assistant", "content": texts.join("")});
    if !tool_calls.is_empty() {
        message["tool_calls"] = json!(tool_calls);
    }
    Ok(ChatReply {
        message,
        usage: gemini_usage(value.get("usageMetadata")),
        reasoning: thinking.join("\n\n"),
    })
}

fn chat_completion(
    root: &Path,
    reference: &str,
    messages: &[Value],
    tools: Option<&[Value]>,
    temperature: Option<f64>,
) -> AppResult<ChatReply> {
    let config = load_config(root);
    let (provider, model) = find_model(&config, reference)?;
    let key = provider_key(root, &provider.id);
    let protocol = if provider.protocol.is_empty() {
        "openai"
    } else {
        provider.protocol.as_str()
    };
    let configured_effort = thinking_effort_of(&config);
    let effort = thinking_effort_for_model(model, &configured_effort);
    match protocol {
        "anthropic" => anthropic_chat_completion(
            provider,
            model,
            key.as_deref(),
            messages,
            tools,
            temperature,
            &effort,
        ),
        "gemini" => gemini_chat_completion(
            provider,
            model,
            key.as_deref(),
            messages,
            tools,
            temperature,
            &effort,
        ),
        _ => openai_chat_completion(
            provider,
            model,
            key.as_deref(),
            messages,
            tools,
            temperature,
            &effort,
        ),
    }
}

fn openai_chat_completion_stream(
    provider: &AiProvider,
    model: &AiModelInfo,
    key: Option<&str>,
    messages: &[Value],
    tools: Option<&[Value]>,
    temperature: Option<f64>,
    effort: &str,
    on_event: &mut dyn FnMut(AiStreamEvent),
) -> AppResult<ChatReply> {
    let url = format!("{}/chat/completions", provider.base_url.trim_end_matches('/'));
    let mut headers: Vec<(String, String)> = vec![("Content-Type".into(), "application/json".into())];
    if let Some(key) = key {
        headers.push(("Authorization".into(), format!("Bearer {key}")));
    }
    let mut attempt = 0;
    loop {
        attempt += 1;
        let mut body = json!({
            "model": model.id,
            "messages": messages,
            "stream": true,
        });
        if attempt == 1 {
            body["stream_options"] = json!({"include_usage": true});
        }
        if let Some(tools) = tools.filter(|tools| !tools.is_empty()) {
            body["tools"] = json!(tools);
            body["tool_choice"] = json!("auto");
        }
        if let Some(temperature) = temperature.filter(|_| effort == "auto") {
            body["temperature"] = json!(temperature);
        }
        if effort != "auto" {
            body["reasoning_effort"] = json!(effort);
        }
        let payload = serde_json::to_vec(&body)?;
        let mut content = String::new();
        let mut reasoning = String::new();
        let mut calls: BTreeMap<usize, (String, String, String)> = BTreeMap::new();
        let mut usage: Option<AiUsage> = None;
        let mut stream_error: Option<String> = None;
        let mut emitted = false;
        let result = http::stream_sse(&url, &headers, &payload, 180, |line| {
            let Some(data) = line.trim().strip_prefix("data:") else {
                return;
            };
            let data = data.trim();
            if data.is_empty() || data == "[DONE]" {
                return;
            }
            let Ok(value) = serde_json::from_str::<Value>(data) else {
                return;
            };
            if let Some(error) = value.get("error") {
                stream_error = Some(error_excerpt(&error.to_string()));
                return;
            }
            if let Some(chunk_usage) = value.get("usage").filter(|value| value.is_object()) {
                if let Some(parsed) = openai_usage(Some(chunk_usage)) {
                    usage = Some(parsed);
                }
            }
            let Some(delta) = value.pointer("/choices/0/delta") else {
                return;
            };
            if let Some(text) = delta
                .get("content")
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
            {
                content.push_str(text);
                emitted = true;
                on_event(AiStreamEvent::Content(text.to_string()));
            }
            if let Some(text) = delta
                .get("reasoning_content")
                .or_else(|| delta.get("reasoning"))
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
            {
                reasoning.push_str(text);
                emitted = true;
                on_event(AiStreamEvent::Reasoning(text.to_string()));
            }
            if let Some(items) = delta.get("tool_calls").and_then(Value::as_array) {
                for item in items {
                    let index = item.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                    let entry = calls
                        .entry(index)
                        .or_insert_with(|| (String::new(), String::new(), String::new()));
                    if let Some(id) = item.get("id").and_then(Value::as_str).filter(|value| !value.is_empty()) {
                        entry.0 = id.to_string();
                    }
                    if let Some(function) = item.get("function") {
                        if let Some(name) = function.get("name").and_then(Value::as_str).filter(|value| !value.is_empty()) {
                            entry.1.push_str(name);
                        }
                        if let Some(arguments) = function.get("arguments").and_then(Value::as_str) {
                            entry.2.push_str(arguments);
                        }
                    }
                }
            }
        });
        if let Err(error) = result {
            // 部分兼容端点不接受 stream_options：在尚未输出任何内容时去掉它重试一次。
            if attempt == 1 && !emitted {
                continue;
            }
            return Err(error);
        }
        if let Some(message) = stream_error {
            return Err(AppError::msg(crate::tr!("AI 请求失败：{}", message)));
        }
        let tool_calls: Vec<Value> = calls
            .into_values()
            .enumerate()
            .filter(|(_, (_, name, _))| !name.is_empty())
            .map(|(index, (id, name, arguments))| {
                json!({
                    "id": if id.is_empty() { format!("call_{index}") } else { id },
                    "type": "function",
                    "function": {
                        "name": name,
                        "arguments": if arguments.is_empty() { "{}".to_string() } else { arguments },
                    },
                })
            })
            .collect();
        if content.is_empty() && tool_calls.is_empty() {
            if attempt == 1 {
                continue;
            }
            return openai_chat_completion(
                provider,
                model,
                key,
                messages,
                tools,
                temperature,
                effort,
            );
        }
        let mut message = json!({"role": "assistant", "content": content});
        if !tool_calls.is_empty() {
            message["tool_calls"] = json!(tool_calls);
        }
        return Ok(ChatReply {
            message,
            usage,
            reasoning,
        });
    }
}

fn anthropic_chat_completion_stream(
    provider: &AiProvider,
    model: &AiModelInfo,
    key: Option<&str>,
    messages: &[Value],
    tools: Option<&[Value]>,
    temperature: Option<f64>,
    effort: &str,
    on_event: &mut dyn FnMut(AiStreamEvent),
) -> AppResult<ChatReply> {
    let (system, converted) = anthropic_messages(messages);
    let budget = anthropic_thinking_budget(effort);
    let mut max_tokens = model
        .max_output
        .map(|value| value.clamp(256, 16_000))
        .unwrap_or(8192);
    if let Some(budget) = budget {
        max_tokens = max_tokens.max(budget + 2048).min(32_000);
    }
    let mut body = json!({
        "model": model.id,
        "max_tokens": max_tokens,
        "messages": converted,
        "stream": true,
    });
    if !system.is_empty() {
        body["system"] = json!(system);
    }
    if let Some(budget) = budget {
        body["thinking"] = json!({"type": "enabled", "budget_tokens": budget});
    }
    if let Some(tools) = tools.filter(|tools| !tools.is_empty()) {
        body["tools"] = json!(anthropic_tools(tools));
    }
    if let Some(temperature) = temperature.filter(|_| budget.is_none()) {
        body["temperature"] = json!(temperature);
    }
    let url = format!("{}/messages", anthropic_base(&provider.base_url));
    let mut headers: Vec<(String, String)> = vec![
        ("Content-Type".into(), "application/json".into()),
        ("anthropic-version".into(), "2023-06-01".into()),
    ];
    if let Some(key) = key {
        headers.push(("x-api-key".into(), key.to_string()));
    }
    let payload = serde_json::to_vec(&body)?;
    let mut content = String::new();
    let mut reasoning = String::new();
    let mut tool_blocks: BTreeMap<usize, (String, String, String)> = BTreeMap::new();
    let mut start_usage: Option<Value> = None;
    let mut output_tokens: u64 = 0;
    let mut stream_error: Option<String> = None;
    http::stream_sse(&url, &headers, &payload, 180, |line| {
        let Some(data) = line.trim().strip_prefix("data:") else {
            return;
        };
        let Ok(value) = serde_json::from_str::<Value>(data.trim()) else {
            return;
        };
        match value.get("type").and_then(Value::as_str).unwrap_or("") {
            "message_start" => {
                start_usage = value.pointer("/message/usage").cloned();
            }
            "content_block_start" => {
                let index = value.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                let block = value.get("content_block").cloned().unwrap_or(Value::Null);
                match block.get("type").and_then(Value::as_str).unwrap_or("") {
                    "tool_use" => {
                        let id = block.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                        let name = block.get("name").and_then(Value::as_str).unwrap_or("").to_string();
                        tool_blocks.insert(index, (id, name, String::new()));
                    }
                    "text" => {
                        if let Some(text) = block.get("text").and_then(Value::as_str).filter(|text| !text.is_empty()) {
                            content.push_str(text);
                            on_event(AiStreamEvent::Content(text.to_string()));
                        }
                    }
                    "thinking" => {
                        if let Some(text) = block.get("thinking").and_then(Value::as_str).filter(|text| !text.is_empty()) {
                            reasoning.push_str(text);
                            on_event(AiStreamEvent::Reasoning(text.to_string()));
                        }
                    }
                    _ => {}
                }
            }
            "content_block_delta" => {
                let index = value.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                let delta = value.get("delta").cloned().unwrap_or(Value::Null);
                match delta.get("type").and_then(Value::as_str).unwrap_or("") {
                    "text_delta" => {
                        if let Some(text) = delta.get("text").and_then(Value::as_str).filter(|text| !text.is_empty()) {
                            content.push_str(text);
                            on_event(AiStreamEvent::Content(text.to_string()));
                        }
                    }
                    "thinking_delta" => {
                        if let Some(text) = delta.get("thinking").and_then(Value::as_str).filter(|text| !text.is_empty()) {
                            reasoning.push_str(text);
                            on_event(AiStreamEvent::Reasoning(text.to_string()));
                        }
                    }
                    "input_json_delta" => {
                        if let Some(fragment) = delta.get("partial_json").and_then(Value::as_str) {
                            if let Some(entry) = tool_blocks.get_mut(&index) {
                                entry.2.push_str(fragment);
                            }
                        }
                    }
                    _ => {}
                }
            }
            "message_delta" => {
                if let Some(tokens) = value.pointer("/usage/output_tokens").and_then(Value::as_u64) {
                    output_tokens = tokens;
                }
            }
            "error" => {
                let message = value
                    .pointer("/error/message")
                    .and_then(Value::as_str)
                    .unwrap_or("Anthropic stream error");
                stream_error = Some(message.to_string());
            }
            _ => {}
        }
    })?;
    if let Some(message) = stream_error {
        return Err(AppError::msg(crate::tr!("AI 请求失败：{}", message)));
    }
    let usage = start_usage.as_ref().and_then(|usage| {
        let input = usage.get("input_tokens").and_then(Value::as_u64)?;
        let cache_read = usage.get("cache_read_input_tokens").and_then(Value::as_u64).unwrap_or(0);
        let cache_created = usage.get("cache_creation_input_tokens").and_then(Value::as_u64).unwrap_or(0);
        let prompt = input + cache_read + cache_created;
        Some(AiUsage {
            prompt_tokens: prompt,
            completion_tokens: output_tokens,
            total_tokens: prompt + output_tokens,
            cached_tokens: cache_read.min(prompt),
        })
    });
    let tool_calls: Vec<Value> = tool_blocks
        .into_values()
        .enumerate()
        .filter(|(_, (_, name, _))| !name.is_empty())
        .map(|(index, (id, name, arguments))| {
            json!({
                "id": if id.is_empty() { format!("call_{index}") } else { id },
                "type": "function",
                "function": {
                    "name": name,
                    "arguments": if arguments.is_empty() { "{}".to_string() } else { arguments },
                },
            })
        })
        .collect();
    if content.is_empty() && tool_calls.is_empty() {
        return Err(AppError::msg(crate::tr!("AI 返回了空响应")));
    }
    let mut message = json!({"role": "assistant", "content": content});
    if !tool_calls.is_empty() {
        message["tool_calls"] = json!(tool_calls);
    }
    Ok(ChatReply {
        message,
        usage,
        reasoning,
    })
}

fn gemini_chat_completion_stream(
    provider: &AiProvider,
    model: &AiModelInfo,
    key: Option<&str>,
    messages: &[Value],
    tools: Option<&[Value]>,
    temperature: Option<f64>,
    effort: &str,
    on_event: &mut dyn FnMut(AiStreamEvent),
) -> AppResult<ChatReply> {
    let (system, contents) = gemini_contents(messages);
    let mut body = json!({"contents": contents});
    if !system.is_empty() {
        body["systemInstruction"] = json!({"parts": [{"text": system}]});
    }
    let mut generation = serde_json::Map::new();
    if let Some(temperature) = temperature {
        generation.insert("temperature".into(), json!(temperature));
    }
    if let Some(budget) = gemini_thinking_budget(effort) {
        generation.insert(
            "thinkingConfig".into(),
            json!({"thinkingBudget": budget, "includeThoughts": true}),
        );
    }
    if !generation.is_empty() {
        body["generationConfig"] = Value::Object(generation);
    }
    if let Some(tools) = tools.filter(|tools| !tools.is_empty()) {
        body["tools"] = gemini_tools(tools);
        body["toolConfig"] = json!({"functionCallingConfig": {"mode": "AUTO"}});
    }
    let url = format!(
        "{}/models/{}:streamGenerateContent?alt=sse",
        gemini_base(&provider.base_url),
        model.id
    );
    let mut headers: Vec<(String, String)> = vec![("Content-Type".into(), "application/json".into())];
    if let Some(key) = key {
        headers.push(("x-goog-api-key".into(), key.to_string()));
    }
    let payload = serde_json::to_vec(&body)?;
    let mut content = String::new();
    let mut reasoning = String::new();
    let mut tool_calls: Vec<Value> = Vec::new();
    let mut usage: Option<AiUsage> = None;
    let mut stream_error: Option<String> = None;
    http::stream_sse(&url, &headers, &payload, 180, |line| {
        let Some(data) = line.trim().strip_prefix("data:") else {
            return;
        };
        let data = data.trim();
        if data.is_empty() || data == "[DONE]" {
            return;
        }
        let Ok(value) = serde_json::from_str::<Value>(data) else {
            return;
        };
        if let Some(error) = value.get("error") {
            stream_error = Some(error_excerpt(&error.to_string()));
            return;
        }
        if let Some(chunk_usage) = value.get("usageMetadata") {
            if let Some(parsed) = gemini_usage(Some(chunk_usage)) {
                usage = Some(parsed);
            }
        }
        let Some(parts) = value
            .pointer("/candidates/0/content/parts")
            .and_then(Value::as_array)
        else {
            return;
        };
        for part in parts {
            if let Some(text) = part.get("text").and_then(Value::as_str).filter(|text| !text.is_empty()) {
                if part.get("thought").and_then(Value::as_bool).unwrap_or(false) {
                    reasoning.push_str(text);
                    on_event(AiStreamEvent::Reasoning(text.to_string()));
                } else {
                    content.push_str(text);
                    on_event(AiStreamEvent::Content(text.to_string()));
                }
            }
            if let Some(call) = part.get("functionCall") {
                let name = call.get("name").and_then(Value::as_str).unwrap_or("");
                if name.is_empty() {
                    continue;
                }
                let args = call.get("args").cloned().unwrap_or_else(|| json!({}));
                tool_calls.push(json!({
                    "id": format!("call_{}", tool_calls.len()),
                    "type": "function",
                    "function": {"name": name, "arguments": args.to_string()},
                }));
            }
        }
    })?;
    if let Some(message) = stream_error {
        return Err(AppError::msg(crate::tr!("AI 请求失败：{}", message)));
    }
    if content.is_empty() && tool_calls.is_empty() {
        return Err(AppError::msg(crate::tr!("AI 返回了空响应")));
    }
    let mut message = json!({"role": "assistant", "content": content});
    if !tool_calls.is_empty() {
        message["tool_calls"] = json!(tool_calls);
    }
    Ok(ChatReply {
        message,
        usage,
        reasoning,
    })
}

fn chat_completion_stream(
    root: &Path,
    reference: &str,
    messages: &[Value],
    tools: Option<&[Value]>,
    temperature: Option<f64>,
    on_event: &mut dyn FnMut(AiStreamEvent),
) -> AppResult<ChatReply> {
    let config = load_config(root);
    let (provider, model) = find_model(&config, reference)?;
    let key = provider_key(root, &provider.id);
    let protocol = if provider.protocol.is_empty() {
        "openai"
    } else {
        provider.protocol.as_str()
    };
    let configured_effort = thinking_effort_of(&config);
    let effort = thinking_effort_for_model(model, &configured_effort);
    match protocol {
        "anthropic" => anthropic_chat_completion_stream(
            provider,
            model,
            key.as_deref(),
            messages,
            tools,
            temperature,
            &effort,
            on_event,
        ),
        "gemini" => gemini_chat_completion_stream(
            provider,
            model,
            key.as_deref(),
            messages,
            tools,
            temperature,
            &effort,
            on_event,
        ),
        _ => openai_chat_completion_stream(
            provider,
            model,
            key.as_deref(),
            messages,
            tools,
            temperature,
            &effort,
            on_event,
        ),
    }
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
                "description": "读取 Mod 浏览设置：翻译开关、翻译引擎、目标语言、AI 翻译模型、AI 推荐模型、自动翻译等。",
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
                        "sort": { "type": "string", "enum": ["endorsements", "downloads", "updated", "new"], "description": "排序，默认 endorsements" },
                        "includeAdult": { "type": "boolean", "description": "是否包含成人内容；用户明确要求成人/NSFW Mod 时传 true" }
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
                "description": "修改 Mod 浏览设置：翻译开关、翻译引擎（microsoft/deepl/ai）、目标语言（app/zh-Hans/en-US/ja/ko）、AI 翻译模型、AI 推荐模型（模型引用）、自动翻译列表/详情、下载后自动启用。只传需要修改的字段。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "translationEnabled": { "type": "boolean" },
                        "translationEngine": { "type": "string", "enum": ["microsoft", "deepl", "ai"] },
                        "translationTarget": { "type": "string", "enum": ["app", "zh-Hans", "en-US", "ja", "ko"] },
                        "translationModel": { "type": "string", "description": "供应商ID::模型ID 形式的模型引用，空字符串表示清除" },
                        "recommendModel": { "type": "string", "description": "AI 推荐使用的模型引用，供应商ID::模型ID，空字符串表示清除" },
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
                let include_adult = arg_bool(args, "includeAdult").unwrap_or(false);
                let result = crate::nexus::search_mods(
                    self.root,
                    &query,
                    &sort,
                    1,
                    limit,
                    include_adult,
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
                if args.get("recommendModel").is_some() {
                    match arg_str(args, "recommendModel") {
                        Some(reference) if !reference.trim().is_empty() => {
                            let ai_config = load_config(self.root);
                            find_model(&ai_config, reference.trim())?;
                            config.recommend_model = Some(reference.trim().to_string());
                        }
                        _ => config.recommend_model = None,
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
    mut on_event: Option<&mut dyn FnMut(AiStreamEvent)>,
) -> AppResult<(String, Vec<String>, Option<AiUsage>, String)> {
    let mut summaries = Vec::new();
    let mut usage: Option<AiUsage> = None;
    let mut reasoning_all = String::new();
    for round in 0..8 {
        if round > 0 {
            if let Some(callback) = on_event.as_deref_mut() {
                callback(AiStreamEvent::Reset);
            }
        }
        let reply = match on_event.as_deref_mut() {
            Some(callback) => chat_completion_stream(root, reference, &working, Some(tools), None, callback)?,
            None => chat_completion(root, reference, &working, Some(tools), None)?,
        };
        usage = reply.usage;
        if !reply.reasoning.trim().is_empty() {
            if !reasoning_all.is_empty() {
                reasoning_all.push_str("\n\n");
            }
            reasoning_all.push_str(reply.reasoning.trim());
        }
        let message = reply.message;
        let content = extract_text(message.get("content").unwrap_or(&Value::Null));
        let calls = parse_tool_calls(&message);
        if calls.is_empty() {
            return Ok((content, summaries, usage, reasoning_all));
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
            if let Some(callback) = on_event.as_deref_mut() {
                callback(AiStreamEvent::Tool(describe_tool(&call.name, &args)));
            }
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
        .filter(|message| !message.content.trim().is_empty() || !message.images.is_empty())
        .map(|message| {
            if message.role == "user" && !message.images.is_empty() {
                user_message_with_images(&message.content, &message.images)
            } else {
                json!({"role": message.role, "content": message.content})
            }
        })
        .collect()
}

const MAX_IMAGES_PER_MESSAGE: usize = 4;
const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;

/// 解析前端发来的图片 data URL（`data:image/png;base64,...`）并校验格式、大小与 base64。
fn parse_image_data_url(input: &str) -> AppResult<AiImageAttachment> {
    let trimmed = input.trim();
    let Some(rest) = trimmed.strip_prefix("data:") else {
        return Err(AppError::msg(crate::tr!("图片数据无效")));
    };
    let Some((meta, data)) = rest.split_once(',') else {
        return Err(AppError::msg(crate::tr!("图片数据无效")));
    };
    let Some(media_type) = meta.trim().strip_suffix(";base64") else {
        return Err(AppError::msg(crate::tr!("图片数据无效")));
    };
    let media_type = match media_type.trim().to_ascii_lowercase().as_str() {
        "image/png" => "image/png",
        "image/jpeg" | "image/jpg" => "image/jpeg",
        "image/webp" => "image/webp",
        "image/gif" => "image/gif",
        other => {
            return Err(AppError::msg(crate::tr!("不支持的图片格式：{}", other)));
        }
    };
    let data: String = data.chars().filter(|ch| !ch.is_whitespace()).collect();
    if data.is_empty() {
        return Err(AppError::msg(crate::tr!("图片数据无效")));
    }
    if data.len() > MAX_IMAGE_BYTES.div_ceil(3) * 4 {
        return Err(AppError::msg(crate::tr!(
            "图片过大，单张图片不能超过 {} MB",
            MAX_IMAGE_BYTES / (1024 * 1024)
        )));
    }
    use base64::Engine as _;
    if base64::engine::general_purpose::STANDARD
        .decode(data.as_bytes())
        .is_err()
    {
        return Err(AppError::msg(crate::tr!("图片数据无效")));
    }
    Ok(AiImageAttachment {
        media_type: media_type.to_string(),
        data,
    })
}

fn image_data_url(image: &AiImageAttachment) -> String {
    format!("data:{};base64,{}", image.media_type, image.data)
}

/// 内部统一使用 OpenAI 多模态格式表示带图片的用户消息，Anthropic / Gemini
/// 在各自转换函数里再改写成对应的图片块。
fn user_message_with_images(text: &str, images: &[AiImageAttachment]) -> Value {
    if images.is_empty() {
        return json!({"role": "user", "content": text});
    }
    let mut parts: Vec<Value> = Vec::new();
    if !text.trim().is_empty() {
        parts.push(json!({"type": "text", "text": text}));
    }
    for image in images {
        parts.push(json!({
            "type": "image_url",
            "image_url": {"url": image_data_url(image)}
        }));
    }
    json!({"role": "user", "content": parts})
}

fn system_message() -> Value {
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M");
    json!({"role": "system", "content": format!("{SYSTEM_PROMPT}\n当前时间：{now}（本地时间）。")})
}

fn send_message_inner(
    root: &Path,
    conversation_id: Option<&str>,
    reference: &str,
    text: &str,
    images: &[String],
    stream: bool,
    mut on_event: Option<&mut dyn FnMut(AiStreamEvent)>,
) -> AppResult<AiChatResult> {
    let message = text.trim();
    if images.len() > MAX_IMAGES_PER_MESSAGE {
        return Err(AppError::msg(crate::tr!(
            "最多只能附加 {} 张图片",
            MAX_IMAGES_PER_MESSAGE
        )));
    }
    let attachments: Vec<AiImageAttachment> = images
        .iter()
        .map(|input| parse_image_data_url(input))
        .collect::<AppResult<Vec<_>>>()?;
    if message.is_empty() && attachments.is_empty() {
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
            title: conversation_title(if message.is_empty() { "图片" } else { message }),
            created_at: now,
            updated_at: now,
            model: reference.to_string(),
            messages: Vec::new(),
        },
    };
    let mut working = vec![system_message()];
    working.extend(history_messages(&conversation));
    working.push(user_message_with_images(message, &attachments));
    let mut found = BTreeMap::new();
    let callback: Option<&mut dyn FnMut(AiStreamEvent)> = if stream { on_event } else { None };
    let (reply, tool_summaries, usage, reasoning) = run_tool_loop(
        root,
        reference,
        working,
        &tool_definitions(),
        &mut found,
        callback,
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
        reasoning: String::new(),
        usage: None,
        images: attachments.clone(),
    });
    conversation.messages.push(AiChatMessage {
        id: new_id("m"),
        role: "assistant".to_string(),
        content: reply.clone(),
        created_at: finished,
        model: Some(reference.to_string()),
        tool_summary: tool_summaries.clone(),
        reasoning: reasoning.clone(),
        usage: usage.clone(),
        images: Vec::new(),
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
        usage,
    })
}

pub fn send_message(
    root: &Path,
    conversation_id: Option<&str>,
    reference: &str,
    text: &str,
    images: &[String],
) -> AppResult<AiChatResult> {
    send_message_inner(root, conversation_id, reference, text, images, false, None)
}

/// Same as `send_message`, but streams content and reasoning through `on_event`.
pub fn send_message_stream(
    root: &Path,
    conversation_id: Option<&str>,
    reference: &str,
    text: &str,
    images: &[String],
    on_event: &mut dyn FnMut(AiStreamEvent),
) -> AppResult<AiChatResult> {
    send_message_inner(
        root,
        conversation_id,
        reference,
        text,
        images,
        true,
        Some(on_event),
    )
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
        let reply = chat_completion(root, reference, &messages, None, Some(0.2))?;
        let content = extract_text(reply.message.get("content").unwrap_or(&Value::Null));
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

fn all_instances_profile(store: &Store) -> AppResult<(String, Vec<String>, Vec<String>)> {
    let dashboard = store.dashboard()?;
    let mut text = String::new();
    let mut installed: Vec<String> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for instance in &dashboard.instances {
        let (profile, ids) = instance_profile(store, &instance.id)?;
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&profile);
        names.push(instance.name.clone());
        for id in ids {
            if !installed.contains(&id) {
                installed.push(id);
            }
        }
    }
    if names.is_empty() {
        text = "当前没有任何实例。".to_string();
    }
    Ok((text, installed, names))
}

/// Reads the model chosen for AI recommendations in the Mod browser settings.
pub fn recommend_model(root: &Path) -> AppResult<String> {
    let store = Store::new(root.to_path_buf());
    let config = store.mod_browser_config()?;
    let reference = config
        .recommend_model
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| AppError::msg(crate::tr!("请先在 Mod 浏览设置中选择 AI 推荐模型")))?;
    let ai_config = load_config(root);
    find_model(&ai_config, reference)?;
    Ok(reference.to_string())
}

fn parse_recommendations(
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
        let summary_value = found.get(&mod_id).cloned();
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

fn parse_search_queries(text: &str) -> Vec<String> {
    let Some(value) = extract_json_value(text) else {
        return Vec::new();
    };
    let items = value
        .get("queries")
        .and_then(Value::as_array)
        .cloned()
        .or_else(|| value.as_array().cloned())
        .unwrap_or_default();
    let mut queries: Vec<String> = Vec::new();
    for item in items {
        let query = item.as_str().unwrap_or("").trim();
        if query.is_empty() || query.chars().count() > 80 {
            continue;
        }
        if queries.iter().any(|existing| existing.eq_ignore_ascii_case(query)) {
            continue;
        }
        queries.push(query.to_string());
        if queries.len() >= 6 {
            break;
        }
    }
    queries
}

fn push_query(queries: &mut Vec<String>, query: &str) {
    let query = query.trim();
    if query.is_empty() || query.chars().count() > 80 {
        return;
    }
    if queries.iter().any(|existing| existing.eq_ignore_ascii_case(query)) {
        return;
    }
    queries.push(query.to_string());
}

/// Reads every favorite collection as part of the auto-analysis profile. The
/// same entries are excluded from recommendations because the player already
/// saved them. Returns the prompt text, the IDs and whether any favorite is
/// adult content.
fn favorites_profile(root: &Path) -> AppResult<(String, Vec<String>, bool)> {
    let collections = crate::favorites::list(root)?;
    let mut ids: Vec<String> = Vec::new();
    let mut lines: Vec<String> = Vec::new();
    let mut has_adult = false;
    for collection in &collections {
        for favorite in &collection.mods {
            let summary = &favorite.summary;
            let id = summary.game_scoped_id.trim();
            if id.is_empty() {
                continue;
            }
            if summary.adult {
                has_adult = true;
            }
            if ids.iter().any(|existing| existing == id) {
                continue;
            }
            ids.push(id.to_string());
            lines.push(format!(
                "{}. {} [Nexus ID {}] · 收藏夹「{}」{}",
                lines.len() + 1,
                summary.name,
                id,
                collection.name,
                if summary.adult { " · 成人内容" } else { "" }
            ));
        }
    }
    if ids.is_empty() {
        return Ok((String::new(), ids, has_adult));
    }
    let mut text = format!(
        "玩家的收藏夹（共 {} 个收藏 Mod；这些是玩家主动收藏的 Mod，请纳入偏好分析，不要重复推荐）：\n",
        ids.len()
    );
    for line in lines.iter().take(180) {
        text.push_str(line);
        text.push('\n');
    }
    if lines.len() > 180 {
        text.push_str(&format!("……其余 {} 个收藏 Mod 未列出\n", lines.len() - 180));
    }
    Ok((text, ids, has_adult))
}

/// Detects an explicit request for adult/NSFW Mods so the Nexus search stops
/// excluding adult content and the candidate selection only picks flagged Mods.
fn wants_adult_content(text: &str) -> bool {
    let lower = text.to_lowercase();
    [
        "成人", "18+", "r18", "nsfw", "色情", "情色", "涩涩", "绅士", "性感", "裸露",
        "adult", "sexual", "sex", "sexy", "nude", "naked", "erotic", "lewd", "horny",
        "porn",
    ]
    .iter()
    .any(|keyword| lower.contains(keyword))
}

/// Well-known classic Mod names for common requests, used as extra search
/// keywords so acclaimed Mods are not lost to a purely generic query.
fn classic_query_hints(request: &str) -> Vec<String> {
    let lower = request.to_lowercase();
    let mut hints: Vec<String> = Vec::new();
    let face_terms = ["捏脸", "捏人", "面部", "脸型", "face", "character creation"];
    if face_terms.iter().any(|term| lower.contains(term)) {
        hints.push("RaceMenu".to_string());
        hints.push("Expressive Facegen Morphs".to_string());
        hints.push("face".to_string());
    }
    hints
}

/// Recommends real Nexus Mods in two model calls: first the model picks a few
/// search keywords, then the backend searches Nexus in parallel and the model
/// picks from those real candidates. No multi-round tool loop is involved.
/// With an empty request it analyzes every instance; otherwise it follows only
/// the user's text.
pub fn recommend_mods(
    root: &Path,
    request: &str,
    reference: &str,
) -> AppResult<AiRecommendationResult> {
    let config = load_config(root);
    find_model(&config, reference)?;
    let store = Store::new(root.to_path_buf());
    let request = request.trim();
    let auto = request.is_empty();
    let adult_intent = !auto && wants_adult_content(request);
    let mut favorites_adult = false;
    let mut favorite_count = 0usize;
    let (mode, profile_text, installed, excluded, instances, instruction) = if auto {
        let (mut text, installed, names) = all_instances_profile(&store)?;
        let (favorite_text, favorite_ids, favorite_adult) = favorites_profile(root)?;
        favorites_adult = favorite_adult;
        favorite_count = favorite_ids.len();
        let mut excluded = installed.clone();
        for id in &favorite_ids {
            if !excluded.contains(id) {
                excluded.push(id.clone());
            }
        }
        if !favorite_text.is_empty() {
            text.push('\n');
            text.push_str(&favorite_text);
        }
        let instruction = if favorite_ids.is_empty() {
            "玩家没有指定额外需求。请根据下面所有实例的已安装 Mod 与插件，综合总结玩家偏好，并推荐契合的新 Mod。"
                .to_string()
        } else {
            "玩家没有指定额外需求。请根据下面所有实例的已安装 Mod、插件，以及收藏夹里的 Mod，综合总结玩家偏好，并推荐契合的新 Mod。收藏夹是玩家主动收藏的内容，请纳入偏好分析；不要推荐已经安装或已经收藏的 Mod。"
                .to_string()
        };
        ("auto", text, installed, excluded, names, instruction)
    } else {
        (
            "request",
            String::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            format!("玩家需求：{request}\n请只根据这条需求推荐 Mod，不要参考或分析任何实例的已装 Mod。"),
        )
    };
    let adult_interest = if auto {
        favorites_adult || wants_adult_content(&profile_text)
    } else {
        adult_intent
    };
    let mut prompt = String::new();
    if !profile_text.is_empty() {
        prompt.push_str(&profile_text);
        prompt.push('\n');
    }
    prompt.push_str(&instruction);
    prompt.push('\n');
    if auto {
        if installed.is_empty() {
            prompt.push_str("所有实例都没有登记 Nexus Mod ID。\n");
        } else {
            prompt.push_str(&format!(
                "所有实例已安装的 Nexus Mod ID（不要推荐）：{}\n",
                installed.join("、")
            ));
        }
    }
    if adult_interest {
        prompt.push_str("玩家明确想要成人（NSFW）内容，搜索会包含成人 Mod。\n");
    }
    let context = prompt.clone();
    let adult_hint = if adult_interest {
        "如果玩家明确要求成人内容，请重点给出成人/NSFW 相关的英文关键词（例如 adult、sexy、body、outfit、romance），并优先搜索真正标注为成人的 Mod。"
    } else {
        ""
    };
    let plan_prompt = format!(
        "{context}\n\n请为上面的玩家情况拟定 4-6 组适合在 Nexus Mods 搜索 Skyrim Special Edition Mod 的英文关键词（例如 graphics、UI、combat、followers、quests）。每组关键词要尽量具体；除通用类别词外，还要包含该需求下最经典、最知名的 Mod 名称（例如捏脸/面部美化可包含 RaceMenu、Expressive Facegen Morphs），以便召回口碑作品。{adult_hint}只输出 JSON：{{\"queries\":[\"关键词1\",\"关键词2\"]}}，不要输出其他文字。"
    );
    let plan_reply = chat_completion(
        root,
        reference,
        &[
            json!({"role": "system", "content": "你是花际启动器的 Skyrim Mod 推荐专家。只输出要求的 JSON 对象。"}),
            json!({"role": "user", "content": plan_prompt}),
        ],
        None,
        Some(0.3),
    )?;
    let plan_text = extract_text(plan_reply.message.get("content").unwrap_or(&Value::Null));
    let planned_queries = parse_search_queries(&plan_text);
    let mut queries: Vec<String> = Vec::new();
    if adult_interest {
        push_query(&mut queries, "adult");
    }
    if !auto {
        for hint in classic_query_hints(request) {
            push_query(&mut queries, &hint);
        }
    }
    for query in planned_queries {
        push_query(&mut queries, &query);
    }
    queries.truncate(8);
    if queries.is_empty() {
        queries = if auto {
            vec!["UI".to_string(), "graphics".to_string(), "gameplay".to_string()]
        } else {
            vec![truncate_chars(request, 60)]
        };
    }
    if auto {
        // Top-endorsed pool: gives the model classic, widely used Mods to pick from.
        queries.insert(0, String::new());
    }
    let search_results: Vec<AppResult<crate::nexus::NexusSearchResult>> = std::thread::scope(|scope| {
        let handles: Vec<_> = queries
            .iter()
            .map(|query| {
                let query = query.clone();
                scope.spawn(move || {
                    let page_size = if query.trim().is_empty() { 18 } else { 10 };
                    crate::nexus::search_mods(
                        root,
                        &query,
                        "endorsements",
                        1,
                        page_size,
                        adult_interest,
                        false,
                        &[],
                        &[],
                        &[],
                    )
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|_| Err(AppError::msg(crate::tr!("搜索线程异常"))))
            })
            .collect()
    });
    let mut found = BTreeMap::new();
    let mut candidates: Vec<NexusModSummary> = Vec::new();
    let mut search_error: Option<String> = None;
    for result in search_results {
        match result {
            Ok(result) => {
                for item in result.mods {
                    if excluded
                        .iter()
                        .any(|id| id == &item.game_scoped_id || id == &item.id)
                    {
                        continue;
                    }
                    if candidates
                        .iter()
                        .any(|existing| existing.game_scoped_id == item.game_scoped_id)
                    {
                        continue;
                    }
                    found.insert(item.game_scoped_id.clone(), item.clone());
                    found.insert(item.id.clone(), item.clone());
                    candidates.push(item);
                }
            }
            Err(error) => {
                if search_error.is_none() {
                    search_error = Some(error.to_string());
                }
            }
        }
    }
    if candidates.is_empty() {
        return Err(AppError::msg(
            search_error.unwrap_or_else(|| crate::tr!("Nexus 搜索没有返回候选 Mod")),
        ));
    }
    if adult_interest {
        // Keep adult-flagged candidates first so the selection model has enough
        // real adult content to choose from, then rank by endorsements.
        candidates.sort_by(|a, b| {
            b.adult
                .cmp(&a.adult)
                .then_with(|| b.endorsements.cmp(&a.endorsements))
                .then_with(|| b.downloads.cmp(&a.downloads))
        });
    } else {
        candidates.sort_by(|a, b| {
            b.endorsements
                .cmp(&a.endorsements)
                .then_with(|| b.downloads.cmp(&a.downloads))
        });
    }
    candidates.truncate(40);
    let candidate_json: Vec<Value> = candidates
        .iter()
        .map(|item| {
            json!({
                "modId": item.game_scoped_id,
                "name": item.name,
                "summary": truncate_chars(&item.summary, 140),
                "category": item.category,
                "downloads": item.downloads,
                "endorsements": item.endorsements,
                "adult": item.adult,
            })
        })
        .collect();
    let extra_instruction = if adult_interest {
        "玩家明确要求成人（NSFW）内容：只能推荐 adult 为 true 的候选，不要用普通随从、服装或剧情 Mod 充数；如果成人候选不足，请在 summary 中如实说明。"
    } else if auto {
        "不要推荐任何实例已经安装或收藏夹里已经收藏的 Mod（同 Nexus ID 或同名）。"
    } else {
        ""
    };
    let final_prompt = format!(
        "{context}\n\n下面是从 Nexus Mods 搜索到的真实候选（只能从中选择）：\n{}\n\n请推荐 4-8 个适合的 Skyrim Special Edition Mod。{}\n只输出一个 JSON 对象，不要使用 Markdown 代码块，格式为：{{\"profile\":\"偏好分析（按需求推荐时留空）\",\"summary\":\"推荐思路总结\",\"recommendations\":[{{\"modId\":\"候选里的 modId\",\"reason\":\"推荐理由（简体中文，1-2 句）\"}}]}}。",
        serde_json::to_string(&candidate_json)?,
        extra_instruction
    );
    let final_reply = chat_completion(
        root,
        reference,
        &[
            json!({"role": "system", "content": "你是花际启动器的 Skyrim Mod 推荐专家。只能从给定候选中选择，不要编造 Mod 或 Mod ID。只输出要求的 JSON 对象。"}),
            json!({"role": "user", "content": final_prompt}),
        ],
        None,
        Some(0.3),
    )?;
    let final_text = extract_text(final_reply.message.get("content").unwrap_or(&Value::Null));
    let (mut profile, summary, items) = parse_recommendations(&mut found, &final_text)?;
    if !auto {
        profile.clear();
    }
    if profile.is_empty() && summary.is_empty() && items.is_empty() {
        return Err(AppError::msg(crate::tr!("AI 未返回可用的 Mod 推荐")));
    }
    Ok(AiRecommendationResult {
        mode: mode.to_string(),
        instances,
        profile,
        summary,
        request: request.to_string(),
        model: reference.to_string(),
        favorite_count,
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
                ..Default::default()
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
                reasoning_efforts: Vec::new(),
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
                ..Default::default()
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
                {"id": "group/cheap", "display_name": "先便宜", "context_length": 1048576, "max_output_tokens": 393216,
                 "reasoning": true, "reasoning_levels": ["none", "low", "medium", "high", "xhigh", "max"],
                 "supported_reasoning_levels": [{"effort": "none"}, {"effort": "max"}]},
                {"id": "plain", "context_window": 131072, "top_provider": {"context_length": 65536, "max_completion_tokens": 8192},
                 "capabilities": {"reasoning": {"levels": [{"effort": "high"}, {"effort": "unknown"}]}}},
                {"name": "only-name", "max_input_tokens": 32000, "supported_effort_levels": "LOW, High"},
                {"id": ""}
            ]
        });
        let models = parse_models_response(&value);
        assert_eq!(models.len(), 3);
        let cheap = models.iter().find(|model| model.id == "group/cheap").unwrap();
        assert_eq!(cheap.name, "先便宜");
        assert_eq!(cheap.context_length, Some(1_048_576));
        assert_eq!(cheap.max_output, Some(393_216));
        assert_eq!(
            cheap.reasoning_efforts,
            vec!["none", "low", "medium", "high", "xhigh", "max"]
        );
        let plain = models.iter().find(|model| model.id == "plain").unwrap();
        assert_eq!(plain.context_length, Some(131_072));
        assert_eq!(plain.reasoning_efforts, vec!["high"]);
        let only_name = models.iter().find(|model| model.id == "only-name").unwrap();
        assert_eq!(only_name.context_length, Some(32_000));
        assert_eq!(only_name.reasoning_efforts, vec!["low", "high"]);
    }

    #[test]
    fn thinking_effort_uses_model_levels_and_falls_back_safely() {
        assert_eq!(normalize_thinking_effort(Some("EXTRA-HIGH")).unwrap(), "xhigh");
        assert_eq!(normalize_thinking_effort(Some("off")).unwrap(), "none");
        assert_eq!(normalize_thinking_effort(Some("auto")).unwrap(), "auto");
        assert!(normalize_thinking_effort(Some("extreme")).is_err());

        let declared = AiModelInfo {
            id: "group/cheap".to_string(),
            name: "先便宜".to_string(),
            context_length: Some(1_048_576),
            max_output: Some(393_216),
            reasoning_efforts: vec!["none".to_string(), "low".to_string(), "max".to_string()],
        };
        assert_eq!(thinking_effort_for_model(&declared, "max"), "max");
        assert_eq!(thinking_effort_for_model(&declared, "none"), "none");
        assert_eq!(thinking_effort_for_model(&declared, "high"), "auto");
        assert_eq!(thinking_effort_for_model(&declared, "auto"), "auto");

        let legacy = AiModelInfo::default();
        assert_eq!(supported_reasoning_efforts(&legacy), vec!["low", "medium", "high"]);
        assert_eq!(thinking_effort_for_model(&legacy, "medium"), "medium");
    }

    #[test]
    fn detects_adult_intent_and_collects_favorites_for_analysis() {
        assert!(wants_adult_content("推荐几个成人mod"));
        assert!(wants_adult_content("推荐 NSFW followers"));
        assert!(!wants_adult_content("推荐几个捏脸mod"));
        assert_eq!(
            classic_query_hints("推荐几个捏脸mod"),
            vec![
                "RaceMenu".to_string(),
                "Expressive Facegen Morphs".to_string(),
                "face".to_string()
            ]
        );

        let (_temp, store) = setup_store();
        let root = store.root();
        let collections = crate::favorites::create_collection(root, "喜欢").unwrap();
        let collection_id = collections[0].id.clone();
        let favorite = NexusModSummary {
            id: "uid-77".to_string(),
            game_scoped_id: "77".to_string(),
            name: "Favorite UI".to_string(),
            summary: "界面".to_string(),
            version: "1.0".to_string(),
            author: "作者".to_string(),
            category: "User Interface".to_string(),
            thumbnail_url: String::new(),
            endorsements: 10,
            downloads: 20,
            unique_downloads: 0,
            file_size_kb: 0,
            created_at: String::new(),
            updated_at: String::new(),
            adult: true,
            supports_mod_managers: true,
        };
        crate::favorites::set_mod_collections(root, &favorite, &[collection_id]).unwrap();
        let (text, ids, adult) = favorites_profile(root).unwrap();
        assert_eq!(ids, vec!["77".to_string()]);
        assert!(adult);
        assert!(text.contains("Favorite UI"));
        assert!(text.contains("喜欢"));
        assert!(text.contains("成人内容"));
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
        let (profile, summary, items) = parse_recommendations(&mut found, text).unwrap();
        assert_eq!(profile, "喜欢 UI");
        assert_eq!(summary, "推荐界面 Mod");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].summary.name, "SkyUI");
        assert_eq!(items[0].reason, "更顺手");
        assert!(parse_recommendations(&mut found, "不是 JSON").is_err());
    }

    #[test]
    fn manual_provider_id_protocol_and_models_roundtrip() {
        let (_temp, store) = setup_store();
        let root = store.root();
        let view = save_provider(
            root,
            AiProviderInput {
                provider_id: Some("siliconflow".to_string()),
                name: "硅基流动".to_string(),
                base_url: "https://api.siliconflow.cn/v1".to_string(),
                protocol: Some("anthropic".to_string()),
                models: Some(vec![AiModelInfo {
                    id: "deepseek-ai/DeepSeek-V3".to_string(),
                    name: "DeepSeek V3".to_string(),
                    context_length: Some(65_536),
                    max_output: Some(8192),
                    reasoning_efforts: Vec::new(),
                }]),
                api_key: Some("secret".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(view.providers[0].id, "siliconflow");
        assert_eq!(view.providers[0].protocol, "anthropic");
        assert_eq!(view.providers[0].models.len(), 1);
        assert_eq!(view.providers[0].models[0].name, "DeepSeek V3");

        assert!(save_provider(
            root,
            AiProviderInput {
                provider_id: Some("siliconflow".to_string()),
                name: "重复".to_string(),
                base_url: "https://example.com/v1".to_string(),
                ..Default::default()
            },
        )
        .is_err());
        assert!(save_provider(
            root,
            AiProviderInput {
                provider_id: Some("Bad ID".to_string()),
                name: "非法".to_string(),
                base_url: "https://example.com/v1".to_string(),
                ..Default::default()
            },
        )
        .is_err());

        let view = save_provider(
            root,
            AiProviderInput {
                id: Some("siliconflow".to_string()),
                name: "改名".to_string(),
                base_url: "https://api.siliconflow.cn/v1".to_string(),
                protocol: Some("gemini".to_string()),
                models: Some(vec![]),
                api_key: None,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(view.providers[0].id, "siliconflow");
        assert_eq!(view.providers[0].protocol, "gemini");
        assert_eq!(view.providers[0].models.len(), 0);
        assert!(view.providers[0].has_key);
    }

    #[test]
    fn builds_anthropic_and_gemini_tool_payloads() {
        let messages = vec![
            json!({"role": "system", "content": "系统"}),
            json!({"role": "user", "content": "你好"}),
            json!({"role": "assistant", "content": "", "tool_calls": [{"id": "call_1", "type": "function", "function": {"name": "search_nexus_mods", "arguments": "{\"query\":\"UI\"}"}}]}),
            json!({"role": "tool", "tool_call_id": "call_1", "content": "{\"mods\":[1]}"}),
        ];
        let (system, anthropic) = anthropic_messages(&messages);
        assert_eq!(system, "系统");
        assert_eq!(anthropic[0]["role"], "user");
        assert_eq!(anthropic[1]["content"][0]["type"], "tool_use");
        assert_eq!(anthropic[1]["content"][0]["input"]["query"], "UI");
        assert_eq!(anthropic[2]["content"][0]["type"], "tool_result");
        assert_eq!(anthropic[2]["content"][0]["tool_use_id"], "call_1");

        let (system, gemini) = gemini_contents(&messages);
        assert_eq!(system, "系统");
        assert_eq!(gemini[1]["role"], "model");
        assert_eq!(gemini[1]["parts"][0]["functionCall"]["name"], "search_nexus_mods");
        assert_eq!(gemini[2]["parts"][0]["functionResponse"]["name"], "search_nexus_mods");
        assert_eq!(gemini[2]["parts"][0]["functionResponse"]["response"]["mods"][0], 1);

        let mut schema = json!({"type": "object", "properties": {"a": {"type": "string"}}, "additionalProperties": false});
        sanitize_gemini_schema(&mut schema);
        assert!(schema.get("additionalProperties").is_none());
        let tools = vec![json!({"type": "function", "function": {"name": "x", "description": "d", "parameters": schema}})];
        assert_eq!(gemini_tools(&tools)[0]["functionDeclarations"][0]["name"], "x");
        assert_eq!(anthropic_tools(&tools)[0]["input_schema"]["type"], "object");

        let usage = openai_usage(Some(&json!({"prompt_tokens": 100, "completion_tokens": 20, "total_tokens": 120, "prompt_tokens_details": {"cached_tokens": 40}}))).unwrap();
        assert_eq!(usage.prompt_tokens, 100);
        assert_eq!(usage.cached_tokens, 40);
        let usage = anthropic_usage(Some(&json!({"input_tokens": 50, "output_tokens": 10, "cache_read_input_tokens": 30, "cache_creation_input_tokens": 5}))).unwrap();
        assert_eq!(usage.prompt_tokens, 85);
        assert_eq!(usage.cached_tokens, 30);
        assert_eq!(usage.total_tokens, 95);
        let usage = gemini_usage(Some(&json!({"promptTokenCount": 70, "candidatesTokenCount": 8, "totalTokenCount": 78, "cachedContentTokenCount": 20}))).unwrap();
        assert_eq!(usage.prompt_tokens, 70);
        assert_eq!(usage.cached_tokens, 20);
    }

    #[test]
    fn sends_user_images_in_all_protocols() {
        let png = "data:image/png;base64,iVBORw0KGgo=";
        let attachment = parse_image_data_url(png).unwrap();
        assert_eq!(attachment.media_type, "image/png");
        assert_eq!(attachment.data, "iVBORw0KGgo=");
        assert_eq!(parse_image_data_url("data:image/jpg;base64,AAAA").unwrap().media_type, "image/jpeg");
        assert!(parse_image_data_url("data:image/bmp;base64,AAAA").is_err());
        assert!(parse_image_data_url("data:image/png;base64,@@@").is_err());
        assert!(parse_image_data_url("https://example.com/a.png").is_err());

        let message = user_message_with_images("看这张图", &[attachment.clone()]);
        assert_eq!(message["content"][0]["text"], "看这张图");
        assert_eq!(message["content"][1]["type"], "image_url");
        assert_eq!(message["content"][1]["image_url"]["url"], png);

        let messages = vec![message];
        let (_, anthropic) = anthropic_messages(&messages);
        assert_eq!(anthropic[0]["content"][0]["type"], "text");
        assert_eq!(anthropic[0]["content"][1]["type"], "image");
        assert_eq!(anthropic[0]["content"][1]["source"]["type"], "base64");
        assert_eq!(anthropic[0]["content"][1]["source"]["media_type"], "image/png");
        assert_eq!(anthropic[0]["content"][1]["source"]["data"], "iVBORw0KGgo=");

        let (_, gemini) = gemini_contents(&messages);
        assert_eq!(gemini[0]["parts"][0]["text"], "看这张图");
        assert_eq!(gemini[0]["parts"][1]["inlineData"]["mimeType"], "image/png");
        assert_eq!(gemini[0]["parts"][1]["inlineData"]["data"], "iVBORw0KGgo=");

        let conversation = AiConversation {
            id: "c_img".to_string(),
            title: "图片".to_string(),
            created_at: 1,
            updated_at: 1,
            model: "manual::m".to_string(),
            messages: vec![AiChatMessage {
                id: "m_1".to_string(),
                role: "user".to_string(),
                content: String::new(),
                created_at: 1,
                model: None,
                tool_summary: Vec::new(),
                reasoning: String::new(),
                usage: None,
                images: vec![attachment],
            }],
        };
        let history = history_messages(&conversation);
        assert_eq!(history.len(), 1);
        assert_eq!(history[0]["content"][0]["type"], "image_url");
    }

    #[test]
    fn aggregates_all_instances_and_reads_recommend_model() {
        let (_temp, store) = setup_store();
        setup_instance(&store, "i_a", "实例甲");
        setup_instance(&store, "i_b", "实例乙");
        let (text, _installed, names) = all_instances_profile(&store).unwrap();
        assert_eq!(names.len(), 2);
        assert!(text.contains("实例甲"));
        assert!(text.contains("实例乙"));
        assert!(recommend_model(store.root()).is_err());

        let root = store.root();
        let view = save_provider(
            root,
            AiProviderInput {
                provider_id: Some("manual".to_string()),
                name: "手动".to_string(),
                base_url: "https://example.com/v1".to_string(),
                models: Some(vec![AiModelInfo {
                    id: "model-a".to_string(),
                    name: "Model A".to_string(),
                    context_length: None,
                    max_output: None,
                    reasoning_efforts: Vec::new(),
                }]),
                ..Default::default()
            },
        )
        .unwrap();
        let reference = model_reference(&view.providers[0].id, "model-a");
        let mut config = store.mod_browser_config().unwrap();
        config.recommend_model = Some(reference.clone());
        store.save_mod_browser_config(config).unwrap();
        assert_eq!(recommend_model(root).unwrap(), reference);
    }

    #[test]
    fn parses_search_queries_and_thinking_effort() {
        assert_eq!(
            parse_search_queries("```json\n{\"queries\":[\"UI\",\"graphics\",\"UI\",\"\"]}\n```"),
            vec!["UI", "graphics"]
        );
        assert_eq!(parse_search_queries("[\"combat\"]"), vec!["combat"]);
        assert!(parse_search_queries("没有 JSON").is_empty());

        let (_temp, store) = setup_store();
        let root = store.root();
        let view = set_thinking_effort(root, Some("high")).unwrap();
        assert_eq!(view.thinking_effort, "high");
        assert!(set_thinking_effort(root, Some("extreme")).is_err());
        assert_eq!(settings_view(root).thinking_effort, "high");
    }

    /// Streams a real reply and verifies the callback receives the same content
    /// that is persisted in the conversation.
    #[test]
    fn live_streaming_chat_when_endpoint_available() {
        let Ok(base_url) = std::env::var("HSL_AI_TEST_URL") else {
            return;
        };
        let key = std::env::var("HSL_AI_TEST_KEY").unwrap_or_default();
        let model_id = std::env::var("HSL_AI_TEST_MODEL").unwrap_or_else(|_| "group/cheap".to_string());
        let (temp, store) = setup_store();
        setup_instance(&store, "i_live", "流式联调");
        let root = store.root();
        let view = save_provider(
            root,
            AiProviderInput {
                name: "联调".to_string(),
                base_url,
                api_key: Some(key),
                ..Default::default()
            },
        )
        .unwrap();
        let provider_id = view.providers[0].id.clone();
        let models = fetch_models(root, &provider_id).unwrap();
        let model = models
            .into_iter()
            .find(|model| model.id == model_id)
            .unwrap_or(AiModelInfo {
                id: model_id.clone(),
                name: model_id.clone(),
                context_length: None,
                max_output: None,
                reasoning_efforts: Vec::new(),
            });
        save_models(root, &provider_id, vec![model]).unwrap();
        let reference = model_reference(&provider_id, &model_id);
        set_active_model(root, Some(reference.clone())).unwrap();

        let mut content = String::new();
        let mut reasoning = String::new();
        let mut tools: Vec<String> = Vec::new();
        let result = send_message_stream(
            root,
            None,
            &reference,
            "请调用工具读取启动器概览，然后只回复：完成",
            &[],
            &mut |event| match event {
                AiStreamEvent::Content(delta) => content.push_str(&delta),
                AiStreamEvent::Reasoning(delta) => reasoning.push_str(&delta),
                AiStreamEvent::Reset => content.clear(),
                AiStreamEvent::Tool(label) => tools.push(label),
            },
        )
        .unwrap();
        assert!(!result.reply.trim().is_empty());
        assert_eq!(content, result.reply);
        assert!(result.usage.is_some(), "streaming should report token usage");
        assert!(tools.iter().any(|tool| tool == "读取启动器概览"));
        let _ = (reasoning, temp);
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
                ..Default::default()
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
                reasoning_efforts: Vec::new(),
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
            &[],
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
                ..Default::default()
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
