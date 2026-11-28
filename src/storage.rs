//! Durable storage for history and bookmarks.
//!
//! Browsers of this scale do not need an embedded database: history and
//! bookmarks are small, append-mostly collections that a single JSON document
//! per collection handles without ceremony. Writes are atomic (write to a
//! temporary file, then rename) so a crash cannot truncate the store.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::config::Paths;
use crate::error::{Error, Result};

/// One visited page.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HistoryEntry {
    /// Page URL.
    pub url: String,
    /// Title at the time of the visit.
    pub title: String,
    /// When the visit happened.
    pub visited_at: DateTime<Utc>,
}

/// One saved bookmark.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Bookmark {
    /// Bookmarked URL.
    pub url: String,
    /// Display title.
    pub title: String,
    /// When it was saved.
    pub created_at: DateTime<Utc>,
}

/// JSON-backed collection store.
#[derive(Debug, Clone)]
pub struct Storage {
    paths: Paths,
}

impl Storage {
    /// Create a store rooted at the platform data directory.
    pub fn new(paths: Paths) -> Self {
        Self { paths }
    }

    /// The paths this store writes to.
    pub fn paths(&self) -> &Paths {
        &self.paths
    }

    /// Load the visit history, newest last.
    pub fn load_history(&self) -> Result<Vec<HistoryEntry>> {
        read_json(&self.paths.history_file())
    }

    /// Persist the visit history.
    pub fn save_history(&self, entries: &[HistoryEntry]) -> Result<()> {
        write_json(&self.paths.history_file(), entries)
    }

    /// Append a visit, truncating the oldest entries beyond `limit`.
    ///
    /// ponytail: whole history file is read, rewritten and renamed per visit,
    /// O(n) per navigation with an in-memory cap. Fine to ~10⁵ entries; past
    /// that, move to an append-only log and compact on start.
    pub fn record_visit(&self, url: &str, title: &str, limit: usize) -> Result<Vec<HistoryEntry>> {
        if !is_recordable(url) {
            return self.load_history();
        }
        let mut history = self.load_history()?;
        if let Some(last) = history.last_mut() {
            if last.url == url {
                last.title = title.to_string();
                last.visited_at = Utc::now();
                self.save_history(&history)?;
                return Ok(history);
            }
        }
        history.push(HistoryEntry {
            url: url.to_string(),
            title: title.to_string(),
            visited_at: Utc::now(),
        });
        if history.len() > limit {
            let excess = history.len() - limit;
            history.drain(0..excess);
        }
        self.save_history(&history)?;
        Ok(history)
    }

    /// Load bookmarks.
    pub fn load_bookmarks(&self) -> Result<Vec<Bookmark>> {
        read_json(&self.paths.bookmarks_file())
    }

    /// Persist bookmarks.
    pub fn save_bookmarks(&self, bookmarks: &[Bookmark]) -> Result<()> {
        write_json(&self.paths.bookmarks_file(), bookmarks)
    }

    /// Add a bookmark unless the URL is already present.
    pub fn add_bookmark(&self, url: &str, title: &str) -> Result<Vec<Bookmark>> {
        let mut bookmarks = self.load_bookmarks()?;
        if !bookmarks.iter().any(|b| b.url == url) {
            bookmarks.push(Bookmark {
                url: url.to_string(),
                title: title.to_string(),
                created_at: Utc::now(),
            });
            self.save_bookmarks(&bookmarks)?;
        }
        Ok(bookmarks)
    }

    /// Remove a bookmark by URL.
    pub fn remove_bookmark(&self, url: &str) -> Result<Vec<Bookmark>> {
        let mut bookmarks = self.load_bookmarks()?;
        bookmarks.retain(|b| b.url != url);
        self.save_bookmarks(&bookmarks)?;
        Ok(bookmarks)
    }
}

/// Internal pages are noise in a history list, so they are not recorded.
fn is_recordable(url: &str) -> bool {
    !url.is_empty() && !url.starts_with("neu://") && !url.starts_with("about:")
}

fn read_json<T>(path: &Path) -> Result<Vec<T>>
where
    T: for<'de> Deserialize<'de>,
{
    match fs::read_to_string(path) {
        Ok(text) if text.trim().is_empty() => Ok(Vec::new()),
        Ok(text) => Ok(serde_json::from_str(&text)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(Error::io(path, e)),
    }
}

fn write_json<T>(path: &Path, value: &[T]) -> Result<()>
where
    T: Serialize,
{
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;

    let text = serde_json::to_string_pretty(value)?;
    let tmp: PathBuf = path.with_extension("json.tmp");
    fs::write(&tmp, text).map_err(|e| Error::io(&tmp, e))?;
    fs::rename(&tmp, path).map_err(|e| Error::io(path, e))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]
    use super::*;

    fn temp_storage() -> (tempfile::TempDir, Storage) {
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = Paths {
            config_dir: dir.path().to_path_buf(),
            data_dir: dir.path().to_path_buf(),
        };
        (dir, Storage::new(paths))
    }

    #[test]
    fn history_round_trips() {
        let (_dir, store) = temp_storage();
        store.record_visit("https://a.example/", "A", 100).unwrap();
        store.record_visit("https://b.example/", "B", 100).unwrap();

        let history = store.load_history().unwrap();
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].url, "https://a.example/");
        assert_eq!(history[1].title, "B");
    }

    #[test]
    fn repeated_visit_updates_in_place() {
        let (_dir, store) = temp_storage();
        store.record_visit("https://a.example/", "A", 100).unwrap();
        store
            .record_visit("https://a.example/", "A renamed", 100)
            .unwrap();

        let history = store.load_history().unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].title, "A renamed");
    }

    #[test]
    fn history_is_capped() {
        let (_dir, store) = temp_storage();
        for i in 0..5 {
            store
                .record_visit(&format!("https://example.com/{i}"), "t", 3)
                .unwrap();
        }
        let history = store.load_history().unwrap();
        assert_eq!(history.len(), 3);
        assert_eq!(history[2].url, "https://example.com/4");
    }

    #[test]
    fn internal_pages_are_not_recorded() {
        let (_dir, store) = temp_storage();
        store
            .record_visit("neu://settings/", "Settings", 100)
            .unwrap();
        assert!(store.load_history().unwrap().is_empty());
    }

    #[test]
    fn bookmarks_are_deduplicated() {
        let (_dir, store) = temp_storage();
        store.add_bookmark("https://a.example/", "A").unwrap();
        store.add_bookmark("https://a.example/", "A again").unwrap();
        assert_eq!(store.load_bookmarks().unwrap().len(), 1);

        store.remove_bookmark("https://a.example/").unwrap();
        assert!(store.load_bookmarks().unwrap().is_empty());
    }
}
