//! Filter list catalogue.
//!
//! Lists are resolved in three tiers, from most to least preferred:
//!
//! 1. a copy cached in the data directory (refreshed by the user),
//! 2. a copy shipped alongside the binary in `resources/filters/`,
//! 3. an embedded built-in list, so the browser always blocks something even
//!    when offline on a fresh profile.

use std::fs;
use std::path::Path;

use crate::error::Error;

/// One entry in the filter list catalogue.
#[derive(Debug, Clone, Copy)]
pub struct FilterListSource {
    /// Stable identifier, also the cache file stem.
    pub id: &'static str,
    /// Human-readable name.
    pub title: &'static str,
    /// Upstream URL used when refreshing.
    pub url: &'static str,
    /// Whether this list is enabled by default.
    pub default_enabled: bool,
}

/// The built-in list, compiled into the binary.
///
/// This is Brave's `slim-list`: a curated reduction of EasyList and EasyPrivacy
/// that keeps the highest-value network and cosmetic rules at a fraction of the
/// size of the full lists.
pub const BUILTIN_LIST: &str = include_str!("../../data/slim-list.txt");

/// Lists shipped in `resources/filters/` and offered in the settings UI.
pub const CATALOGUE: &[FilterListSource] = &[
    FilterListSource {
        id: "easylist",
        title: "EasyList",
        url: "https://easylist.to/easylist/easylist.txt",
        default_enabled: false,
    },
    FilterListSource {
        id: "easyprivacy",
        title: "EasyPrivacy",
        url: "https://easylist.to/easylist/easyprivacy.txt",
        default_enabled: false,
    },
    FilterListSource {
        id: "quick-fixes",
        title: "uBlock Origin – Quick fixes",
        // jsDelivr mirrors uAssets and is reachable from networks where
        // raw.githubusercontent.com is not.
        url: "https://cdn.jsdelivr.net/gh/uBlockOrigin/uAssets@master/filters/quick-fixes.txt",
        default_enabled: true,
    },
];

/// Filter list text resolved for engine construction.
#[derive(Debug, Clone)]
pub struct ResolvedList {
    /// Identifier of the list.
    pub id: String,
    /// Display name.
    pub title: String,
    /// Where the text came from.
    pub origin: ListOrigin,
    /// The filter rules themselves.
    pub text: String,
}

/// Provenance of a resolved list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListOrigin {
    /// Compiled-in built-in list.
    Builtin,
    /// Shipped next to the executable.
    Bundled,
    /// Downloaded previously and cached on disk.
    Cached,
    /// Loaded from a user-supplied path or URL.
    Custom,
}

/// Load the built-in list plus every catalogue list that is available locally
/// and enabled in `extra_lists`.
///
/// Missing optional lists are skipped rather than treated as fatal: a browser
/// that refuses to start because a downloadable list is absent is worse than
/// one that blocks slightly less.
pub fn resolve(data_dir: &Path, extra_lists: &[String]) -> Vec<ResolvedList> {
    // ponytail: the builtin slim list is embedded, so rule count is fixed at
    // compile time until the user enables a catalogued list. Upgrade path is
    // already here — `refresh` caches downloaded lists into `data_dir`.
    let mut lists = vec![ResolvedList {
        id: "builtin".to_string(),
        title: "neu built-in (Brave slim list)".to_string(),
        origin: ListOrigin::Builtin,
        text: BUILTIN_LIST.to_string(),
    }];

    for source in CATALOGUE {
        if !extra_lists.iter().any(|id| id == source.id) {
            continue;
        }
        if let Some(list) = load_source(data_dir, source) {
            lists.push(list);
        }
    }

    for custom in extra_lists {
        if CATALOGUE.iter().any(|s| s.id == custom) {
            continue;
        }
        if let Some(list) = load_custom(data_dir, custom) {
            lists.push(list);
        }
    }

    lists
}

/// Total number of rules across all resolved lists, for reporting.
pub fn rule_count(lists: &[ResolvedList]) -> usize {
    lists
        .iter()
        .map(|l| l.text.lines().filter(|line| is_rule(line)).count())
        .sum()
}

fn is_rule(line: &str) -> bool {
    let line = line.trim();
    !line.is_empty() && !line.starts_with('!') && !line.starts_with('[')
}

fn load_source(data_dir: &Path, source: &FilterListSource) -> Option<ResolvedList> {
    let cached = data_dir.join(format!("{}.txt", source.id));
    if let Some(text) = read_meaningful(&cached) {
        return Some(ResolvedList {
            id: source.id.to_string(),
            title: source.title.to_string(),
            origin: ListOrigin::Cached,
            text,
        });
    }

    let bundled = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("resources/filters")
        .join(format!("{}.txt", source.id));
    if let Some(text) = read_meaningful(&bundled) {
        return Some(ResolvedList {
            id: source.id.to_string(),
            title: source.title.to_string(),
            origin: ListOrigin::Bundled,
            text,
        });
    }

    // Fresh profile: fetch the list once and cache it. A failure only costs
    // rules, never the browser itself.
    match refresh(data_dir, source) {
        Ok(rules) => {
            tracing::info!(list = source.title, rules, "downloaded filter list");
            read_meaningful(&cached).map(|text| ResolvedList {
                id: source.id.to_string(),
                title: source.title.to_string(),
                origin: ListOrigin::Cached,
                text,
            })
        }
        Err(error) => {
            tracing::warn!(list = source.title, %error, "filter list unavailable");
            None
        }
    }
}

fn load_custom(data_dir: &Path, id: &str) -> Option<ResolvedList> {
    let path = data_dir.join(format!("{id}.txt"));
    if let Some(text) = read_meaningful(&path) {
        return Some(ResolvedList {
            id: id.to_string(),
            title: id.to_string(),
            origin: ListOrigin::Custom,
            text,
        });
    }

    if let Some(url) = id.strip_prefix("http") {
        let url = format!("http{url}");
        return match download(&url) {
            Ok(text) => Some(ResolvedList {
                id: sanitize_id(&url),
                title: url,
                origin: ListOrigin::Custom,
                text,
            }),
            Err(error) => {
                tracing::warn!(%error, %url, "custom filter list unavailable");
                None
            }
        };
    }

    None
}

/// Fetch a filter list from the network and cache it in `data_dir`.
pub fn refresh(data_dir: &Path, source: &FilterListSource) -> Result<usize, Error> {
    let text = download(source.url)?;
    let rules = text.lines().filter(|line| is_rule(line)).count();
    fs::create_dir_all(data_dir).map_err(|e| Error::io(data_dir, e))?;
    let path = data_dir.join(format!("{}.txt", source.id));
    fs::write(&path, &text).map_err(|e| Error::io(&path, e))?;
    Ok(rules)
}

pub fn download(url: &str) -> Result<String, Error> {
    let response = ureq::get(url)
        .timeout(std::time::Duration::from_secs(30))
        .call()
        .map_err(|e| Error::Network(format!("{url}: {e}")))?;
    response
        .into_string()
        .map_err(|e| Error::Network(format!("{url}: {e}")))
}

fn read_meaningful(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    if text.lines().any(is_rule) {
        Some(text)
    } else {
        None
    }
}

fn sanitize_id(url: &str) -> String {
    url.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(64)
        .collect()
}
