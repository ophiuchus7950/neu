//! Error types for neu-browser.

use std::path::PathBuf;

use thiserror::Error;

/// Convenience alias used throughout the crate.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Every fallible operation in neu-browser funnels through this type.
#[derive(Debug, Error)]
pub enum Error {
    /// Filesystem failure, annotated with the path that failed.
    #[error("i/o error at {path}: {source}")]
    Io {
        /// Path that was being accessed.
        path: PathBuf,
        /// Underlying operating-system error.
        #[source]
        source: std::io::Error,
    },

    /// Malformed or contradictory configuration.
    #[error("configuration error: {0}")]
    Config(String),

    /// The adblock engine could not be initialised or queried.
    #[error("adblock error: {0}")]
    Adblock(String),

    /// The platform webview rejected an operation.
    #[error("webview error: {0}")]
    WebView(#[from] wry::Error),

    /// Window creation or geometry failure.
    #[error("window error: {0}")]
    Window(String),

    /// JSON de/serialisation failure.
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),

    /// TOML deserialisation failure.
    #[error("toml error: {0}")]
    Toml(#[from] toml::de::Error),

    /// TOML serialisation failure.
    #[error("toml encode error: {0}")]
    TomlEncode(#[from] toml::ser::Error),

    /// The user (or a page) supplied something that is not a URL.
    #[error("invalid url: {0}")]
    Url(#[from] url::ParseError),

    /// A filter list could not be fetched.
    #[error("network error: {0}")]
    Network(String),
}

impl Error {
    /// Build an [`Error::Io`] from a path and the originating error.
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}
