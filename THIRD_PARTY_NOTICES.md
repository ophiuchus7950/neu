# Third-Party Notices

neu Browser is licensed under MPL-2.0. It uses the following third-party components.

## Rust dependencies

| Crate | License | Used for |
|---|---|---|
| [`adblock`](https://github.com/brave/adblock-rust) | MPL-2.0 | Ad and tracker blocking engine (Brave adblock-rust, used unmodified) |
| [`tao`](https://github.com/tauri-apps/tao) | MIT OR Apache-2.0 | Window creation and event loop |
| [`wry`](https://github.com/tauri-apps/wry) | MIT OR Apache-2.0 | WebView embedding (WebView2, WebKit) |
| [`webview2-com`](https://github.com/wravery/webview2-rs) | MIT | WebView2 COM bindings (Windows) |
| [`windows`](https://github.com/microsoft/windows-rs) | MIT OR Apache-2.0 | Win32 window and process APIs (Windows) |
| [`serde`](https://github.com/serde-rs/serde), [`serde_json`](https://github.com/serde-rs/json) | MIT OR Apache-2.0 | State and IPC serialization |
| [`toml`](https://github.com/toml-rs/toml) | MIT OR Apache-2.0 | Configuration files |
| [`thiserror`](https://github.com/dtolnay/thiserror), [`anyhow`](https://github.com/dtolnay/anyhow) | MIT OR Apache-2.0 | Error types |
| [`tracing`](https://github.com/tokio-rs/tracing), [`tracing-subscriber`](https://github.com/tokio-rs/tracing) | MIT | Structured logging |
| [`parking_lot`](https://github.com/Amanieu/parking_lot) | MIT OR Apache-2.0 | Shared engine state |
| [`chrono`](https://github.com/chronotope/chrono) | MIT OR Apache-2.0 | Timestamps for history and downloads |
| [`directories`](https://github.com/dirs-dev/directories-rs) | MIT OR Apache-2.0 | Platform config and data paths |
| [`url`](https://github.com/servo/rust-url) | MIT OR Apache-2.0 | URL parsing and normalization |
| [`ureq`](https://github.com/algesten/ureq) | MIT OR Apache-2.0 | Filter list and download fetching (with rustls) |
| [`tempfile`](https://github.com/Stebalien/tempfile) | MIT OR Apache-2.0 | Tests only |

Transitive dependency licenses are recorded in `Cargo.lock`. Every direct dependency above is
MIT, Apache-2.0, or MPL-2.0.

## Filter lists

The browser ships and/or downloads third-party filter lists. They are data, not code, and carry
their own licenses:

| List | Source | License |
|---|---|---|
| EasyList | https://easylist.to/easylist/easylist.txt | GPLv3 (per EasyList's published terms) |
| EasyPrivacy | https://easylist.to/easylist/easyprivacy.txt | GPLv3 (per EasyList's published terms) |
| Brave slim list (`data/slim-list.txt`) | derived by Brave from EasyList/EasyPrivacy | See https://github.com/brave/adblock-resources |

Copies of EasyList and EasyPrivacy under `resources/filters/` are unmodified upstream files.
If you redistribute this browser, review the EasyList terms first; removing those two files and
letting the browser download them at runtime avoids shipping them at all.

## System libraries (linked at runtime, not bundled)

| Library | Platform | License |
|---|---|---|
| WebView2 Runtime | Windows | Microsoft proprietary (Evergreen distribution) |
| WebKit / AppKit | macOS | Apple proprietary |
| WebKitGTK, GTK4 | Linux | LGPL-2.1 |

## License texts

- MPL-2.0: see [LICENSE](LICENSE)
- MIT: https://opensource.org/license/mit
- Apache-2.0: https://www.apache.org/licenses/LICENSE-2.0
- LGPL-2.1: https://www.gnu.org/licenses/old-licenses/lgpl-2.1.html
