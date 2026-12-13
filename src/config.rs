//! Persistent configuration.
//!
//! Configuration lives in a single TOML file inside the platform config
//! directory. Everything has a working default, so a missing file is not an
//! error — it is simply recreated on first save.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// Height of the browser chrome (tab strip + toolbar), in logical pixels.
pub const CHROME_HEIGHT: f32 = 84.0;

/// Top-level configuration document.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Window geometry.
    pub window: WindowConfig,
    /// Browsing behaviour.
    pub browser: BrowserConfig,
    /// Adblock behaviour.
    pub adblock: AdblockConfig,
    /// Tab resource management.
    pub resources: ResourceConfig,
}

/// How tab resources are decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResourceMode {
    /// The browser decides.
    #[default]
    Auto,
    /// The user decides per tab.
    Manual,
}

/// Rules used in auto mode.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AutoRules {
    /// Freeze tabs that have been idle for a while.
    pub freeze_idle: bool,
    /// Throttle tabs in the background.
    pub throttle_background: bool,
    /// Never throttle audible tabs.
    pub keep_audio: bool,
    /// Cull idle tabs when memory is over the ceiling.
    pub cull_over_ceiling: bool,
    /// Cap the memory budget of background tabs.
    pub cap_background: bool,
}

impl Default for AutoRules {
    fn default() -> Self {
        Self {
            freeze_idle: true,
            throttle_background: true,
            keep_audio: true,
            cull_over_ceiling: true,
            cap_background: true,
        }
    }
}

/// Resource management configuration.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ResourceConfig {
    /// Whether rules are automatic or manual.
    pub mode: ResourceMode,
    /// Auto-mode rules.
    pub auto: AutoRules,
}

/// Window geometry and appearance.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WindowConfig {
    /// Initial width in logical pixels.
    pub width: f32,
    /// Initial height in logical pixels.
    pub height: f32,
    /// Start maximised.
    pub maximized: bool,
    /// UI colour scheme.
    pub theme: Theme,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            width: 1280.0,
            height: 820.0,
            maximized: false,
            theme: Theme::System,
        }
    }
}

/// Colour scheme selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Follow the operating system.
    System,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

/// Browsing behaviour.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BrowserConfig {
    /// Page opened for a new tab.
    pub homepage: String,
    /// Search template; `%s` is replaced with the percent-encoded query.
    pub search_template: String,
    /// Restore the previous session on launch.
    pub restore_session: bool,
    /// Keep a local history of visited pages.
    pub save_history: bool,
    /// Send a `Do Not Track` header where the engine allows it.
    pub do_not_track: bool,
}

impl Default for BrowserConfig {
    fn default() -> Self {
        Self {
            homepage: "neu://newtab/".to_string(),
            search_template: "https://search.brave.com/search?q=%s".to_string(),
            restore_session: false,
            save_history: true,
            do_not_track: true,
        }
    }
}

/// Shield strictness level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShieldLevel {
    /// List rules plus sensible defaults.
    #[default]
    Standard,
    /// Forces script blocking and anti-fingerprinting on everywhere.
    Aggressive,
}

impl ShieldLevel {
    /// Canonical name used in configuration and IPC.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Aggressive => "aggressive",
        }
    }
}

/// Adblock behaviour.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AdblockConfig {
    /// Master switch.
    pub enabled: bool,
    /// Apply element-hiding rules.
    pub cosmetic_filtering: bool,
    /// Inject scriptlet rules.
    pub scriptlets: bool,
    /// Shield strictness.
    pub level: ShieldLevel,
    /// Block third-party scripts (shields).
    pub block_scripts: bool,
    /// Noise third-party fingerprinting (shields).
    pub block_fingerprinting: bool,
    /// Per-site allowlist (registrable domains).
    pub allowlist: Vec<String>,
    /// Extra filter lists to load at start-up.
    pub extra_lists: Vec<String>,
}

impl Default for AdblockConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            cosmetic_filtering: true,
            scriptlets: true,
            level: ShieldLevel::Standard,
            block_scripts: false,
            block_fingerprinting: true,
            allowlist: Vec::new(),
            extra_lists: vec![
                "easylist".into(),
                "easyprivacy".into(),
                "quick-fixes".into(),
            ],
        }
    }
}

impl Config {
    /// Read configuration from `path`, falling back to defaults when absent.
    pub fn load(path: &Path) -> Result<Self> {
        match fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).map_err(Error::from),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(Error::io(path, e)),
        }
    }

    /// Write configuration to `path`, creating parent directories.
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
        }
        let text = toml::to_string_pretty(self)?;
        fs::write(path, text).map_err(|e| Error::io(path, e))
    }
}

/// Filesystem locations owned by the browser.
#[derive(Debug, Clone)]
pub struct Paths {
    /// Root configuration directory.
    pub config_dir: PathBuf,
    /// Root data directory (history, bookmarks, cached filter lists).
    pub data_dir: PathBuf,
}

impl Paths {
    /// Resolve the platform directories, falling back to the working directory.
    pub fn resolve() -> Self {
        match directories::ProjectDirs::from("org", "neu", "neu-browser") {
            Some(dirs) => Self {
                config_dir: dirs.config_dir().to_path_buf(),
                data_dir: dirs.data_dir().to_path_buf(),
            },
            None => Self {
                config_dir: PathBuf::from(".neu-browser"),
                data_dir: PathBuf::from(".neu-browser"),
            },
        }
    }

    /// `config.toml`.
    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.toml")
    }

    /// Directory holding cached filter list text.
    pub fn filter_dir(&self) -> PathBuf {
        self.data_dir.join("filters")
    }

    /// `history.json`.
    pub fn history_file(&self) -> PathBuf {
        self.data_dir.join("history.json")
    }

    /// `bookmarks.json`.
    pub fn bookmarks_file(&self) -> PathBuf {
        self.data_dir.join("bookmarks.json")
    }
}
