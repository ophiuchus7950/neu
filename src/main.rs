//! Binary entry point: wires configuration, the adblock engine, storage and
//! the event loop together, then runs until the window closes.

use neu_browser::adblock::{resolve, resolve_scriptlet_resources, AdblockEngine, EngineConfig};
use neu_browser::browser::{create_window, AppEvent, Browser};
use neu_browser::config::{Config, Paths};
use neu_browser::error::Result;
use neu_browser::storage::Storage;

use tao::event::Event;
use tao::event_loop::{ControlFlow, EventLoopBuilder};

fn main() {
    if let Err(error) = run() {
        report(&error);
        std::process::exit(1);
    }
}

/// Where a GUI user will actually see a fatal startup error.
///
/// A double-clicked release build has no console, so a silent exit looks like a
/// broken download. One dialog, plus the usual stderr line for terminal runs.
fn report(error: &neu_browser::error::Error) {
    eprintln!("neu: {error}");

    #[cfg(windows)]
    {
        // Declared locally so this costs nothing on other platforms.
        extern "system" {
            fn MessageBoxW(
                hwnd: *mut core::ffi::c_void,
                text: *const u16,
                caption: *const u16,
                kind: u32,
            ) -> i32;
        }

        let body = format!(
            "{error}\n\nIf neu has never run on this machine, install the WebView2 runtime:\n\
             https://go.microsoft.com/fwlink/p/?LinkId=2124703"
        );
        let body: Vec<u16> = body.encode_utf16().chain(std::iter::once(0)).collect();
        let title: Vec<u16> = "neu Browser"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();

        // SAFETY: both buffers are NUL-terminated and outlive the call, and a
        // null owner window is valid for a standalone dialog.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                body.as_ptr(),
                title.as_ptr(),
                0x0000_0010, // MB_ICONERROR
            );
        }
    }
}

fn run() -> Result<()> {
    tracing_subscriber::fmt()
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
    // Scriptlet resources need a cold network fetch on first run. Never block
    // window creation on that: fetch on a thread and fall back to an empty
    // set when they are not ready — the cache still lands on disk, so the
    // next launch picks them up.
    let (resource_tx, resource_rx) = std::sync::mpsc::channel();
    let scriptlet_dir = paths.data_dir.clone();
    std::thread::spawn(move || {
        let _ = resource_tx.send(resolve_scriptlet_resources(&scriptlet_dir));
    });
    let resources = resource_rx
        .recv_timeout(std::time::Duration::from_secs(8))
        .unwrap_or_default();
    let engine = AdblockEngine::build(EngineConfig {
        lists: resolved,
        allowlist: config.adblock.allowlist.clone(),
        enabled: config.adblock.enabled,
        cosmetic: config.adblock.cosmetic_filtering,
        scriptlets: config.adblock.scriptlets,
        resources,
    })?;
    engine.set_level(config.adblock.level);
    engine.set_block_scripts(config.adblock.block_scripts);
    engine.set_fingerprinting(config.adblock.block_fingerprinting);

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
