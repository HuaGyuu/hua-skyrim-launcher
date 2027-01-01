use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::{AppError, AppResult};
use crate::http;
use crate::secrets;

const MAX_CACHE_ENTRIES: usize = 8000;
const BATCH_SIZE: usize = 40;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TranslationUsage {
    pub month: String,
    pub microsoft: u64,
    pub deepl: u64,
    #[serde(default)]
    pub ai: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CacheEntry {
    text: String,
    created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct UsageEntry {
    #[serde(default)]
    microsoft: u64,
    #[serde(default)]
    deepl: u64,
    #[serde(default)]
    ai: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct CacheFile {
    #[serde(default)]
    entries: HashMap<String, CacheEntry>,
    #[serde(default)]
    usage: BTreeMap<String, UsageEntry>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TranslateResult {
    pub translations: Vec<String>,
    pub engine: String,
    pub target: String,
    pub cached: usize,
    pub used_chars: u64,
}

fn cache_path(root: &Path) -> PathBuf {
    root.join("cache").join("translations.json")
}

fn load_cache(root: &Path) -> CacheFile {
    fs::read_to_string(cache_path(root))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_cache(root: &Path, cache: &mut CacheFile) -> AppResult<()> {
    if cache.entries.len() > MAX_CACHE_ENTRIES {
        let mut items: Vec<(String, i64)> = cache
            .entries
            .iter()
            .map(|(key, entry)| (key.clone(), entry.created_at))
            .collect();
        items.sort_by_key(|(_, created)| *created);
        let remove_count = cache.entries.len() - MAX_CACHE_ENTRIES;
        for (key, _) in items.into_iter().take(remove_count) {
            cache.entries.remove(&key);
        }
    }
    let path = cache_path(root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string(&cache)?;
    fs::write(path, text)?;
    Ok(())
}

pub fn current_month() -> String {
    chrono::Local::now().format("%Y-%m").to_string()
}

pub fn usage(root: &Path) -> TranslationUsage {
    let cache = load_cache(root);
    let month = current_month();
    let entry = cache.usage.get(&month).cloned().unwrap_or_default();
    TranslationUsage {
        month,
        microsoft: entry.microsoft,
        deepl: entry.deepl,
        ai: entry.ai,
    }
}

pub fn clear_cache(root: &Path) -> AppResult<()> {
    let mut cache = load_cache(root);
    cache.entries.clear();
    save_cache(root, &mut cache)
}

fn fnv1a(text: &str) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in text.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn cache_key(engine: &str, target: &str, text: &str) -> String {
    format!(
        "{engine}|{target}|{:016x}|{}|{}",
        fnv1a(text),
        text.len(),
        text.chars().count()
    )
}

fn canonical_target(target: &str) -> AppResult<&'static str> {
    match target {
        "zh-Hans" | "zh-CN" | "zh" => Ok("zh-Hans"),
        "en-US" | "en" => Ok("en-US"),
        "ja" => Ok("ja"),
        "ko" => Ok("ko"),
        _ => Err(AppError::msg(crate::tr!("不支持的翻译目标语言：{}", target))),
    }
}

fn microsoft_target(target: &str) -> &'static str {
    match target {
        "zh-Hans" => "zh-Hans",
        "en-US" => "en",
        "ja" => "ja",
        "ko" => "ko",
        _ => "en",
    }
}

fn deepl_target(target: &str) -> &'static str {
    match target {
        "zh-Hans" => "ZH-HANS",
        "en-US" => "EN-US",
        "ja" => "JA",
        "ko" => "KO",
        _ => "EN-US",
    }
}

fn cjk_count(text: &str) -> usize {
    text.chars()
        .filter(|c| ('\u{4E00}'..='\u{9FFF}').contains(c))
        .count()
}

fn looks_like_target(text: &str, target: &str) -> bool {
    let non_space = text.chars().filter(|c| !c.is_whitespace()).count();
    if non_space == 0 {
        return true;
    }
    let cjk = cjk_count(text);
    match target {
        "zh-Hans" => cjk >= 6 && cjk * 2 >= non_space,
        "en-US" => {
            let ascii_letters = text.chars().filter(|c| c.is_ascii_alphabetic()).count();
            cjk == 0 && ascii_letters * 10 >= non_space * 6
        }
        _ => false,
    }
}

fn first_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("unknown error")
        .chars()
        .take(200)
        .collect()
}

/// The anonymous Edge translator (and sometimes the paid endpoints) drop
/// connections with `curl: (35) Recv failure: Connection was reset`. Retry a
/// few times before surfacing the network error to the user.
fn request_retry(
    method: &str,
    url: &str,
    headers: &[(String, String)],
    body: Option<&[u8]>,
    timeout_secs: u64,
) -> AppResult<http::HttpResponse> {
    let mut last: Option<AppError> = None;
    for attempt in 0..5u32 {
        match http::request(method, url, headers, body, timeout_secs) {
            Ok(response) => return Ok(response),
            Err(error) => {
                let transient = {
                    let message = error.to_string();
                    message.contains("网络请求失败") || message.contains("curl")
                };
                last = Some(error);
                if !transient || attempt == 4 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(
                    300 * u64::from(attempt + 1),
                ));
            }
        }
    }
    Err(last.expect("at least one attempt"))
}

fn call_microsoft(
    key: &str,
    region: &str,
    target: &str,
    texts: &[String],
) -> AppResult<Vec<String>> {
    if region.trim().is_empty() {
        return Err(AppError::msg(crate::tr!(
            "微软翻译需要填写 Azure 区域（例如 eastasia）"
        )));
    }
    let body = Value::Array(
        texts
            .iter()
            .map(|text| json!({"Text": text}))
            .collect::<Vec<_>>(),
    );
    let bytes = body.to_string().into_bytes();
    let headers = vec![
        ("Content-Type".to_string(), "application/json".to_string()),
        ("Ocp-Apim-Subscription-Key".to_string(), key.to_string()),
        (
            "Ocp-Apim-Subscription-Region".to_string(),
            region.trim().to_string(),
        ),
    ];
    let url = format!(
        "https://api.cognitive.microsofttranslator.com/translate?api-version=3.0&to={}",
        microsoft_target(target)
    );
    let response = request_retry("POST", &url, &headers, Some(&bytes), 45)?;
    let value: Value = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
    if !(200..300).contains(&response.status) {
        let message = match response.status {
            401 | 403 => crate::tr!("微软翻译 Key 或区域无效，请检查设置"),
            429 => crate::tr!("微软翻译本月免费额度可能已用完，或请求过于频繁"),
            _ => crate::tr!(
                "微软翻译失败（HTTP {}）：{}",
                response.status,
                value
                    .get("error")
                    .and_then(|error| error.get("message"))
                    .and_then(Value::as_str)
                    .map(first_line)
                    .unwrap_or_default()
            ),
        };
        return Err(AppError::msg(message));
    }
    let items = value.as_array().cloned().unwrap_or_default();
    if items.len() != texts.len() {
        return Err(AppError::msg(crate::tr!("微软翻译返回的结果数量不匹配")));
    }
    Ok(items
        .iter()
        .map(|item| {
            item.get("translations")
                .and_then(Value::as_array)
                .and_then(|translations| translations.first())
                .and_then(|translation| translation.get("text"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        })
        .collect())
}

/// The anonymous Microsoft Edge translate endpoint used by the built-in
/// translator. It needs no Azure account and accepts a JSON array of strings.
fn call_microsoft_edge(target: &str, texts: &[String]) -> AppResult<Vec<String>> {
    let body = Value::Array(texts.iter().map(|text| Value::String(text.clone())).collect());
    let bytes = body.to_string().into_bytes();
    let headers = vec![("Content-Type".to_string(), "application/json".to_string())];
    let url = format!(
        "https://edge.microsoft.com/translate/translatetext?to={}&isEnterpriseClient=false",
        microsoft_target(target)
    );
    let response = request_retry("POST", &url, &headers, Some(&bytes), 45)?;
    let value: Value = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
    if !(200..300).contains(&response.status) {
        let message = match response.status {
            429 => crate::tr!("微软翻译请求过于频繁，请稍后再试"),
            401 | 403 => crate::tr!("微软翻译免登录服务暂时不可用，请稍后再试或改用其他引擎"),
            _ => crate::tr!(
                "微软翻译失败（HTTP {}）：{}",
                response.status,
                first_line(&String::from_utf8_lossy(&response.body))
            ),
        };
        return Err(AppError::msg(message));
    }
    let items = value.as_array().cloned().unwrap_or_default();
    if items.len() != texts.len() {
        return Err(AppError::msg(crate::tr!("微软翻译返回的结果数量不匹配")));
    }
    Ok(items
        .iter()
        .map(|item| {
            item.get("translations")
                .and_then(Value::as_array)
                .and_then(|translations| translations.first())
                .and_then(|translation| translation.get("text"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        })
        .collect())
}

fn call_deepl(key: &str, target: &str, texts: &[String]) -> AppResult<Vec<String>> {
    let endpoint = if key.trim().ends_with(":fx") {
        "https://api-free.deepl.com/v2/translate"
    } else {
        "https://api.deepl.com/v2/translate"
    };
    let body = json!({
        "text": texts,
        "target_lang": deepl_target(target)
    });
    let bytes = body.to_string().into_bytes();
    let headers = vec![
        ("Content-Type".to_string(), "application/json".to_string()),
        (
            "Authorization".to_string(),
            format!("DeepL-Auth-Key {}", key.trim()),
        ),
    ];
    let response = request_retry("POST", endpoint, &headers, Some(&bytes), 45)?;
    let value: Value = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
    if !(200..300).contains(&response.status) {
        let message = match response.status {
            401 | 403 => crate::tr!("DeepL API Key 无效，请检查设置"),
            456 => crate::tr!("DeepL 本月免费额度已用完"),
            429 => crate::tr!("DeepL 请求过于频繁，请稍后再试"),
            _ => crate::tr!(
                "DeepL 翻译失败（HTTP {}）：{}",
                response.status,
                value
                    .get("message")
                    .and_then(Value::as_str)
                    .map(first_line)
                    .unwrap_or_default()
            ),
        };
        return Err(AppError::msg(message));
    }
    let items = value
        .get("translations")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if items.len() != texts.len() {
        return Err(AppError::msg(crate::tr!("DeepL 返回的结果数量不匹配")));
    }
    Ok(items
        .iter()
        .map(|item| {
            item.get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        })
        .collect())
}

fn engine_keys(root: &Path, engine: &str) -> AppResult<(String, String, String)> {
    match engine {
        "microsoft" => {
            // Missing Azure credentials are fine: call_engine falls back to
            // the anonymous Edge endpoint. A key without a region is treated
            // the same way (Azure requires both).
            let key = secrets::get_secret(root, secrets::MICROSOFT_API_KEY).unwrap_or_default();
            let region =
                secrets::get_secret(root, secrets::MICROSOFT_REGION).unwrap_or_default();
            Ok((key, region, String::new()))
        }
        "deepl" => {
            let key = secrets::get_secret(root, secrets::DEEPL_API_KEY)
                .ok_or_else(|| AppError::msg(crate::tr!("还没有填写 DeepL API Key")))?;
            Ok((key, String::new(), String::new()))
        }
        _ => Err(AppError::msg(crate::tr!("不支持的翻译引擎：{}", engine))),
    }
}

fn ai_translation_model(root: &Path) -> AppResult<String> {
    let config = crate::store::Store::new(root.to_path_buf()).mod_browser_config()?;
    let reference = config
        .translation_model
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    match reference {
        Some(reference) => Ok(reference),
        None => crate::ai::resolve_model(root, None)
            .map_err(|_| AppError::msg(crate::tr!("请先在 Mod 浏览设置中选择 AI 翻译模型"))),
    }
}

fn call_engine(
    root: &Path,
    engine: &str,
    key: &str,
    region: &str,
    target: &str,
    texts: &[String],
) -> AppResult<Vec<String>> {
    let mut results = Vec::with_capacity(texts.len());
    for chunk in texts.chunks(BATCH_SIZE) {
        let part = match engine {
            "microsoft" => {
                if key.trim().is_empty() || region.trim().is_empty() {
                    call_microsoft_edge(target, chunk)?
                } else {
                    call_microsoft(key, region, target, chunk)?
                }
            }
            "deepl" => call_deepl(key, target, chunk)?,
            "ai" => {
                let reference = ai_translation_model(root)?;
                crate::ai::translate_texts(root, &reference, target, chunk)?
            }
            _ => return Err(AppError::msg(crate::tr!("不支持的翻译引擎：{}", engine))),
        };
        results.extend(part);
    }
    Ok(results)
}

pub fn translate_texts(
    root: &Path,
    engine: &str,
    target: &str,
    texts: &[String],
) -> AppResult<TranslateResult> {
    let engine = engine.trim().to_ascii_lowercase();
    let target = canonical_target(target)?;
    let (key, region, _) = if engine == "ai" {
        (String::new(), String::new(), String::new())
    } else {
        engine_keys(root, &engine)?
    };
    let mut cache = load_cache(root);
    let mut outputs: Vec<Option<String>> = vec![None; texts.len()];
    let mut pending_texts: Vec<String> = Vec::new();
    let mut pending_keys: Vec<String> = Vec::new();
    let mut pending_indices: HashMap<String, Vec<usize>> = HashMap::new();
    let mut cached = 0usize;
    for (index, text) in texts.iter().enumerate() {
        if looks_like_target(text, target) {
            outputs[index] = Some(text.clone());
            continue;
        }
        let key = cache_key(&engine, target, text);
        if let Some(entry) = cache.entries.get(&key) {
            outputs[index] = Some(entry.text.clone());
            cached += 1;
            continue;
        }
        if let Some(indices) = pending_indices.get_mut(&key) {
            indices.push(index);
        } else {
            pending_indices.insert(key.clone(), vec![index]);
            pending_keys.push(key);
            pending_texts.push(text.clone());
        }
    }
    let mut used_chars = 0u64;
    if !pending_texts.is_empty() {
        let translated = call_engine(root, &engine, &key, &region, target, &pending_texts)?;
        if translated.len() != pending_texts.len() {
            return Err(AppError::msg(crate::tr!("翻译结果数量不匹配")));
        }
        let now = crate::util::now_ms();
        let month = current_month();
        for ((source, cache_key_value), result) in pending_texts
            .iter()
            .zip(pending_keys.iter())
            .zip(translated.iter())
        {
            cache.entries.insert(
                cache_key_value.clone(),
                CacheEntry {
                    text: result.clone(),
                    created_at: now,
                },
            );
            if let Some(indices) = pending_indices.get(cache_key_value) {
                for index in indices {
                    outputs[*index] = Some(result.clone());
                }
            }
            used_chars += source.chars().count() as u64;
        }
        let usage_entry = cache.usage.entry(month).or_default();
        match engine.as_str() {
            "microsoft" => usage_entry.microsoft += used_chars,
            "deepl" => usage_entry.deepl += used_chars,
            "ai" => usage_entry.ai += used_chars,
            _ => {}
        }
        save_cache(root, &mut cache)?;
    }
    let final_outputs: Vec<String> = outputs
        .into_iter()
        .zip(texts.iter())
        .map(|(value, original)| value.unwrap_or_else(|| original.clone()))
        .collect();
    Ok(TranslateResult {
        translations: final_outputs,
        engine,
        target: target.to_string(),
        cached,
        used_chars,
    })
}

/// Sends a tiny sample through the configured engine to verify credentials.
pub fn test_engine(root: &Path, engine: &str, target: &str) -> AppResult<String> {
    let engine = engine.trim().to_ascii_lowercase();
    let target = canonical_target(target)?;
    let (key, region, _) = if engine == "ai" {
        (String::new(), String::new(), String::new())
    } else {
        engine_keys(root, &engine)?
    };
    let sample = vec!["Hello, Dragonborn.".to_string()];
    let result = call_engine(root, &engine, &key, &region, target, &sample)?;
    Ok(result.into_iter().next().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_heuristics_skip_text_already_in_target_language() {
        assert!(looks_like_target("这是一个已经翻译好的中文介绍", "zh-Hans"));
        assert!(!looks_like_target("Elegant inventory interface", "zh-Hans"));
        assert!(looks_like_target("Elegant inventory interface", "en-US"));
        assert!(!looks_like_target("Elegant inventory interface 天际", "en-US"));
    }

    #[test]
    fn cache_keys_are_stable_and_distinct() {
        let a = cache_key("microsoft", "zh-Hans", "SkyUI");
        let b = cache_key("microsoft", "zh-Hans", "SkyUI");
        let c = cache_key("deepl", "zh-Hans", "SkyUI");
        assert_eq!(a, b);
        assert_ne!(a, c);
    }

    #[test]
    fn usage_and_cache_clear_work() {
        let temp = tempfile::tempdir().unwrap();
        let mut cache = CacheFile::default();
        cache.entries.insert(
            "k".into(),
            CacheEntry {
                text: "译文".into(),
                created_at: 1,
            },
        );
        let month = current_month();
        cache.usage.insert(
            month.clone(),
            UsageEntry {
                microsoft: 12,
                deepl: 3,
                ai: 0,
            },
        );
        save_cache(temp.path(), &mut cache).unwrap();
        let u = usage(temp.path());
        assert_eq!(u.month, month);
        assert_eq!(u.microsoft, 12);
        assert_eq!(u.deepl, 3);
        clear_cache(temp.path()).unwrap();
        assert_eq!(usage(temp.path()).microsoft, 12);
        let reloaded = load_cache(temp.path());
        assert!(reloaded.entries.is_empty());
    }
}
