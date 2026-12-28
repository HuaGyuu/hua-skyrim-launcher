use std::fmt::{self, Display};

use crate::i18n::tr;

/// Unified application error. Display text is resolved at runtime so that IO
/// and JSON failures follow the language selected in the launcher settings.
#[derive(Debug)]
pub enum AppError {
    Io(std::io::Error),
    Json(serde_json::Error),
    Message(String),
}

impl Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => f.write_str(&tr(
                format!("文件读写失败：{error}"),
                format!("File read/write failed: {error}"),
            )),
            Self::Json(error) => f.write_str(&tr(
                format!("数据解析失败：{error}"),
                format!("Data parsing failed: {error}"),
            )),
            Self::Message(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for AppError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Json(error) => Some(error),
            Self::Message(_) => None,
        }
    }
}

impl From<std::io::Error> for AppError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<serde_json::Error> for AppError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

impl AppError {
    pub fn msg(message: impl Into<String>) -> Self {
        Self::Message(message.into())
    }
}

pub type AppResult<T> = Result<T, AppError>;

pub trait ResultExt<T> {
    fn with_context(self, context: impl FnOnce() -> String) -> AppResult<T>;
}

impl<T, E: Display> ResultExt<T> for Result<T, E> {
    fn with_context(self, context: impl FnOnce() -> String) -> AppResult<T> {
        self.map_err(|error| {
            AppError::msg(format!(
                "{}{}{}",
                context(),
                tr("：", ": "),
                error
            ))
        })
    }
}
