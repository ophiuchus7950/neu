# neu Browser

A small, fast browser shell written in Rust: [tao](https://github.com/tauri-apps/tao) for the window,
[wry](https://github.com/tauri-apps/wry) for the webview, and Brave's
[adblock-rust](https://github.com/brave/adblock-rust) engine for content blocking. The browser chrome
is an HTML page rendered in its own webview, not a native GUI toolkit.

Status: early development, built and tested on Windows (WebView2). The release binary is about 5.8 MB.

## Download

Get the newest build from [Releases](../../releases/latest). Nothing else to fetch.

1. Download `neu-browser-windows-x86_64.zip` (or the bare `neu-browser.exe`).
2. To install: unzip, then double-click `install.cmd` (or run `install.ps1`). It copies the exe to
   `%LOCALAPPDATA%\Programs\neu-browser` and creates a **neu Browser** shortcut on your Desktop. No
   admin rights needed.
3. To run in place instead: unzip anywhere and double-click `neu-browser.exe`.

Windows 10 and 11 already include the WebView2 runtime the browser renders with. On older Windows,
run the [WebView2 installer](https://go.microsoft.com/fwlink/p/?LinkId=2124703) once. The binary is
unsigned, so SmartScreen may ask first: **More info → Run anyway**.

Settings, history, bookmarks, and cached filter lists live in `%APPDATA%\neu-browser\`, never next to
the executable, so the download folder can be moved or deleted freely.

## What works

- **Tabs and chrome** — HTML tab strip, address bar, back/forward/reload, shields toggle, resources chip,
  and a dropdown menu below the strip.
- **Ad blocking** — adblock-rust with an embedded Brave slim list (a reduced EasyList + EasyPrivacy), so a
  fresh offline profile blocks out of the box; the full EasyList/EasyPrivacy lists can be fetched from
  `neu://filters/`. Per-site allowlist, cosmetic filtering, and a `neu://blocked/` page for blocked
  navigations.
- **Internal pages** — new tab, settings, history, bookmarks, downloads, extensions, shields, blocked
  requests, filter lists, allowlist, adblock report, statistics, resources, and a not-found page.
- **Resources panel** (`neu://resources/`) — Auto or Manual allocation, per-tab memory tier, CPU/network
  priority, freeze/thaw, pin, idle-tab culling, and five auto rules.
- **Persistence** — history (capped at 5000 entries), bookmarks, downloads, allowlist, and settings as JSON
  under the platform config directory.

## Known limits

These are deliberate ceilings, marked with `ponytail:` comments in the source:

- Only main-frame navigations are checked by the adblock engine. Subresource blocking needs WebView2's
  `WebResourceRequested` filter and is not wired up yet.
- CPU and network priority are stored and displayed but not enforced by the OS.
- Per-tab memory is not reported by WebView2 per tab, so the panel shows `—`.
- Memory tiers map to WebView2's two levels: Compact → Low, Normal/Generous → Normal.
- Back/forward state comes from an in-app URL list, because wry does not expose WebView2's `CanGoBack`.
  Redirects and SPA history can make it drift by an entry.
- Windows is the tested target; the code has macOS/Linux branches but they are untested here.

## Requirements

- Rust 1.85+ (pinned in `rust-toolchain.toml`)
- Windows: WebView2 Runtime (Evergreen) and the MSVC build tools
- macOS: 10.15+ (WebKit) · Linux: WebKitGTK 2.42+ and GTK4

## Build and run

```bash
cargo build                 # debug
cargo build --release       # optimized (LTO, stripped)
cargo run --release
```

Quality gates, as run in CI:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo bench                 # startup, config parse, protocol, engine verdict
```

## Layout

```
neu-browser/
├── src/
│   ├── adblock/        Engine facade: verdicts, cosmetics, filter lists, allowlist
│   ├── browser/        Window, chrome webview, tabs, IPC commands, layout
│   ├── config.rs       TOML configuration
│   ├── state.rs        Tab metadata, priorities, memory tiers, stats
│   ├── storage.rs      History, bookmarks, downloads (JSON)
│   ├── protocol.rs     neu:// internal page serving (assets compiled in)
│   ├── lib.rs          Library entry point
│   └── main.rs         Binary entry point
├── resources/          Internal pages (HTML/CSS/JS) and shipped filter lists
├── data/slim-list.txt  Built-in filter list embedded in the binary
├── benches/            Criterion-style benchmark harness
└── docs in BUILD.md, BENCHMARK_REPORT.md, THIRD_PARTY_NOTICES.md
```

## Measured on Windows (release build)

| Metric | Value |
|---|---|
| Cold start to usable window | 871 ms |
| Idle working set | 23.3 MB |
| Idle CPU | 0% |
| Config parse | 42 µs |
| Internal protocol resolve | 8.6 µs |
| Injection script build | 0.9 µs |
| Adblock verdict | 7.5 µs |

See `BENCHMARK_REPORT.md` for method and raw numbers.

## Configuration

`%APPDATA%\neu-browser\config.toml` on Windows, `~/.config/neu-browser/config.toml` elsewhere. Sections:
`window`, `browser`, `adblock`, `privacy`, `ui`, `resources`, `advanced`.

## License

MPL-2.0, the same license as adblock-rust. See [LICENSE](LICENSE).

Third-party components and the licenses of the bundled filter lists are listed in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Credits

- [Brave Software](https://brave.com) for adblock-rust
- [Tauri](https://tauri.app) for tao and wry
- [EasyList](https://easylist.to) authors for the filter lists
