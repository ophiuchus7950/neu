//! Browser orchestration: one tao window, an HTML chrome strip, and one child
//! webview per tab.
//!
//! # Threading model
//!
//! Everything runs on the tao event-loop thread. Webview callbacks run on that
//! same thread, so they must never mutate the browser directly — doing so would
//! mean borrowing state that is already borrowed. Instead callbacks push an
//! [`Action`] onto a queue and wake the event loop, which drains the queue at a
//! safe point. This keeps every mutation in one place and makes the callback
//! closures trivially `'static`.

mod tabs;

#[cfg(windows)]
mod net;

pub use tabs::Tab;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tao::event_loop::EventLoopProxy;
use tao::window::{Window, WindowBuilder};
use wry::{Rect, WebView, WebViewBuilder};

use crate::adblock::AdblockEngine;
use crate::config::{
    AdblockConfig, AutoRules, BrowserConfig, Config, Paths, ResourceConfig, ResourceMode,
    ShieldLevel, WindowConfig, CHROME_HEIGHT,
};
use crate::error::{Error, Result};
use crate::state::{AdblockStats, MemoryTier, Priority, TabId, TabInfo};
use crate::storage::Storage;

/// Vertical space the menu dropdown needs below the strip, in logical pixels.
const MENU_HEIGHT: f64 = 340.0;

/// Events delivered to the tao event loop by the browser.
#[derive(Debug, Clone, Copy)]
pub enum AppEvent {
    /// Work is pending; drain the action queue and refresh the chrome.
    Wake,
}

/// A queued mutation produced by a webview callback.
#[derive(Debug)]
pub enum Action {
    /// The chrome UI sent a command.
    Chrome(ChromeCommand),
    /// An internal page sent a command over its own IPC bridge.
    Page {
        /// Sending tab.
        tab: TabId,
        /// The command.
        command: ChromeCommand,
    },
    /// An internal page called the IPC bridge (`shields.*`, `adblock.*`, ...).
    /// A `None` tab means the chrome webview sent it.
    Ipc {
        /// Sending tab, if it came from a page.
        tab: Option<TabId>,
        /// Request identifier echoed back to the caller.
        id: String,
        /// Namespaced method, for example `shields.set`.
        method: String,
        /// Call arguments.
        params: serde_json::Value,
    },
    /// A tab started or finished loading a document.
    Load { tab: TabId, url: String },
    /// A tab's document title changed.
    Title { tab: TabId, title: String },
    /// A tab navigated to a URL.
    Url { tab: TabId, url: String },
    /// A tab's navigation was cancelled by the adblock engine.
    Blocked { tab: TabId, url: String },
    /// Cosmetic rules are ready to inject into a freshly loaded document.
    Cosmetic { tab: TabId, url: String },
}

/// Commands accepted from the chrome UI over IPC.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase")]
pub enum ChromeCommand {
    /// Load a URL or search query.
    Navigate {
        /// User input from the address bar.
        url: String,
    },
    /// Go back in the active tab.
    Back,
    /// Go forward in the active tab.
    Forward,
    /// Reload the active tab.
    Reload,
    /// Open a new tab.
    NewTab {
        /// Optional URL; defaults to the homepage.
        url: Option<String>,
    },
    /// Close a tab.
    CloseTab {
        /// Tab to close.
        id: u64,
    },
    /// Focus a tab.
    SelectTab {
        /// Tab to focus.
        id: u64,
    },
    /// Enable or disable blocking for the whole browser.
    ToggleShields {
        /// Desired state.
        enabled: bool,
    },
    /// Enable or disable cosmetic filtering.
    ToggleCosmetic {
        /// Desired state.
        enabled: bool,
    },
    /// Always allow the current site.
    AllowSite {
        /// Registrable domain.
        domain: String,
    },
    /// Stop always allowing a site.
    RemoveSite {
        /// Registrable domain.
        domain: String,
    },
    /// Open an internal page in the active tab.
    Open {
        /// Page name, for example `settings`.
        page: String,
    },
    /// Bookmark the active page.
    Bookmark,
    /// Remove a bookmark by URL.
    Unbookmark {
        /// Bookmarked URL.
        url: String,
    },
    /// Clear the visit history.
    ClearHistory,
    /// Open or close the menu dropdown.
    Menu {
        /// Desired visibility.
        open: bool,
    },
    /// Switch resource mode.
    ResourceMode {
        /// New mode.
        mode: ResourceMode,
    },
    /// Change a tab's memory tier.
    SetTabTier {
        /// Target tab.
        id: TabId,
        /// New tier.
        tier: MemoryTier,
    },
    /// Change a tab's CPU or network priority.
    SetTabPriority {
        /// Target tab.
        id: TabId,
        /// Which knob.
        kind: PriorityKind,
        /// New level.
        level: Priority,
    },
    /// Freeze a tab (or thaw it).
    FreezeTab {
        /// Target tab.
        id: TabId,
    },
    /// Pin or unpin a tab.
    PinTab {
        /// Target tab.
        id: TabId,
        /// Pinned state.
        on: bool,
    },
    /// Flip an auto-mode rule.
    ToggleAutoRule {
        /// Rule name.
        rule: String,
        /// New state.
        on: bool,
    },
    /// Freeze idle, unpinned, unfrozen background tabs.
    CullIdle,
    /// The chrome page finished loading.
    Ready,
}

