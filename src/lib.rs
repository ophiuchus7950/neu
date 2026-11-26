//! neu — a minimal web browser built on tao + wry with Brave's `adblock-rust`
//! engine as a protected, unmodified filtering dependency.
//!
//! The crate is organised as a handful of small modules:
//!
//! - [`adblock`]: engine wrapper, filter-list resolution, verdicts, cosmetics.
//! - [`browser`]: window/tab orchestration, chrome IPC, event-loop plumbing.
//! - [`config`]: TOML configuration and per-user paths.
//! - [`error`]: the single error type used across the crate.
//! - [`protocol`]: `neu://` internal page serving.
//! - [`state`]: shared tab/stat types.
//! - [`storage`]: JSON-file backed history and bookmarks.

pub mod adblock;
pub mod browser;
pub mod config;
pub mod error;
pub mod protocol;
pub mod state;
pub mod storage;
