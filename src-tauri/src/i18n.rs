use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::OnceLock;

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
struct LocaleInfo {
    code: String,
}

const LANGUAGES_JSON: &str = include_str!("../../locales/languages.json");

include!(concat!(env!("OUT_DIR"), "/locale_files.rs"));

#[cfg(not(test))]
mod shared {
    use std::sync::{LazyLock, RwLock};

    static LANGUAGE: LazyLock<RwLock<String>> = LazyLock::new(|| RwLock::new("zh".to_string()));

    pub fn set(value: &str) {
        *LANGUAGE
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = value.to_string();
    }

    pub fn get() -> String {
        LANGUAGE
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

// Tests run in parallel threads, so the unit-test build keeps the selected
// language per thread to keep localization assertions deterministic.
#[cfg(test)]
mod shared {
    use std::cell::RefCell;

    thread_local! {
        static LANGUAGE: RefCell<String> = RefCell::new("zh".to_string());
    }

    pub fn set(value: &str) {
        LANGUAGE.with(|language| *language.borrow_mut() = value.to_string());
    }

    pub fn get() -> String {
        LANGUAGE.with(|language| language.borrow().clone())
    }
}

fn locale_info() -> Vec<LocaleInfo> {
    serde_json::from_str(LANGUAGES_JSON).unwrap_or_default()
}

fn normalize_language(language: &str) -> Option<String> {
    let normalized = language.trim().to_ascii_lowercase().replace('_', "-");
    if normalized.is_empty() {
        return None;
    }
    let base = normalized.split('-').next().unwrap_or("");
    let supported: Vec<String> = locale_info().into_iter().map(|item| item.code).collect();
    if supported.iter().any(|code| code == &normalized) {
        return Some(normalized);
    }
    supported
        .into_iter()
        .find(|code| code == base)
        .or(None)
}

fn packs() -> &'static HashMap<String, HashMap<String, String>> {
    static PACKS: OnceLock<HashMap<String, HashMap<String, String>>> = OnceLock::new();
    PACKS.get_or_init(|| {
        let mut result: HashMap<String, HashMap<String, String>> = HashMap::new();
        for (code, json) in LOCALE_FILES {
            let messages: HashMap<String, String> =
                serde_json::from_str(json).unwrap_or_else(|error| {
                    eprintln!("无法解析语言文件 {code}: {error}");
                    HashMap::new()
                });
            result
                .entry((*code).to_string())
                .or_default()
                .extend(messages);
        }
        result
    })
}

/// Sets the language used for backend-generated user-facing messages.
/// Returns false for unsupported language tags.
pub fn set_language(language: &str) -> bool {
    let Some(code) = normalize_language(language) else {
        return false;
    };
    shared::set(&code);
    true
}

pub fn current_language() -> String {
    shared::get()
}

pub fn is_english() -> bool {
    current_language() == "en"
}

/// Looks up a message by its Chinese source key. Chinese is the fallback
/// language, so a missing key still produces readable text.
pub fn translate(key: &str) -> String {
    let language = current_language();
    if language == "zh" {
        return key.to_string();
    }
    packs()
        .get(&language)
        .and_then(|pack| pack.get(key))
        .cloned()
        .unwrap_or_else(|| key.to_string())
}

/// Translates a template and substitutes positional `{}` placeholders.
pub fn translate_args(key: &str, args: &[&dyn std::fmt::Display]) -> String {
    let template = translate(key);
    let mut output = String::with_capacity(template.len() + 16);
    let mut rest = template.as_str();
    let mut args_iter = args.iter();
    loop {
        let Some(position) = rest.find("{}") else {
            output.push_str(rest);
            break;
        };
        output.push_str(&rest[..position]);
        if let Some(arg) = args_iter.next() {
            let _ = write!(output, "{arg}");
        } else {
            output.push_str("{}");
        }
        rest = &rest[position + 2..];
    }
    output
}

#[macro_export]
macro_rules! tr {
    ($key:expr) => {
        $crate::i18n::translate($key)
    };
    ($key:expr, $($arg:expr),+ $(,)?) => {
        $crate::i18n::translate_args($key, &[$(&$arg as &dyn std::fmt::Display),+])
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_registered_language_tags() {
        let _ = set_language("zh");
        assert!(set_language("en"));
        assert!(set_language("EN-us"));
        assert!(!set_language("fr"));
        let _ = set_language("zh-CN");
        assert_eq!(current_language(), "zh");
    }

    #[test]
    fn interpolates_positional_placeholders() {
        let _ = set_language("zh");
        assert_eq!(
            translate_args("已导入 {} 个存档（{}）", &[&3, &"a"]),
            "已导入 3 个存档（a）"
        );
    }
}