/// Which priority knob a [`ChromeCommand::SetTabPriority`] targets.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PriorityKind {
    /// CPU scheduling.
    Cpu,
    /// Network scheduling.
    Net,
}

/// IPC envelope used by internal pages: `{type, id, method, params}`.
#[derive(Debug, Deserialize)]
struct IpcRequest {
    /// Always `neu-ipc-request`; anything else is not ours.
    #[serde(rename = "type")]
    kind: String,
    /// Request identifier, echoed in the response.
    id: String,
    /// Namespaced method, for example `shields.getState`.
    method: String,
    /// Call arguments.
    #[serde(default)]
    params: serde_json::Value,
}

/// Result of an IPC call, ready to post back to the requesting page.
type IpcResult = std::result::Result<serde_json::Value, String>;

/// Browser state shared with webview callbacks.
pub struct Shared {
    actions: RefCell<VecDeque<Action>>,
    proxy: EventLoopProxy<AppEvent>,
}

impl Shared {
    fn push(&self, action: Action) {
        self.actions.borrow_mut().push_back(action);
        let _ = self.proxy.send_event(AppEvent::Wake);
    }

    fn drain(&self) -> Vec<Action> {
        self.actions.borrow_mut().drain(..).collect()
    }
}

/// Snapshot handed to the chrome UI on every render.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ChromeState {
    tabs: Vec<TabInfo>,
    active: TabId,
    url: String,
    title: String,
    loading: bool,
    shields: bool,
    cosmetic: bool,
    /// Shield strictness level, `"standard"` or `"aggressive"`.
    level: &'static str,
    /// Third-party script blocking, as in effect (aggressive forces it on).
    block_scripts: bool,
    /// Anti-fingerprinting, as in effect.
    block_fingerprinting: bool,
    blocked: u64,
    allowlisted: bool,
    bookmarks: usize,
    mode: ResourceMode,
    auto_rules: AutoRules,
}

/// The running browser.
pub struct Browser {
    window: Window,
    chrome: WebView,
    tabs: Vec<Tab>,
    active: usize,
    engine: Arc<AdblockEngine>,
    stats: Arc<AdblockStats>,
    store: Storage,
    paths: Paths,
    config: Config,
    shared: Rc<Shared>,
    next_id: TabId,
    scale: f64,
    bookmarks: usize,
    menu_open: bool,
    chrome_hwnd: Option<isize>,
}

impl Browser {
    /// Create the window, the chrome webview and the first tab.
    pub fn new(
        window: Window,
        engine: Arc<AdblockEngine>,
        store: Storage,
        paths: Paths,
        config: Config,
        proxy: EventLoopProxy<AppEvent>,
    ) -> Result<Self> {
        let shared = Rc::new(Shared {
            actions: RefCell::new(VecDeque::new()),
            proxy,
        });
        let scale = window.scale_factor();
        let stats = engine.stats();
        let bookmarks = store.load_bookmarks().map_or(0, |b| b.len());

        let size = window.inner_size();
        let chrome_height = (CHROME_HEIGHT as f64 * scale).round();
        let bounds = rect(0.0, 0.0, size.width as f64, chrome_height);
        let chrome = build_chrome(&window, Rc::clone(&shared), bounds)?;
        let chrome_hwnd = chrome_hwnd_of(&window);

        let mut browser = Self {
            window,
            chrome,
            tabs: Vec::new(),
            active: 0,
            engine,
            stats,
            store,
            paths,
            config,
            shared,
            next_id: 1,
            scale,
            bookmarks,
            menu_open: false,
            chrome_hwnd,
        };

        let homepage = browser.config.browser.homepage.clone();
        browser.open_tab(Some(&homepage))?;
        browser.layout();
        Ok(browser)
    }

    /// The tao window.
    pub fn window(&self) -> &Window {
        &self.window
    }

    /// Process queued actions; call whenever an [`AppEvent::Wake`] arrives.
    pub fn drain(&mut self) {
        for action in self.shared.drain() {
            if let Err(error) = self.apply(action) {
                tracing::warn!(%error, "action failed");
            }
        }
        self.sync_chrome();
    }

    /// Recompute webview geometry after a resize or DPI change.
    pub fn layout(&mut self) {
        self.scale = self.window.scale_factor();
        let size = self.window.inner_size();
        let width = size.width as f64;
        let height = size.height as f64;
        let chrome_height = (CHROME_HEIGHT as f64 * self.scale).round();

        // While the menu is open the chrome webview grows over the page so the
        // dropdown is not clipped by its own 84px bounds.
        let chrome_overlay = if self.menu_open {
            (chrome_height + MENU_HEIGHT * self.scale).min(height)
        } else {
            chrome_height
        };
        set_bounds(&self.chrome, 0.0, 0.0, width, chrome_overlay);

        let content_height = (height - chrome_height).max(1.0);
        for (index, tab) in self.tabs.iter().enumerate() {
            if index == self.active {
                set_bounds(&tab.webview, 0.0, chrome_height, width, content_height);
                let _ = tab.webview.set_visible(true);
            } else {
                let _ = tab.webview.set_visible(false);
            }
        }
    }

