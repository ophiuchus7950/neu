//! WebView2 network-layer shields.
//!
//! One `WebResourceRequested` handler per tab webview feeds every subresource
//! through the adblock engine and answers blocked requests with an empty 403.
//! Main-frame documents are left to the navigation handler in `tabs.rs`, and
//! internal `neu://` pages are never inspected.

use std::sync::Arc;

use parking_lot::Mutex;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2_2, COREWEBVIEW2_WEB_RESOURCE_CONTEXT,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST,
};
use webview2_com::{take_pwstr, WebResourceRequestedEventHandler};
use windows_core::{w, HSTRING, Interface, PWSTR};
use wry::{WebView, WebViewExtWindows};

use crate::adblock::AdblockEngine;

/// Attach the network shield to a tab's webview.
///
/// `document` carries the URL of the document the tab is on, kept fresh by the
/// tab's navigation handler; subrequests without a referer are attributed to
/// it. Everything is best-effort: if the controller cannot be reached the tab
/// simply loads unshielded, the way the engine already degrades elsewhere.
pub fn attach(
    webview: &WebView,
    engine: Arc<AdblockEngine>,
    document: Arc<Mutex<Option<String>>>,
) {
    let controller = webview.controller();
    // SAFETY: COM property read on the live controller, on the UI thread.
    let Ok(core) = (unsafe { controller.CoreWebView2() }) else {
        tracing::warn!("shields: no WebView2 core object; network shields off");
        return;
    };
    // Environment access needs the `ICoreWebView2_2` interface.
    let Ok(core2) = core.cast::<ICoreWebView2_2>() else {
        tracing::warn!("shields: WebView2 runtime too old; network shields off");
        return;
    };
    // SAFETY: COM property read.
    let Ok(env) = (unsafe { core2.Environment() }) else {
        tracing::warn!("shields: no WebView2 environment; network shields off");
        return;
    };

    // SAFETY: filter registration on our own webview.
    unsafe {
        let _ = core.AddWebResourceRequestedFilter(
            &HSTRING::from("https://*/*"),
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
        );
        let _ = core.AddWebResourceRequestedFilter(
            &HSTRING::from("http://*/*"),
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
        );
        // WebSockets are their own scheme and would otherwise slip through.
        let _ = core.AddWebResourceRequestedFilter(
            &HSTRING::from("wss://*/*"),
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
        );
        let _ = core.AddWebResourceRequestedFilter(
            &HSTRING::from("ws://*/*"),
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
        );
    }

    let handler = WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else {
            return Ok(());
        };

        // SAFETY: COM reads on the event's request, on the UI thread.
        let (request, uri, context) = unsafe {
            let Ok(request) = args.Request() else {
                return Ok(());
            };

            let mut uri_ptr = PWSTR::null();
            if request.Uri(&mut uri_ptr).is_err() {
                return Ok(());
            }
            let uri = take_pwstr(uri_ptr);

            let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
            if args.ResourceContext(&mut context).is_err() {
                return Ok(());
            }

            (request, uri, context)
        };

        // Main-frame documents are owned by the navigation handler, and
        // internal pages have nothing external to shield.
        if context == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT
            || uri.starts_with("neu://")
            || uri.starts_with("http://neu.")
        {
            return Ok(());
        }

        let request_type = match context {
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "stylesheet",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST
            | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => "xmlhttprequest",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "media",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => "font",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => "websocket",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => "ping",
            _ => "other",
        };

        // The referring page decides third-party-ness. Without a referer the
        // request belongs to the document this tab is on; falling back to the
        // request URI itself would make every request look first-party.
        // SAFETY: header read on the request, on the UI thread.
        let source = unsafe {
            let Ok(headers) = request.Headers() else {
                return Ok(());
            };
            let mut referer = PWSTR::null();
            if headers.GetHeader(w!("Referer"), &mut referer).is_ok() {
                take_pwstr(referer)
            } else {
                let current: Option<String> = document.lock().clone();
                current.unwrap_or_default()
            }
        };

        if engine
            .check(&uri, &source, request_type, "GET")
            .is_blocked()
        {
            // SAFETY: response construction and assignment on the event.
            let response = unsafe {
                env.CreateWebResourceResponse(
                    None,
                    403,
                    w!("Blocked"),
                    w!("Content-Type: text/plain\n"),
                )
            };
            if let Ok(response) = response {
                let _ = unsafe { args.SetResponse(&response) };
            }
        }

        Ok(())
    }));

    // SAFETY: event subscription on our own webview; the token is an out
    // value the call fills in, and a zeroed token is the documented default.
    let mut token = unsafe { std::mem::zeroed() };
    let _ = unsafe { core.add_WebResourceRequested(&handler, &mut token) };
}
