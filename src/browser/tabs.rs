//! Tab construction and per-tab webview wiring.
//!
//! The page-load callback cannot inject cosmetics itself: it runs while the
//! webview is being built, so no handle to that webview exists yet. Instead it
//! queues an [`Action::Cosmetic`], and the event loop applies the payload once
//! it can call `evaluate_script` on a live handle.

use std::borrow::Cow;
use std::rc::Rc;
use std::sync::Arc;

use parking_lot::Mutex;
use tao::window::Window;
use wry::{PageLoadEvent, WebView, WebViewBuilder};

use super::{Action, ChromeCommand, IpcRequest, Shared};
use crate::adblock::AdblockEngine;
use crate::error::{Error, Result};
use crate::state::{MemoryTier, TabId, TabInfo};

/// One tab: metadata plus the child webview that renders it.
pub struct Tab {
    /// Stable identifier.
    pub id: TabId,
    /// Metadata shown in the chrome.
    pub info: TabInfo,
    /// The platform webview.
    pub webview: WebView,
    /// URLs this tab has loaded, oldest first.
    history: Vec<String>,
    /// Index of the current entry in `history`.
    pos: usize,
}

impl Tab {
    /// Apply a memory tier to the underlying webview.
    ///
    /// Only Windows actually honours this today, and WebView2 only has
    /// Low/Normal targets, so "Generous" is Normal.
    // ponytail: memory tier maps to WebView2 MemoryUsageLevel (Low/Normal
    // only); CPU and network priority are stored but not enforced.
    pub fn set_tier(&mut self, tier: MemoryTier) {
        self.info.tier = tier;
        #[cfg(windows)]
        {
            use wry::WebViewExtWindows;
            let level = match tier {
                MemoryTier::Compact => wry::MemoryUsageLevel::Low,
                MemoryTier::Normal | MemoryTier::Generous => wry::MemoryUsageLevel::Normal,
            };
            if let Err(error) = self.webview.set_memory_usage_level(level) {
                tracing::trace!(%error, "set memory level failed");
            }
        }
    }

    /// Record a finished load so back/forward know where they can go.
    ///
    // ponytail: our own URL list is the back/forward model, because wry does
    // not expose WebView2's CanGoBack. It can drift when a site redirects or
    // pushes SPA state; the upgrade path is `WebViewExtWindows` gaining a
    // controller handle and reading `ICoreWebView2::CanGoBack`.
    pub fn record(&mut self, url: &str) {
        if self.history.get(self.pos).map(String::as_str) != Some(url) {
            self.history.truncate(self.pos + 1);
            self.history.push(url.to_string());
            self.pos = self.history.len() - 1;
        }
        self.mark();
    }

    /// Move back one entry. Returns whether there is anywhere to go.
    pub fn go_back(&mut self) -> bool {
        if self.pos == 0 {
            return false;
        }
        self.pos -= 1;
        self.mark();
        true
    }

    /// Move forward one entry. Returns whether there is anywhere to go.
    pub fn go_forward(&mut self) -> bool {
        if self.pos + 1 >= self.history.len() {
            return false;
        }
        self.pos += 1;
        self.mark();
        true
    }

    fn mark(&mut self) {
        self.info.can_go_back = self.pos > 0;
        self.info.can_go_forward = self.pos + 1 < self.history.len();
    }

    /// Create a tab and its webview.
    pub fn create(
        id: TabId,
        window: &Window,
        url: &str,
        engine: Arc<AdblockEngine>,
        shared: Rc<Shared>,
    ) -> Result<Self> {
        let info = TabInfo::blank(id, url);

        // The document this tab is on. The navigation handler keeps it fresh
        // so the network shield can attribute referer-less subrequests.
        let document: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));

        let navigation = {
            let engine = Arc::clone(&engine);
            let shared = Rc::clone(&shared);
            let document = Arc::clone(&document);
            move |target: String| {
                // Internal pages are compiled in and always allowed.
                if target.starts_with("neu://") || target.starts_with("http://neu.") {
                    return true;
                }

                // Main-frame blocking: the engine decides, we only report.
                if engine
                    .check(&target, &target, "document", "get")
                    .is_blocked()
                {
                    shared.push(Action::Blocked {
                        tab: id,
                        url: target,
                    });
                    return false;
                }

                // Only allowed navigations count as the active document.
                *document.lock() = Some(target.clone());

                shared.push(Action::Url {
                    tab: id,
                    url: target,
                });
                true
            }
        };

        let new_window = {
            let shared = Rc::clone(&shared);
            move |url: String| {
                // Target=_blank and window.open become tabs instead of
                // WebView2's own popup window. The URL is engine-observed, not
                // page-claimed, so it rides the same channel the chrome uses.
                shared.push(Action::Chrome(ChromeCommand::NewTab { url: Some(url) }));
                false
            }
        };

        let page_load = {
            let shared = Rc::clone(&shared);
            move |event: PageLoadEvent, target: String| match event {
                PageLoadEvent::Started => shared.push(Action::Url {
                    tab: id,
                    url: target,
                }),
                PageLoadEvent::Finished => {
                    shared.push(Action::Load {
                        tab: id,
                        url: target.clone(),
                    });
                    shared.push(Action::Cosmetic {
                        tab: id,
                        url: target,
                    });
                }
            }
        };

        let title = {
            let shared = Rc::clone(&shared);
            move |value: String| {
                shared.push(Action::Title {
                    tab: id,
                    title: value,
                })
            }
        };

        let ipc = {
            let shared = Rc::clone(&shared);
            move |request: wry::http::Request<String>| {
                match serde_json::from_str::<ChromeCommand>(request.body()) {
                    // The host re-checks that this tab is an internal page
                    // before applying anything, so a website cannot drive the
                    // browser through this bridge.
                    Ok(command) => shared.push(Action::Page { tab: id, command }),
                    Err(error) => {
                        if let Ok(ipc) = serde_json::from_str::<IpcRequest>(request.body()) {
                            if ipc.kind == "neu-ipc-request" {
                                shared.push(Action::Ipc {
                                    tab: Some(id),
                                    id: ipc.id,
                                    method: ipc.method,
                                    params: ipc.params,
                                });
                                return;
                            }
                        }
                        tracing::warn!(%error, "bad page message");
                    }
                }
            }
        };

        let mut builder = WebViewBuilder::new_as_child(window)
            .with_url(url)
            .with_custom_protocol("neu".into(), protocol)
            .with_ipc_handler(ipc)
            .with_navigation_handler(navigation)
            .with_new_window_req_handler(new_window)
            .with_on_page_load_handler(page_load)
            .with_document_title_changed_handler(title)
            .with_hotkeys_zoom(true);

        // Anti-fingerprinting runs from the first byte of every document in
        // the page's own main world. Initialization scripts only attach at
        // build time, so the decision is snapshotted now.
        if engine.fingerprinting_enabled() {
            builder = builder
                .with_initialization_script(crate::adblock::ANTI_FINGERPRINT_SCRIPT);
        }

        let webview = builder.build().map_err(Error::from)?;

        // Network-layer shields ride on the WebView2 controller.
        #[cfg(windows)]
        crate::browser::net::attach(&webview, Arc::clone(&engine), Arc::clone(&document));

        Ok(Self {
            id,
            info,
            webview,
            history: Vec::new(),
            pos: 0,
        })
    }
}

/// Shared `neu://` handler for content webviews.
fn protocol(request: wry::http::Request<Vec<u8>>) -> wry::http::Response<Cow<'static, [u8]>> {
    crate::protocol::respond(&request.uri().to_string())
}