    /// The configuration in effect.
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// The persisted store.
    pub fn store(&self) -> &Storage {
        &self.store
    }

    /// The adblock engine.
    pub fn engine(&self) -> &Arc<AdblockEngine> {
        &self.engine
    }

    fn apply(&mut self, action: Action) -> Result<()> {
        match action {
            Action::Chrome(command) => self.apply_command(command),
            Action::Page { tab, command } => {
                // Only our own compiled pages may drive the browser; a remote
                // site cannot reach this bridge in the first place, but the URL
                // check makes the trust boundary explicit.
                let internal = self
                    .tabs
                    .iter()
                    .find(|t| t.id == tab)
                    .is_some_and(|t| t.info.url.starts_with("neu://"));
                if internal {
                    self.apply_command(command)
                } else {
                    tracing::warn!("page command rejected: not an internal page");
                    Ok(())
                }
            }
            Action::Ipc {
                tab,
                id,
                method,
                params,
            } => {
                // Same trust boundary as [`Action::Page`]: the chrome webview
                // is always ours, but a tab must be on an internal page.
                if let Some(tab) = tab {
                    let internal = self
                        .tabs
                        .iter()
                        .find(|t| t.id == tab)
                        .is_some_and(|t| t.info.url.starts_with("neu://"));
                    if !internal {
                        tracing::warn!("page ipc rejected: not an internal page");
                        return Ok(());
                    }
                }
                self.handle_ipc(tab, id, method, params)
            }
            Action::Load { tab, url } => {
                let mut visit: Option<(String, String)> = None;
                if let Some(t) = self.tab_mut(tab) {
                    let shown = display_form(&url);
                    t.info.url = shown.clone();
                    t.info.loading = false;
                    if t.info.title.is_empty() {
                        t.info.title = shown.clone();
                    }
                    t.record(&shown);
                    visit = Some((t.info.url.clone(), t.info.title.clone()));
                }
                if let Some((url, title)) = visit {
                    self.record_visit(&url, &title);
                }
                Ok(())
            }
            Action::Title { tab, title } => {
                if let Some(t) = self.tab_mut(tab) {
                    t.info.title = if title.trim().is_empty() {
                        t.info.url.clone()
                    } else {
                        title
                    };
                }
                Ok(())
            }
            Action::Url { tab, url } => {
                if let Some(t) = self.tab_mut(tab) {
                    t.info.url = display_form(&url);
                    t.info.loading = true;
                }
                Ok(())
            }
            Action::Blocked { tab, url } => {
                tracing::info!(%url, "navigation blocked");
                // The page reads the blocked address from its query string.
                let query = percent_encode(&url);
                if let Some(t) = self.tab_mut(tab) {
                    t.webview
                        .load_url(&http_form(&format!("neu://blocked/?url={query}")))?;
                }
                Ok(())
            }
            Action::Cosmetic { tab, url } => {
                let payload = self.engine.cosmetic_for(&url);
                let Some(script) = AdblockEngine::injection_script(&payload) else {
                    return Ok(());
                };
                if let Some(t) = self.tab_mut(tab) {
                    t.webview.evaluate_script(&script)?;
                }
                Ok(())
            }
        }
    }

