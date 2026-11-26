//! Internal asset serving for the `neu://` scheme.
//!
//! All browser UI is compiled into the binary, so internal pages can never be
//! missing, tampered with, or reachable over the network.
//!
//! URL shapes handled:
//!
//! | Request | Asset |
//! |---|---|
//! | `neu://chrome/` | `chrome.html` |
//! | `neu://settings/` | `settings.html` |
//! | `neu://settings/settings.css` | `settings.css` |
//! | `http://neu.settings/` (Windows rewrite) | `settings.html` |

use std::borrow::Cow;
use std::path::Path;

/// Fallback page for unknown internal hosts.
const NOT_FOUND: &str = "notfound.html";

/// Build the webview response for an internal URL.
///
/// Unknown pages get a 404 with the not-found asset; URLs outside the `neu`
/// scheme are served as a 404 too rather than an error, because the webview
/// protocol handler must always answer.
pub fn respond(uri: &str) -> wry::http::Response<Cow<'static, [u8]>> {
    let (status, bytes, content_type) = match resolve(uri) {
        Some((bytes, content_type)) => (200, bytes, content_type),
        None => match asset(NOT_FOUND) {
            Some((bytes, content_type)) => (404, bytes, content_type),
            None => (404, &[][..], "text/html"),
        },
    };
    wry::http::Response::builder()
        .status(status)
        .header("Content-Type", content_type)
        .header("Cache-Control", "no-store")
        .body(Cow::Borrowed(bytes))
        .unwrap_or_else(|_| wry::http::Response::new(Cow::Borrowed(&[][..])))
}

/// Resolve an internal URL to `(bytes, content-type)`.
///
/// Returns `None` for URLs that do not belong to the `neu` scheme, so the
/// caller can decide whether to treat them as an error or a redirect.
pub fn resolve(uri: &str) -> Option<(&'static [u8], &'static str)> {
    let parsed = url::Url::parse(uri).ok()?;
    let scheme_is_neu = parsed.scheme() == "neu";
    let host = parsed.host_str().unwrap_or_default();
    let host_is_rewritten = host.starts_with("neu.");

    if !scheme_is_neu && !host_is_rewritten {
        return None;
    }

    let path = parsed.path().trim_start_matches('/');
    let name = if path.contains('.') || path.is_empty() && !host.is_empty() {
        if path.contains('.') {
            path.to_string()
        } else {
            format!("{}.html", page_name(host))
        }
    } else {
        format!("{}.html", page_name(host))
    };

    asset(&name).or_else(|| asset(NOT_FOUND))
}

fn page_name(host: &str) -> &str {
    match host.strip_prefix("neu.") {
        Some(rest) => rest,
        None => host,
    }
}

/// Content type for an embedded asset, derived from its extension.
fn content_type(name: &str) -> &'static str {
    match Path::new(name).extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("json") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("ico") => "image/x-icon",
        _ => "application/octet-stream",
    }
}

macro_rules! assets {
    ($($name:literal),* $(,)?) => {
        /// Look up an embedded asset by file name.
        pub fn asset(name: &str) -> Option<(&'static [u8], &'static str)> {
            let bytes: &'static [u8] = match name {
                $($name => include_bytes!(concat!("../resources/", $name)),)*
                _ => return None,
            };
            Some((bytes, content_type(name)))
        }
    };
}

assets!(
    "about.css",
    "about.html",
    "allowlist.css",
    "allowlist.html",
    "allowlist.js",
    "blocked.css",
    "blocked.html",
    "blocked.js",
    "bookmarks.html",
    "chrome.css",
    "chrome.html",
    "chrome.js",
    "downloads.html",
    "extensions.html",
    "filters.css",
    "filters.html",
    "filters.js",
    "history.html",
    "init.js",
    "newtab.css",
    "newtab.html",
    "newtab.js",
    "notfound.html",
    "report.css",
    "report.html",
    "report.js",
    "resources.css",
    "resources.html",
    "resources.js",
    "settings.css",
    "settings.html",
    "settings.js",
    "shields.css",
    "shields.html",
    "shields.js",
    "stats.css",
    "stats.html",
    "stats.js",
);

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]
    use super::*;

    #[test]
    fn resolves_internal_pages() {
        assert!(resolve("neu://chrome/").is_some());
        assert!(resolve("neu://settings/").is_some());
        assert!(resolve("neu://newtab/").is_some());
    }

    #[test]
    fn resolves_windows_rewritten_hosts() {
        let (bytes, content_type) = resolve("http://neu.settings/").expect("page");
        assert_eq!(content_type, "text/html; charset=utf-8");
        assert!(!bytes.is_empty());
    }

    #[test]
    fn resolves_subresources() {
        let (_, content_type) = resolve("neu://settings/settings.css").expect("css");
        assert_eq!(content_type, "text/css; charset=utf-8");
        let (_, content_type) = resolve("neu://settings/settings.js").expect("js");
        assert_eq!(content_type, "text/javascript; charset=utf-8");
    }

    #[test]
    fn ignores_external_urls() {
        assert!(resolve("https://example.com/").is_none());
        assert!(resolve("file:///etc/passwd").is_none());
    }

    #[test]
    fn unknown_page_falls_back() {
        let (bytes, _) = resolve("neu://does-not-exist/").expect("fallback");
        assert!(!bytes.is_empty());
    }
}
