//! Performance benchmarks for neu.
//!
//! Run with: cargo bench --bench browser_benchmarks

#![allow(clippy::expect_used)]

use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;

use neu_browser::adblock::{
    AdblockEngine, CosmeticPayload, EngineConfig, ListOrigin, ResolvedList,
};
use neu_browser::config::Config;
use neu_browser::protocol;

const RULES: &str = r#"
||doubleclick.net^
||googlesyndication.com^
||ads.example.com^$script
@@||example.com/advert/$image
/banner/$image,domain=example.org
-ad-banner.
##.ad-slot
##div.sidebar > .ad
"#;

fn measure<F: FnMut()>(label: &str, mut iterations: u32, mut f: F) -> u128 {
    // Warm-up.
    for _ in 0..8 {
        f();
    }
    let start = Instant::now();
    while iterations > 0 {
        f();
        iterations -= 1;
    }
    let elapsed = start.elapsed().as_millis();
    println!("{label}: {elapsed} ms");
    elapsed
}

fn main() {
    println!("neu benchmarks");

    // Configuration parsing.
    let toml_text = r#"
[window]
width = 1280.0
height = 720.0
maximized = false
theme = "system"

[browser]
homepage = "neu://newtab/"
search_template = "https://search.brave.com/search?q=%s"
restore_session = true
save_history = true
do_not_track = true

[adblock]
enabled = true
cosmetic_filtering = true
scriptlets = true
"#;
    let parse_ms = measure("config parsing (1000x)", 1000, || {
        let config: Config = toml::from_str(toml_text).expect("valid config");
        black_box(config);
    });
    assert!(parse_ms < 5_000, "config parsing regressed");

    // Internal page resolution.
    let pages = [
        "neu://chrome/",
        "neu://newtab/",
        "neu://settings/",
        "neu://history/",
        "neu://nope/",
    ];
    let resolve_ms = measure("protocol resolve (10000x)", 10_000, || {
        for page in pages {
            black_box(protocol::resolve(page));
        }
    });
    assert!(resolve_ms < 5_000, "protocol resolve regressed");

    // Cosmetic injection script construction.
    let payload = CosmeticPayload {
        css: ".ad{display:none!important}\n#banner{display:none!important}".to_string(),
        script: "window.__neu_test = 1".to_string(),
        selectors: 2,
    };
    let inject_ms = measure("injection script (10000x)", 10_000, || {
        black_box(AdblockEngine::injection_script(&payload));
    });
    assert!(inject_ms < 5_000, "injection script regressed");

    // Engine verdict throughput against the builtin list.
    let list = ResolvedList {
        id: "bench".to_string(),
        title: "bench".to_string(),
        origin: ListOrigin::Custom,
        text: RULES.to_string(),
    };
    let engine = AdblockEngine::build(EngineConfig {
        lists: vec![list],
        allowlist: Vec::new(),
        enabled: true,
        cosmetic: true,
        scriptlets: true,
        resources: Vec::new(),
    })
    .expect("bench engine");
    let engine: Arc<AdblockEngine> = engine;

    let urls: Vec<(&str, &str)> = vec![
        ("https://ads.example.com/pixel.gif", "https://example.com/"),
        (
            "https://www.google-analytics.com/analytics.js",
            "https://example.com/",
        ),
        ("https://example.com/advert.png", "https://example.com/"),
        ("https://example.com/page", "https://example.org/"),
    ];
    let checks = 20_000;
    let check_ms = measure("engine checks (20000x)", checks, || {
        for (url, source) in &urls {
            black_box(engine.check(url, source, "image", "get"));
        }
    });
    let per_check = check_ms as f64 / (checks * urls.len() as u32) as f64 * 1000.0;
    println!("engine check average: {per_check:.3} us");
    assert!(per_check < 1_000.0, "engine check regressed");

    println!("all benchmarks completed");
}