    fn apply_command(&mut self, command: ChromeCommand) -> Result<()> {
        match command {
            ChromeCommand::Navigate { url } => self.navigate(&url),
            ChromeCommand::Back => {
                if let Some(tab) = self.tabs.get_mut(self.active) {
                    if tab.go_back() {
                        tab.webview.evaluate_script("history.back()")?;
                    }
                }
                Ok(())
            }
            ChromeCommand::Forward => {
                if let Some(tab) = self.tabs.get_mut(self.active) {
                    if tab.go_forward() {
                        tab.webview.evaluate_script("history.forward()")?;
                    }
                }
                Ok(())
            }
            ChromeCommand::Reload => self.active_script("location.reload()"),
            ChromeCommand::NewTab { url } => {
                let target = url.unwrap_or_else(|| self.config.browser.homepage.clone());
                self.open_tab(Some(&target))?;
                self.layout();
                Ok(())
            }
            ChromeCommand::CloseTab { id } => {
                self.close_tab(id);
                Ok(())
            }
            ChromeCommand::SelectTab { id } => {
                if let Some(index) = self.tabs.iter().position(|t| t.id == id) {
                    self.active = index;
                    let _ = self.tabs[index].webview.set_visible(true);
                    let _ = self.tabs[index].webview.focus();
                    self.layout();
                }
                Ok(())
            }
            ChromeCommand::ToggleShields { enabled } => {
                self.engine.set_enabled(enabled);
                self.config.adblock.enabled = enabled;
                self.save_config();
                Ok(())
            }
            ChromeCommand::ToggleCosmetic { enabled } => {
                self.engine.set_cosmetic(enabled);
                self.config.adblock.cosmetic_filtering = enabled;
                self.save_config();
                Ok(())
            }
            ChromeCommand::AllowSite { domain } => {
                self.engine.allow(&domain);
                self.config.adblock.allowlist = self.engine.allowlist();
                self.save_config();
                Ok(())
            }
            ChromeCommand::RemoveSite { domain } => {
                self.engine.disallow(&domain);
                self.config.adblock.allowlist = self.engine.allowlist();
                self.save_config();
                Ok(())
            }
            ChromeCommand::Open { page } => {
                self.navigate(&format!("neu://{page}/"))?;
                Ok(())
            }
            ChromeCommand::Bookmark => {
                if let Some(tab) = self.tabs.get(self.active) {
                    if let Err(error) = self.store.add_bookmark(&tab.info.url, &tab.info.title) {
                        tracing::warn!(%error, "bookmark failed");
                    }
                    self.bookmarks = self.store.load_bookmarks().map_or(0, |b| b.len());
                }
                Ok(())
            }
            ChromeCommand::Unbookmark { url } => {
                if let Err(error) = self.store.remove_bookmark(&url) {
                    tracing::warn!(%error, "unbookmark failed");
                }
                self.bookmarks = self.store.load_bookmarks().map_or(0, |b| b.len());
                Ok(())
            }
            ChromeCommand::ClearHistory => {
                if let Err(error) = self.store.save_history(&[]) {
                    tracing::warn!(%error, "clearing history failed");
                }
                Ok(())
            }
            ChromeCommand::Ready => {
                self.sync_chrome();
                Ok(())
            }
            ChromeCommand::Menu { open } => {
                self.menu_open = open;
                self.layout();
                if open {
                    self.raise_chrome();
                }
                Ok(())
            }
            ChromeCommand::ResourceMode { mode } => {
                self.config.resources.mode = mode;
                self.save_config();
                Ok(())
            }
            ChromeCommand::SetTabTier { id, tier } => {
                if let Some(tab) = self.tab_mut(id) {
                    tab.set_tier(tier);
                }
                Ok(())
            }
            ChromeCommand::SetTabPriority { id, kind, level } => {
                if let Some(tab) = self.tab_mut(id) {
                    match kind {
                        PriorityKind::Cpu => tab.info.cpu = level,
                        PriorityKind::Net => tab.info.net = level,
                    }
                }
                Ok(())
            }
            ChromeCommand::FreezeTab { id } => {
                let mut frozen_now = false;
                if let Some(tab) = self.tab_mut(id) {
                    tab.info.frozen = !tab.info.frozen;
                    frozen_now = tab.info.frozen;
                    let _ = tab.webview.set_visible(!frozen_now);
                }
                // A frozen tab shows nothing, so move the focus off it.
                if frozen_now && self.tabs.get(self.active).is_some_and(|t| t.id == id) {
                    self.active = (self.active + 1) % self.tabs.len().max(1);
                }
                self.layout();
                Ok(())
            }
            ChromeCommand::PinTab { id, on } => {
                if let Some(tab) = self.tab_mut(id) {
                    tab.info.pinned = on;
                }
                Ok(())
            }
            ChromeCommand::ToggleAutoRule { rule, on } => {
                let rules = &mut self.config.resources.auto;
                match rule.as_str() {
                    "freeze_idle" => rules.freeze_idle = on,
                    "throttle_background" => rules.throttle_background = on,
                    "keep_audio" => rules.keep_audio = on,
                    "cull_over_ceiling" => rules.cull_over_ceiling = on,
                    "cap_background" => rules.cap_background = on,
                    other => tracing::warn!(rule = other, "unknown auto rule"),
                }
                self.save_config();
                Ok(())
            }
            ChromeCommand::CullIdle => {
                self.cull_idle(3);
                self.layout();
                Ok(())
            }
        }
    }

    /// Serve one IPC call from an internal page and post the response back.
    fn handle_ipc(
        &mut self,
        tab: Option<TabId>,
        id: String,
        method: String,
        params: serde_json::Value,
    ) -> Result<()> {
        let result = match method.split_once('.') {
            Some(("shields", "getState")) => Ok(self.shields_state()),
            Some(("shields", "set")) => self.shields_set(&params),
            Some(("adblock", "getStats")) => Ok(self.adblock_stats()),
            Some(("adblock", "getFiltersForUrl")) => self.adblock_filters(&params),
            Some(("adblock", "getAllowlist")) => Ok(serde_json::to_value(self.engine.allowlist())
                .unwrap_or_default()),
            Some(("adblock", "addAllowlist")) => self.allowlist_change(&params, true),
            Some(("adblock", "removeAllowlist")) => self.allowlist_change(&params, false),
            Some(("adblock", "isAllowlisted")) => self.is_allowlisted(&params),
            Some(("config", "get")) => self.config_get(&params),
            Some(("config", "set")) => self.config_set(&params),
            Some(("tab", "navigate")) => self.ipc_tab_navigate(&params),
            Some(("tab", "goBack")) => self.ipc_tab_command(ChromeCommand::Back),
            Some(("tab", "goForward")) => self.ipc_tab_command(ChromeCommand::Forward),
            Some(("tab", "reload")) => self.ipc_tab_command(ChromeCommand::Reload),
            _ => Err(format!("unknown method: {method}")),
        };
        self.reply_ipc(tab, &id, result);
        Ok(())
    }

