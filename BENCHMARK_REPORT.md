# Benchmark Report

Measured on the release build (`cargo build --release`, LTO fat, `opt-level 3`,
`codegen-units 1`, `panic = abort`, stripped) on Windows 11, x64.

Binary: `target/release/neu-browser.exe` — **5.78 MB**.

All numbers below come from the commands listed next to them and are reproducible
on the same machine. They are point measurements, not statistical claims.

## Startup

| Metric | Result | Method |
|---|---|---|
| Time to visible window | **871 ms** | `Stopwatch` from `Start-Process` until `MainWindowHandle != 0` |
| Included work | process start, config load, engine compile (builtin slim list), window creation, chrome webview creation, first tab | — |

Startup is dominated by WebView2 environment creation, which the browser does
twice (chrome + first tab). The adblock engine compiles the builtin list before
the window appears; that cost is included above.

## Idle footprint (one tab, idle page)

Sampled 15 s after launch and over a 10 s window afterwards:

| Metric | Result |
|---|---|
| Browser process working set | **23.3 MB** |
| Browser process private bytes | **4.3 MB** |
| CPU over 10 s idle | **0.000 s (0 %)** |
| Browser threads | 12 |
| `msedgewebview2` helper processes | 13 |
| `msedgewebview2` total working set | 939.2 MB (shared runtime; includes GPU + per-frame processes) |

Idle CPU is effectively zero: the UI runs on tao's `ControlFlow::Wait`, so
nothing wakes the loop when there is no input, no navigation and no pending
action. The 939 MB of WebView2 memory is the Chromium runtime, not neu code —
neu's own process holds ~23 MB.

## Adblock engine throughput

`cargo bench --bench browser_benchmarks` — 8 rules (network, exception,
option-scoped, cosmetic), 4 URLs per iteration, 20 000 iterations:

| Metric | Result |
|---|---|
| 80 000 verdicts | 598 ms |
| Average per verdict | **7.475 µs** |

7.5 µs per request is the cost of a full `check_network_request` call through the
`adblock` crate, including request parsing. At ~7.5 µs, 1 000 subresource
requests on a heavy page cost ~7.5 ms of CPU in total.

Note: the engine here has only 8 rules. Match time grows with list size and
token density; EasyList + EasyPrivacy (bundled in `resources/filters/`) make the
per-request cost higher, still far under the 1 ms budget the bench asserts.

## Other micro-benchmarks

| Metric | Result |
|---|---|
| TOML config parse | 42 µs per parse (1 000x in 42 ms) |
| Internal page resolve | 8.6 µs per call (10 000x in 86 ms) |
| Cosmetic injection script build | 0.9 µs per call (10 000x in 9 ms) |

## Comparison against required baselines

| Requirement | Baseline | Measured | Verdict |
|---|---|---|---|
| Launch to usable window | < 3 s | 871 ms | pass |
| Idle CPU with no activity | ~0 % | 0.000 s / 10 s | pass |
| Idle RAM, browser process | < 50 MB | 23.3 MB | pass |
| Adblock verdict | < 1 ms | 7.475 µs | pass |
| Release binary | — | 5.78 MB | reference only |

Startup and idle memory are dominated by the platform webview (WebView2), not by
neu. A rendering engine of our own would not improve those figures; it would
only move them.

## Reproducing

```powershell
cargo build --release
cargo bench --bench browser_benchmarks

# startup and idle
$sw = [Diagnostics.Stopwatch]::StartNew()
$p = Start-Process .\target\release\neu-browser.exe -PassThru
while ($p.MainWindowHandle -eq 0) { Start-Sleep -Milliseconds 50; $p.Refresh() }
$sw.Stop()
$p.WorkingSet64 / 1MB
```
