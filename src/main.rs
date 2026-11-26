//! Binary entry point: wires configuration, the adblock engine, storage and
//! the event loop together, then runs until the window closes.

use neu_browser::adblock::{resolve, AdblockEngine, EngineConfig};
use neu_browser::browser::{create_window, AppEvent, Browser};
use neu_browser::config::{Config, Paths};
use neu_browser::error::Result;
use neu_browser::storage::Storage;

use tao::event::Event;
use tao::event_loop::{ControlFlow, EventLoopBuilder};

fn main() {
    if let Err(error) = run() {
        eprintln!("neu: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let paths = Paths::resolve();
    let config_path = paths.config_file();
    let config = Config::load(&config_path)?;

    // Build the protected adblock engine from the builtin list plus any extra
    // lists the user enabled. The engine is never rewritten or downscoped.
    let resolved = resolve(&paths.filter_dir(), &config.adblock.extra_lists);
    let engine = AdblockEngine::build(EngineConfig {
        lists: resolved,
        allowlist: config.adblock.allowlist.clone(),
        enabled: config.adblock.enabled,
        cosmetic: config.adblock.cosmetic_filtering,
        scriptlets: config.adblock.scriptlets,
    })?;

    let store = Storage::new(paths.clone());
    let event_loop = EventLoopBuilder::<AppEvent>::with_user_event().build();
    let window = create_window(&event_loop, &config);
    // The build stamp makes a stale binary obvious at a glance.
    window.set_title(&build_stamp());
    let proxy = event_loop.create_proxy();
    let mut browser = Browser::new(window, engine, store, paths, config, proxy)?;

    event_loop.run(move |event, _target, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::WindowEvent { event, .. } => match event {
                tao::event::WindowEvent::CloseRequested => *control_flow = ControlFlow::Exit,
                tao::event::WindowEvent::Resized(_) => browser.layout(),
                tao::event::WindowEvent::ScaleFactorChanged { .. } => browser.layout(),
                _ => {}
            },
            Event::UserEvent(AppEvent::Wake) => browser.drain(),
            Event::LoopDestroyed => {
                if let Err(error) = browser.persist() {
                    tracing::warn!("failed to persist state: {error}");
                }
            }
            _ => {}
        }
    })
}

/// Compile-time-independent stamp: the binary's own write time.
fn build_stamp() -> String {
    let built = std::env::current_exe()
        .and_then(|path| std::fs::metadata(path).map(|meta| meta.modified()))
        .ok()
        .and_then(|time| time.ok())
        .map_or_else(
            || "unknown".to_string(),
            |time| {
                chrono::DateTime::<chrono::Local>::from(time)
                    .format("%d %b %H:%M")
                    .to_string()
            },
        );
    format!("neu \u{2014} built {built}")
}