    /// Current shields state, the shape `shields.getState` answers with.
    fn shields_state(&self) -> serde_json::Value {
        let active = self.tabs.get(self.active);
        let snapshot = self.stats.snapshot();
        serde_json::json!({
            "enabled": self.engine.is_enabled(),
            "level": self.engine.level().as_str(),
            "blockScripts": self.engine.effective_block_scripts(),
            "blockFingerprinting": self.engine.effective_fingerprinting(),
            "cosmetic": self.engine.cosmetic_enabled(),
            "scriptlets": self.engine.scriptlets_enabled(),
            "site": active.map(|t| t.info.url.clone()).unwrap_or_default(),
            "allowlisted": active.is_some_and(|t| self.engine.is_allowlisted(&t.info.url)),
            "blocked": snapshot.blocked,
            "checked": snapshot.checked,
        })
    }

    /// Apply one shields toggle and persist it.
    fn shields_set(&mut self, params: &serde_json::Value) -> IpcResult {
        let Some(field) = params.get("field").and_then(serde_json::Value::as_str) else {
            return Err("missing field".into());
        };
        let Some(value) = params.get("value") else {
            return Err("missing value".into());
        };
        let toggle = |value: &serde_json::Value| value.as_bool();

        match field {
            "level" => {
                let level = match value.as_str() {
                    Some("standard") => ShieldLevel::Standard,
                    Some("aggressive") => ShieldLevel::Aggressive,
                    _ => return Err("level must be \"standard\" or \"aggressive\"".into()),
                };
                self.engine.set_level(level);
                self.config.adblock.level = level;
            }
            "blockScripts" => match toggle(value) {
                Some(on) => {
                    self.engine.set_block_scripts(on);
                    self.config.adblock.block_scripts = on;
                }
                None => return Err("blockScripts must be a boolean".into()),
            },
            "blockFingerprinting" => match toggle(value) {
                Some(on) => {
                    self.engine.set_fingerprinting(on);
                    self.config.adblock.block_fingerprinting = on;
                }
                None => return Err("blockFingerprinting must be a boolean".into()),
            },
            "enabled" => match toggle(value) {
                Some(on) => {
                    self.engine.set_enabled(on);
                    self.config.adblock.enabled = on;
                }
                None => return Err("enabled must be a boolean".into()),
            },
            "cosmetic" => match toggle(value) {
                Some(on) => {
                    self.engine.set_cosmetic(on);
                    self.config.adblock.cosmetic_filtering = on;
                }
                None => return Err("cosmetic must be a boolean".into()),
            },
            other => return Err(format!("unknown shields field: {other}")),
        }
        self.save_config();
        Ok(self.shields_state())
    }

    /// `adblock.getStats` payload, mirroring [`StatsSnapshot`].
    fn adblock_stats(&self) -> serde_json::Value {
        let snapshot = self.stats.snapshot();
        serde_json::json!({
            "checked": snapshot.checked,
            "blocked": snapshot.blocked,
            "requestsBlocked": snapshot.blocked,
            "trackersBlocked": snapshot.blocked,
            "redirectRulesMatched": 0,
            "pagesWithCosmetics": snapshot.pages_with_cosmetics,
            "selectorsInjected": snapshot.selectors_injected,
            "scriptletsInjected": snapshot.scriptlets_injected,
            "enabled": snapshot.enabled,
        })
    }

    /// `adblock.getFiltersForUrl` payload.
    fn adblock_filters(&mut self, params: &serde_json::Value) -> IpcResult {
        let Some(url) = params.get("url").and_then(serde_json::Value::as_str) else {
            return Err("missing url".into());
        };
        let payload = self.engine.cosmetic_for(url);
        // The payload ships selectors as compiled CSS; strip it back apart.
        let selectors: Vec<String> = payload
            .css
            .lines()
            .map(|line| {
                line.strip_suffix("{display:none !important}")
                    .unwrap_or(line)
                    .to_string()
            })
            .collect();
        Ok(serde_json::json!({
            "cosmeticSelectors": selectors,
            "scriptletCount": usize::from(!payload.script.is_empty()),
        }))
    }

    /// Add or remove one allowlist entry and persist the list.
    fn allowlist_change(&mut self, params: &serde_json::Value, add: bool) -> IpcResult {
        let Some(domain) = params.get("domain").and_then(serde_json::Value::as_str) else {
            return Err("missing domain".into());
        };
        if add {
            self.engine.allow(domain);
        } else {
            self.engine.disallow(domain);
        }
        self.config.adblock.allowlist = self.engine.allowlist();
        self.save_config();
        Ok(serde_json::json!({ "ok": true }))
    }

