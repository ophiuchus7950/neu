//! Adblock engine facade.
//!
//! This module is the single integration point with Brave's `adblock` crate.
//! The engine itself is treated as a protected dependency: no rule semantics,
//! parsing or matching behaviour is reimplemented here. The facade only does
//! three things:
//!
//! * own an [`adblock::Engine`] and keep it in sync with configuration,
//! * translate webview request descriptions into [`adblock::request::Request`],
//! * translate [`adblock::cosmetic_filter_cache::UrlSpecificResources`] into
//!   JavaScript that the page can execute.
//!
//! Governing decisions are made entirely by the engine. In particular this
//! module never inspects filter syntax and never second-guesses a match.

mod antifp;
mod lists;
mod resources;

pub use antifp::ANTI_FINGERPRINT_SCRIPT;
pub use lists::{
    refresh, resolve, rule_count, FilterListSource, ListOrigin, ResolvedList, BUILTIN_LIST,
    CATALOGUE,
};
pub use resources::resolve as resolve_scriptlet_resources;

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Arc;

use adblock::lists::ParseOptions;
use adblock::request::Request;
use parking_lot::RwLock;

use crate::config::ShieldLevel;
use crate::error::{Error, Result};
use crate::state::{AdblockStats, StatsSnapshot};

/// Outcome of asking the engine about one request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// No blocking rule matched, or the engine is off for this site.
    Allow,
    /// A blocking rule matched.
    Block,
}

impl Verdict {
    /// Whether the request should be blocked.
    pub fn is_blocked(self) -> bool {
        matches!(self, Verdict::Block)
    }
}

/// Cosmetic payload to inject into a page after it loads.
#[derive(Debug, Clone, Default)]
pub struct CosmeticPayload {
    /// CSS rules that hide matched selectors.
    pub css: String,
    /// Scriptlet JavaScript, already combined into one program.
    pub script: String,
    /// Number of selectors in `css`.
    pub selectors: usize,
}

impl CosmeticPayload {
    /// Whether there is anything worth injecting.
    pub fn is_empty(&self) -> bool {
        self.css.is_empty() && self.script.is_empty()
    }
}

/// Configuration needed to build the engine.
// Debug intentionally not derived: adblock's Resource type lacks it.
#[derive(Clone)]
pub struct EngineConfig {
    /// Lists to load.
    pub lists: Vec<ResolvedList>,
    /// Registrable domains exempt from all blocking.
    pub allowlist: Vec<String>,
    /// Enable network filtering.
    pub enabled: bool,
    /// Enable element hiding.
    pub cosmetic: bool,
    /// Enable scriptlets.
    pub scriptlets: bool,
    /// Scriptlet resources (uBO scriptlets) the engine may inject.
    pub resources: Vec<adblock::resources::Resource>,
}

/// The browser's adblock engine.
pub struct AdblockEngine {
    inner: RwLock<adblock::Engine>,
    enabled: AtomicBool,
    cosmetic: AtomicBool,
    scriptlets: AtomicBool,
    /// Shield strictness: 0 = standard, 1 = aggressive.
    level: AtomicU8,
    /// Third-party script blocking (shields).
    block_scripts: AtomicBool,
    /// Anti-fingerprinting noise (shields).
    fingerprinting: AtomicBool,
    allowlist: RwLock<HashSet<String>>,
    stats: Arc<AdblockStats>,
    loaded: Vec<String>,
    rules: usize,
}

impl AdblockEngine {
    /// Build an engine from resolved filter lists.
    pub fn build(config: EngineConfig) -> Result<Arc<Self>> {
        let mut filter_set = adblock::FilterSet::new(false);
        let mut loaded = Vec::with_capacity(config.lists.len());
        let mut rules = 0usize;

        for list in &config.lists {
            let record = filter_set.add_filter_list(list.text.clone(), ParseOptions::default());
            rules += rule_count(std::slice::from_ref(list));
            tracing::info!(
                list = %list.title,
                origin = ?list.origin,
                index = record.source_index,
                "loaded filter list"
            );
            loaded.push(list.title.clone());
        }

        if loaded.is_empty() {
            return Err(Error::Adblock("no filter lists could be loaded".into()));
        }

        let mut engine = adblock::Engine::new_with_filter_set(filter_set);
        if !config.resources.is_empty() {
            engine.use_resources(config.resources);
        }
        let allowlist = config
            .allowlist
            .iter()
            .map(|domain| domain.trim().to_ascii_lowercase())
            .filter(|domain| !domain.is_empty())
            .collect();

        Ok(Arc::new(Self {
            inner: RwLock::new(engine),
            enabled: AtomicBool::new(config.enabled),
            cosmetic: AtomicBool::new(config.cosmetic),
            scriptlets: AtomicBool::new(config.scriptlets),
            level: AtomicU8::new(0),
            block_scripts: AtomicBool::new(false),
            fingerprinting: AtomicBool::new(true),
            allowlist: RwLock::new(allowlist),
            stats: Arc::new(AdblockStats::new(config.enabled)),
            loaded,
            rules,
        }))
    }

