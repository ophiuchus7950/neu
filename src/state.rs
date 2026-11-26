//! Shared runtime state: tab metadata and blocking statistics.
//!
//! Live webviews are owned by [`crate::browser::Browser`]; this module only
//! holds the plain data that the chrome UI needs to render.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

/// Stable identifier for a tab, unique for the lifetime of the process.
pub type TabId = u64;

/// Resource priority for CPU and network scheduling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    /// Background-friendly.
    Low,
    /// Engine default.
    #[default]
    Normal,
    /// Keep responsive at all costs.
    High,
}

/// Memory budget tier for a tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MemoryTier {
    /// Smallest budget.
    Compact,
    /// Engine default.
    #[default]
    Normal,
    /// Largest budget.
    Generous,
}

/// Everything the chrome UI needs to draw one tab.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabInfo {
    /// Identifier.
    pub id: TabId,
    /// Document title, or the URL when the page has no title.
    pub title: String,
    /// Current URL.
    pub url: String,
    /// Whether the main document is still loading.
    pub loading: bool,
    /// Whether history allows going back.
    pub can_go_back: bool,
    /// Whether history allows going forward.
    pub can_go_forward: bool,
    /// Exempt from automatic resource rules.
    pub pinned: bool,
    /// Currently frozen.
    pub frozen: bool,
    /// Memory budget tier.
    pub tier: MemoryTier,
    /// CPU priority.
    pub cpu: Priority,
    /// Network priority.
    pub net: Priority,
}

impl TabInfo {
    /// A blank tab pointing at the new-tab page.
    pub fn blank(id: TabId, url: impl Into<String>) -> Self {
        Self {
            id,
            title: "New Tab".to_string(),
            url: url.into(),
            loading: false,
            can_go_back: false,
            can_go_forward: false,
            pinned: false,
            frozen: false,
            tier: MemoryTier::default(),
            cpu: Priority::default(),
            net: Priority::default(),
        }
    }
}

/// Counters describing what the adblock engine has done.
///
/// Updated from webview callbacks, so every field is atomic.
#[derive(Debug, Default)]
pub struct AdblockStats {
    /// Requests evaluated by the engine.
    pub checked: AtomicU64,
    /// Requests the engine asked us to block.
    pub blocked: AtomicU64,
    /// Pages that had cosmetic rules injected.
    pub pages_with_cosmetics: AtomicU64,
    /// Individual selectors injected.
    pub selectors_injected: AtomicU64,
    /// Scriptlet payloads injected.
    pub scriptlets_injected: AtomicU64,
    /// Engine enabled at runtime.
    enabled: AtomicBool,
}

impl AdblockStats {
    /// Create counters with the engine enabled flag set.
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled: AtomicBool::new(enabled),
            ..Self::default()
        }
    }

    /// Record one evaluated request.
    pub fn record_check(&self, blocked: bool) {
        self.checked.fetch_add(1, Ordering::Relaxed);
        if blocked {
            self.blocked.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Record a cosmetic injection pass.
    pub fn record_cosmetic(&self, selectors: u64, scriptlets: bool) {
        if selectors == 0 && !scriptlets {
            return;
        }
        self.pages_with_cosmetics.fetch_add(1, Ordering::Relaxed);
        self.selectors_injected
            .fetch_add(selectors, Ordering::Relaxed);
        if scriptlets {
            self.scriptlets_injected.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Enable or disable counting at runtime.
    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    /// Whether the engine is currently active.
    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    /// Point-in-time copy suitable for serialisation.
    pub fn snapshot(&self) -> StatsSnapshot {
        StatsSnapshot {
            checked: self.checked.load(Ordering::Relaxed),
            blocked: self.blocked.load(Ordering::Relaxed),
            pages_with_cosmetics: self.pages_with_cosmetics.load(Ordering::Relaxed),
            selectors_injected: self.selectors_injected.load(Ordering::Relaxed),
            scriptlets_injected: self.scriptlets_injected.load(Ordering::Relaxed),
            enabled: self.is_enabled(),
        }
    }
}

/// Serialisable snapshot of [`AdblockStats`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StatsSnapshot {
    /// Requests evaluated.
    pub checked: u64,
    /// Requests blocked.
    pub blocked: u64,
    /// Pages with cosmetic rules.
    pub pages_with_cosmetics: u64,
    /// Selectors applied.
    pub selectors_injected: u64,
    /// Scriptlets applied.
    pub scriptlets_injected: u64,
    /// Whether the engine is enabled.
    pub enabled: bool,
}

impl StatsSnapshot {
    /// Block ratio in the range `0.0..=1.0`.
    pub fn block_ratio(&self) -> f64 {
        if self.checked == 0 {
            0.0
        } else {
            self.blocked as f64 / self.checked as f64
        }
    }
}