    /// `adblock.isAllowlisted` answer.
    fn is_allowlisted(&self, params: &serde_json::Value) -> IpcResult {
        let Some(url) = params.get("url").and_then(serde_json::Value::as_str) else {
            return Err("missing url".into());
        };
        Ok(serde_json::Value::Bool(self.engine.is_allowlisted(url)))
    }

    /// One named config section, serialised.
    fn config_section(&self, section: &str) -> std::result::Result<serde_json::Value, String> {
        match section {
            "browser" => serde_json::to_value(&self.config.browser),
            "adblock" => serde_json::to_value(&self.config.adblock),
            "resources" => serde_json::to_value(&self.config.resources),
            "window" => serde_json::to_value(&self.config.window),
            _ => return Err("unknown config section".into()),
        }
        .map_err(|error| error.to_string())
    }

    /// `config.get` answer.
    fn config_get(&self, params: &serde_json::Value) -> IpcResult {
        let Some(key) = params.get("key").and_then(serde_json::Value::as_str) else {
            return Err("missing key".into());
        };
        self.config_section(key)
    }

    /// Replace one field of one config section, validating by round-trip.
    fn config_set(&mut self, params: &serde_json::Value) -> IpcResult {
        let Some(section) = params.get("section").and_then(serde_json::Value::as_str) else {
            return Err("missing section".into());
        };
        let Some(field) = params.get("field").and_then(serde_json::Value::as_str) else {
            return Err("missing field".into());
        };
        let Some(value) = params.get("value") else {
            return Err("missing value".into());
        };

        let mut updated = self.config_section(section)?;
        let Some(object) = updated.as_object_mut() else {
            return Err("config section is not an object".into());
        };
        if !object.contains_key(field) {
            return Err(format!("unknown config field: {field}"));
        }
        object.insert(field.to_string(), value.clone());

        match section {
            "browser" => {
                self.config.browser = serde_json::from_value::<BrowserConfig>(updated)
                    .map_err(|error| error.to_string())?;
            }
            "adblock" => {
                self.config.adblock = serde_json::from_value::<AdblockConfig>(updated)
                    .map_err(|error| error.to_string())?;
            }
            "resources" => {
                self.config.resources = serde_json::from_value::<ResourceConfig>(updated)
                    .map_err(|error| error.to_string())?;
            }
            "window" => {
                self.config.window = serde_json::from_value::<WindowConfig>(updated)
                    .map_err(|error| error.to_string())?;
            }
            _ => return Err("unknown config section".into()),
        }

        self.save_config();
        // Settings pages change the engine through the config, so mirror the
        // adblock section onto the live engine the way the UI toggles do.
        if section == "adblock" {
            match field {
                "level" => self.engine.set_level(self.config.adblock.level),
                "block_scripts" => {
                    self.engine
                        .set_block_scripts(self.config.adblock.block_scripts)
                }
                "block_fingerprinting" => self
                    .engine
                    .set_fingerprinting(self.config.adblock.block_fingerprinting),
                "enabled" => self.engine.set_enabled(self.config.adblock.enabled),
                "cosmetic_filtering" => {
                    self.engine
                        .set_cosmetic(self.config.adblock.cosmetic_filtering)
                }
                "scriptlets" => self
                    .engine
                    .set_scriptlets(self.config.adblock.scriptlets),
                _ => {}
            }
        }
        Ok(serde_json::json!({ "ok": true }))
    }

    /// Route a tab navigation request through the same path the chrome uses.
    fn ipc_tab_navigate(&mut self, params: &serde_json::Value) -> IpcResult {
        let Some(url) = params.get("url").and_then(serde_json::Value::as_str) else {
            return Err("missing url".into());
        };
        match self.navigate(url) {
            Ok(()) => Ok(serde_json::json!({ "ok": true })),
            Err(error) => Err(error.to_string()),
        }
    }

    /// Route a no-argument tab command through the chrome command path.
    fn ipc_tab_command(&mut self, command: ChromeCommand) -> IpcResult {
        match self.apply_command(command) {
            Ok(()) => Ok(serde_json::json!({ "ok": true })),
            Err(error) => Err(error.to_string()),
        }
    }

    /// Post the response for one IPC call to the webview that asked for it.
    fn reply_ipc(&self, tab: Option<TabId>, id: &str, result: IpcResult) {
        let payload = match result {
            Ok(value) => serde_json::json!({ "id": id, "result": value }),
            Err(message) => serde_json::json!({ "id": id, "error": { "message": message } }),
        };
        // The whole envelope travels as one JSON string; pages JSON.parse it.
        let Ok(json) = serde_json::to_string(&serde_json::json!({
            "type": "neu-ipc-response",
            "payload": payload,
        })) else {
            return;
        };
        let Ok(literal) = serde_json::to_string(&json) else {
            return;
        };
        let script = format!("window.postMessage({literal}, '*');");

        let target = match tab {
            None => Some(&self.chrome),
            Some(id) => self.tabs.iter().find(|t| t.id == id).map(|t| &t.webview),
        };
        if let Some(webview) = target {
            if let Err(error) = webview.evaluate_script(&script) {
                tracing::trace!(%error, "ipc reply failed");
            }
        }
    }