    /// Names of the lists currently loaded.
    pub fn loaded_lists(&self) -> &[String] {
        &self.loaded
    }

    /// Approximate number of rules loaded.
    pub fn rule_count(&self) -> usize {
        self.rules
    }

    /// Shared counters.
    pub fn stats(&self) -> Arc<AdblockStats> {
        Arc::clone(&self.stats)
    }

    /// Counter snapshot.
    pub fn snapshot(&self) -> StatsSnapshot {
        self.stats.snapshot()
    }

    /// Whether network filtering is active.
    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    /// Turn network filtering on or off.
    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
        self.stats.set_enabled(enabled);
    }

    /// Whether cosmetic filtering is active.
    pub fn cosmetic_enabled(&self) -> bool {
        self.cosmetic.load(Ordering::Relaxed)
    }

    /// Turn cosmetic filtering on or off.
    pub fn set_cosmetic(&self, enabled: bool) {
        self.cosmetic.store(enabled, Ordering::Relaxed);
    }

    /// Whether scriptlet injection is active.
    pub fn scriptlets_enabled(&self) -> bool {
        self.scriptlets.load(Ordering::Relaxed)
    }

    /// Turn scriptlet injection on or off.
    pub fn set_scriptlets(&self, enabled: bool) {
        self.scriptlets.store(enabled, Ordering::Relaxed);
    }

    /// Current shield strictness level.
    pub fn level(&self) -> ShieldLevel {
        if self.level.load(Ordering::Relaxed) == 1 {
            ShieldLevel::Aggressive
        } else {
            ShieldLevel::Standard
        }
    }

    /// Set the shield strictness level.
    pub fn set_level(&self, level: ShieldLevel) {
        let raw = match level {
            ShieldLevel::Standard => 0,
            ShieldLevel::Aggressive => 1,
        };
        self.level.store(raw, Ordering::Relaxed);
    }

    /// Whether third-party script blocking is configured.
    pub fn block_scripts_enabled(&self) -> bool {
        self.block_scripts.load(Ordering::Relaxed)
    }

    /// Turn third-party script blocking on or off.
    pub fn set_block_scripts(&self, enabled: bool) {
        self.block_scripts.store(enabled, Ordering::Relaxed);
    }

    /// Whether anti-fingerprinting is configured.
    pub fn fingerprinting_enabled(&self) -> bool {
        self.fingerprinting.load(Ordering::Relaxed)
    }

    /// Turn anti-fingerprinting on or off.
    pub fn set_fingerprinting(&self, enabled: bool) {
        self.fingerprinting.store(enabled, Ordering::Relaxed);
    }

    /// Whether third-party script blocking is in effect.
    ///
    /// Aggressive forces it on regardless of the per-feature flag.
    pub fn effective_block_scripts(&self) -> bool {
        self.level() == ShieldLevel::Aggressive || self.block_scripts_enabled()
    }

    /// Whether anti-fingerprinting is in effect.
    ///
    /// Aggressive forces it on regardless of the per-feature flag.
    pub fn effective_fingerprinting(&self) -> bool {
        self.level() == ShieldLevel::Aggressive || self.fingerprinting_enabled()
    }

    /// Current allowlist, sorted for stable display.
    pub fn allowlist(&self) -> Vec<String> {
        let mut list: Vec<String> = self.allowlist.read().iter().cloned().collect();
        list.sort();
        list
    }

    /// Add a registrable domain to the allowlist.
    pub fn allow(&self, domain: &str) {
        let domain = domain.trim().to_ascii_lowercase();
        if !domain.is_empty() {
            self.allowlist.write().insert(domain);
        }
    }

    /// Remove a registrable domain from the allowlist.
    pub fn disallow(&self, domain: &str) {
        let domain = domain.trim().to_ascii_lowercase();
        self.allowlist.write().remove(&domain);
    }

    /// Whether `url`'s registrable domain is allowlisted.
    pub fn is_allowlisted(&self, url: &str) -> bool {
        let Some(domain) = registrable_domain(url) else {
            return false;
        };
        self.allowlist.read().contains(&domain)
    }

    /// Ask the engine whether one request should be blocked.
    ///
    /// `request_type` uses the filter-list vocabulary: `document`, `script`,
    /// `image`, `stylesheet`, `font`, `media`, `xmlhttprequest`, `subdocument`,
    /// `websocket`, `ping`, `other`.
    pub fn check(&self, url: &str, source_url: &str, request_type: &str, method: &str) -> Verdict {
        if !self.is_enabled() || self.is_allowlisted(source_url) || self.is_allowlisted(url) {
            return Verdict::Allow;
        }

        // Shield rule: Block Scripts is all-scripts, not third-party only —
        // no script request reaches the engine while it is in effect.
        if self.effective_block_scripts() && request_type.eq_ignore_ascii_case("script") {
            self.stats.record_check(true);
            return Verdict::Block;
        }

        let Ok(request) = Request::new(url, source_url, request_type, method) else {
            // The engine cannot evaluate malformed requests; letting them pass
            // keeps the browser usable and matches uBlock behaviour.
            return Verdict::Allow;
        };

        let blocked = {
            let engine = self.inner.read();
            engine.check_network_request(&request).should_block()
        };

        self.stats.record_check(blocked);
        if blocked {
            Verdict::Block
        } else {
            Verdict::Allow
        }
    }

    /// Cosmetic rules for `url`, ready to inject.
    pub fn cosmetic_for(&self, url: &str) -> CosmeticPayload {
        if url.is_empty() || !self.cosmetic_enabled() || self.is_allowlisted(url) {
            return CosmeticPayload::default();
        }

        let resources = {
            let engine = self.inner.read();
            engine.url_cosmetic_resources(url)
        };

        let mut selectors: Vec<String> = resources.hide_selectors.into_iter().collect();
        selectors.sort_unstable();
        selectors.dedup();

        let mut css = String::new();
        for selector in &selectors {
            css.push_str(selector);
            css.push_str("{display:none !important}\n");
        }

        let script = if self.scriptlets_enabled() {
            resources.injected_script
        } else {
            String::new()
        };

        self.stats
            .record_cosmetic(selectors.len() as u64, !script.is_empty());

        CosmeticPayload {
            css,
            script,
            selectors: selectors.len(),
        }
    }

    /// Build the JavaScript that applies a cosmetic payload to the current page.
    pub fn injection_script(payload: &CosmeticPayload) -> Option<String> {
        if payload.is_empty() {
            return None;
        }

        let mut script = String::from("(function(){\n");
        if !payload.css.is_empty() {
            let css = serde_json::to_string(&payload.css).unwrap_or_else(|_| "\"\"".to_string());
            script.push_str(
                "try{var d=document.getElementById('neu-cosmetic');\
                 if(!d){d=document.createElement('style');d.id='neu-cosmetic';\
                 (document.head||document.documentElement).appendChild(d);}\
                 d.textContent=",
            );
            script.push_str(&css);
            script.push_str(";}catch(e){}\n");
        }
        if !payload.script.is_empty() {
            script.push_str("try{\n");
            script.push_str(&payload.script);
            script.push_str("\n}catch(e){}\n");
        }
        script.push_str("})();");
        Some(script)
    }
}