    /// Resolve user input into a URL and load it in the active tab.
    pub fn navigate(&mut self, input: &str) -> Result<()> {
        let url = self.normalize(input);
        if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.info.loading = true;
            // WebView2 rewrites `neu://x/` to `http://neu.x/`, and only the
            // rewritten form is accepted by Navigate().
            tab.webview.load_url(&http_form(&url))?;
            tab.info.url = url;
        }
        Ok(())
    }

    /// Turn address-bar input into a URL, searching when it is not one.
    pub fn normalize(&self, input: &str) -> String {
        let input = input.trim();
        if input.is_empty() {
            return self.config.browser.homepage.clone();
        }

        if input.starts_with("neu://")
            || input.starts_with("http://")
            || input.starts_with("https://")
        {
            return input.to_string();
        }

        if input.starts_with("file://") {
            return input.to_string();
        }

        if input.contains('.') && !input.contains(' ') && is_domain_like(input) {
            return format!("https://{input}");
        }

        let encoded = percent_encode(input);
        self.config.browser.search_template.replace("%s", &encoded)
    }

    fn active_script(&self, script: &str) -> Result<()> {
        if let Some(tab) = self.tabs.get(self.active) {
            tab.webview.evaluate_script(script)?;
        }
        Ok(())
    }

    fn open_tab(&mut self, url: Option<&str>) -> Result<()> {
        let id = self.next_id;
        self.next_id += 1;
        let target = url.unwrap_or(&self.config.browser.homepage).to_string();

        let tab = Tab::create(
            id,
            &self.window,
            &target,
            Arc::clone(&self.engine),
            Rc::clone(&self.shared),
        )?;

        self.tabs.push(tab);
        self.active = self.tabs.len() - 1;
        Ok(())
    }

    fn close_tab(&mut self, id: TabId) {
        let Some(index) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            let homepage = self.config.browser.homepage.clone();
            if let Err(error) = self.open_tab(Some(&homepage)) {
                tracing::error!(%error, "could not open replacement tab");
            }
            self.active = 0;
        } else if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
        }
        self.layout();
    }

    fn tab_mut(&mut self, id: TabId) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    /// Freeze up to `limit` background tabs worth of work: unpinned, unfrozen,
    /// not the active tab. Auto-mode rule enforcement is manual today — nothing
    /// schedules this on a timer yet.
    fn cull_idle(&mut self, limit: usize) {
        let active_id = self.tabs.get(self.active).map(|t| t.id);
        let mut culled = 0;
        for tab in &mut self.tabs {
            if culled == limit {
                break;
            }
            if Some(tab.id) == active_id || tab.info.pinned || tab.info.frozen {
                continue;
            }
            tab.info.frozen = true;
            let _ = tab.webview.set_visible(false);
            culled += 1;
        }
        tracing::info!(culled, "idle tabs culled");
    }

    /// Lift the chrome webview above the page webviews so the menu overlays
    /// them. Page webviews are created later and would otherwise sit on top.
    fn raise_chrome(&self) {
        #[cfg(windows)]
        if let Some(hwnd) = self.chrome_hwnd {
            use windows::Win32::Foundation::HWND;
            use windows::Win32::UI::WindowsAndMessaging::{
                SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
            };
            // SAFETY: the handle is this window's own chrome webview child.
            unsafe {
                let _ = SetWindowPos(
                    HWND(hwnd),
                    HWND_TOP,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    }

    fn record_visit(&mut self, url: &str, title: &str) {
        if !self.config.browser.save_history
            || url.starts_with("neu://")
            || url.starts_with("http://neu.")
        {
            return;
        }
        if let Err(error) = self.store.record_visit(url, title, 5_000) {
            tracing::warn!(%error, "recording history failed");
        }
    }

    fn save_config(&self) {
        if let Err(error) = self.config.save(&self.paths.config_file()) {
            tracing::warn!(%error, "saving configuration failed");
        }
    }

    /// Flush anything that is not written incrementally. History and
    /// bookmarks are saved as they change; only the configuration lags.
    pub fn persist(&self) -> Result<()> {
        self.config.save(&self.paths.config_file())
    }

    /// Push the current state into the chrome page.
    fn sync_chrome(&self) {
        let active = self.tabs.get(self.active);
        let state = ChromeState {
            tabs: self.tabs.iter().map(|t| t.info.clone()).collect(),
            active: active.map_or(0, |t| t.id),
            url: active.map(|t| t.info.url.clone()).unwrap_or_default(),
            title: active.map(|t| t.info.title.clone()).unwrap_or_default(),
            loading: active.is_some_and(|t| t.info.loading),
            shields: self.engine.is_enabled(),
            cosmetic: self.engine.cosmetic_enabled(),
            level: self.engine.level().as_str(),
            block_scripts: self.engine.effective_block_scripts(),
            block_fingerprinting: self.engine.effective_fingerprinting(),
            blocked: self.stats.snapshot().blocked,
            allowlisted: active.is_some_and(|t| self.engine.is_allowlisted(&t.info.url)),
            bookmarks: self.bookmarks,
            mode: self.config.resources.mode,
            auto_rules: self.config.resources.auto.clone(),
        };

        let Ok(json) = serde_json::to_string(&state) else {
            return;
        };
        let script = format!("window.neu&&window.neu.render({json});");
        if let Err(error) = self.chrome.evaluate_script(&script) {
            tracing::trace!(%error, "chrome sync failed");
        }
        // Internal pages that mirror browser state (the resources panel) live
        // in a tab webview, so they get the same snapshot.
        if let Some(tab) = active {
            if tab.info.url.starts_with("neu://") {
                if let Err(error) = tab.webview.evaluate_script(&script) {
                    tracing::trace!(%error, "page sync failed");
                }
            }
        }
    }
}

fn set_bounds(webview: &WebView, x: f64, y: f64, width: f64, height: f64) {
    if let Err(error) = webview.set_bounds(rect(x, y, width, height)) {
        tracing::trace!(%error, "set_bounds failed");
    }
}

/// Handle of the chrome webview's host window, captured right after it is
/// built — the newest child of the tao window at that moment.
#[cfg(windows)]
fn chrome_hwnd_of(window: &Window) -> Option<isize> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{GetWindow, GW_CHILD, GW_HWNDNEXT};
    use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let handle = window.window_handle().ok()?;
    let RawWindowHandle::Win32(raw) = handle.as_raw() else {
        return None;
    };
    // SAFETY: plain child enumeration on the UI thread.
    unsafe {
        let mut child = GetWindow(HWND(raw.hwnd.get()), GW_CHILD);
        let mut newest = None;
        while child.0 != 0 {
            newest = Some(child.0);
            child = GetWindow(child, GW_HWNDNEXT);
        }
        newest
    }
}

/// Non-Windows has no cheap child-handle lookup; the menu still works, it just
/// relies on creation order.
#[cfg(not(windows))]
fn chrome_hwnd_of(_window: &Window) -> Option<isize> {
    None
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect {
        position: wry::dpi::PhysicalPosition::new(x.max(0.0), y.max(0.0)).into(),
        size: wry::dpi::PhysicalSize::new(width.max(1.0), height.max(1.0)).into(),
    }
}

fn is_domain_like(input: &str) -> bool {
    let host = input.split('/').next().unwrap_or(input);
    let host = host.split(':').next().unwrap_or(host);
    if host.is_empty() || host.starts_with('.') || host.ends_with('.') {
        return false;
    }
    let labels: Vec<&str> = host.split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|label| {
            !label.is_empty()
                && label
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        })
}

/// `neu://page/x` → `http://neu.page/x`: the only form WebView2 will navigate
/// to for a custom scheme.
fn http_form(url: &str) -> String {
    match url.strip_prefix("neu://") {
        Some(rest) => format!("http://neu.{rest}"),
        None => url.to_string(),
    }
}

/// Inverse of [`http_form`], for the address bar and history.
fn display_form(url: &str) -> String {
    match url.strip_prefix("http://neu.") {
        Some(rest) => format!("neu://{rest}"),
        None => url.to_string(),
    }
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(*byte as char)
            }
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// Build the tao window described by `config`.
pub fn create_window(event_loop: &tao::event_loop::EventLoop<AppEvent>, config: &Config) -> Window {
    let mut builder = WindowBuilder::new()
        .with_title("neu")
        .with_inner_size(tao::dpi::LogicalSize::new(
            config.window.width,
            config.window.height,
        ))
        .with_min_inner_size(tao::dpi::LogicalSize::new(480.0, 320.0))
        .with_visible(false);

    if config.window.maximized {
        builder = builder.with_maximized(true);
    }

    #[allow(clippy::expect_used)] // startup invariant: the platform window must open
    let window = builder
        .build(event_loop)
        .expect("the platform window must be creatable");
    window.set_visible(true);
    window
}

/// Errors that can only happen while wiring the chrome webview.
fn build_chrome(window: &Window, shared: Rc<Shared>, bounds: Rect) -> Result<WebView> {
    let handler = Rc::clone(&shared);
    WebViewBuilder::new_as_child(window)
        .with_bounds(bounds)
        // Transparent so the grown menu overlay shows the page behind it.
        .with_transparent(true)
        .with_background_color((0, 0, 0, 0))
        .with_custom_protocol("neu".into(), |request| {
            crate::protocol::respond(&request.uri().to_string())
        })
        .with_ipc_handler(move |request: wry::http::Request<String>| {
            match serde_json::from_str::<ChromeCommand>(request.body()) {
                Ok(command) => handler.push(Action::Chrome(command)),
                Err(error) => match serde_json::from_str::<IpcRequest>(request.body()) {
                    Ok(ipc) if ipc.kind == "neu-ipc-request" => {
                        handler.push(Action::Ipc {
                            tab: None,
                            id: ipc.id,
                            method: ipc.method,
                            params: ipc.params,
                        });
                    }
                    _ => tracing::warn!(%error, body = %request.body(), "bad chrome message"),
                },
            }
        })
        .with_url("neu://chrome/")
        .build()
        .map_err(Error::from)
}