/// Extract the registrable domain of `url` using the engine's public suffix
/// list, so allowlist entries behave the way users expect
/// (`example.com` also covers `ads.example.com`).
pub fn registrable_domain(url: &str) -> Option<String> {
    adblock::url_parser::parse_url(url).map(|parsed| parsed.domain().to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]
    use super::*;

    fn engine(rules: &str) -> Arc<AdblockEngine> {
        AdblockEngine::build(EngineConfig {
            lists: vec![ResolvedList {
                id: "test".into(),
                title: "test".into(),
                origin: ListOrigin::Custom,
                text: rules.to_string(),
            }],
            allowlist: Vec::new(),
            enabled: true,
            cosmetic: true,
            scriptlets: true,
            resources: Vec::new(),
        })
        .expect("engine should build")
    }

    #[test]
    fn blocks_matching_request() {
        let engine = engine("||ads.example.com^");
        assert_eq!(
            engine.check(
                "https://ads.example.com/banner.js",
                "https://news.example.org/",
                "script",
                "get"
            ),
            Verdict::Block
        );
        assert_eq!(
            engine.check(
                "https://news.example.org/app.js",
                "https://news.example.org/",
                "script",
                "get"
            ),
            Verdict::Allow
        );
    }

    #[test]
    fn honours_exception_rules() {
        let engine = engine("||ads.example.com^\n@@||ads.example.com/allowed^\n");
        assert_eq!(
            engine.check(
                "https://ads.example.com/allowed/banner.js",
                "https://news.example.org/",
                "script",
                "get"
            ),
            Verdict::Allow
        );
    }

    #[test]
    fn honours_allowlist_by_registrable_domain() {
        let engine = engine("||ads.example.com^");
        engine.allow("example.org");
        assert_eq!(
            engine.check(
                "https://ads.example.com/banner.js",
                "https://news.example.org/",
                "script",
                "get"
            ),
            Verdict::Allow
        );
        assert!(engine.allowlist().contains(&"example.org".to_string()));
        engine.disallow("example.org");
        assert!(!engine.is_allowlisted("https://news.example.org/"));
    }

    #[test]
    fn disabled_engine_allows_everything() {
        let engine = engine("||ads.example.com^");
        engine.set_enabled(false);
        assert_eq!(
            engine.check(
                "https://ads.example.com/banner.js",
                "https://news.example.org/",
                "script",
                "get"
            ),
            Verdict::Allow
        );
    }

    #[test]
    fn cosmetic_rules_are_extracted() {
        let engine = engine("example.org##.ad-banner\nexample.org##.sponsor\n");
        let payload = engine.cosmetic_for("https://example.org/");
        assert_eq!(payload.selectors, 2);
        assert!(payload.css.contains(".ad-banner"));
        assert!(payload.css.contains(".sponsor"));
        assert!(AdblockEngine::injection_script(&payload).is_some());
    }

    #[test]
    fn counts_blocked_requests() {
        let engine = engine("||ads.example.com^");
        let _ = engine.check(
            "https://ads.example.com/a.js",
            "https://example.org/",
            "script",
            "get",
        );
        let _ = engine.check(
            "https://example.org/b.js",
            "https://example.org/",
            "script",
            "get",
        );
        let snapshot = engine.snapshot();
        assert_eq!(snapshot.checked, 2);
        assert_eq!(snapshot.blocked, 1);
    }

    #[test]
    fn registrable_domain_uses_public_suffix_list() {
        assert_eq!(
            registrable_domain("https://a.b.example.co.uk/path").as_deref(),
            Some("example.co.uk")
        );
        assert_eq!(registrable_domain("not a url"), None);
    }

    #[test]
    fn shield_level_blocks_all_scripts() {
        let engine = engine("||ads.example.com^");
        // Standard level without the flag: scripts pass.
        assert_eq!(
            engine.check(
                "https://tracker.example.com/t.js",
                "https://news.example.org/",
                "script",
                "get"
            ),
            Verdict::Allow
        );
        // The flag alone is enough.
        engine.set_block_scripts(true);
        assert_eq!(
            engine.check(
                "https://tracker.example.com/t.js",
                "https://news.example.org/",
                "script",
                "get"
            ),
            Verdict::Block
        );
        // First-party scripts are blocked too: Block Scripts is all-scripts.
        assert_eq!(
            engine.check(
                "https://news.example.org/app.js",
                "https://news.example.org/",
                "script",
                "get"
            ),
            Verdict::Block
        );
        // Aggressive forces the flag back on even after it is cleared.
        engine.set_block_scripts(false);
        engine.set_level(crate::config::ShieldLevel::Aggressive);
        assert_eq!(
            engine.check(
                "https://tracker.example.com/t.js",
                "https://news.example.org/",
                "script",
                "get"
            ),
            Verdict::Block
        );
        assert!(engine.effective_fingerprinting());
    }
}
