#![forbid(unsafe_code)]
//! CartoCraft — Phase 1 Interactive Vertical Slice.
//!
//! Zero-telemetry, instant-startup desktop & WebAssembly cartography studio
//! built on `eframe` (`wgpu`), `egui_dock`, MVCC generational undo/redo,
//! real-time Line-of-Sight & 2D dynamic lighting, Universal VTT (`.dd2vtt`)
//! interchange, and asynchronous SQLite FTS5 asset indexing.

mod app;
mod arch_tools;
mod creative_tools;
mod demo_scene;
#[cfg(not(target_arch = "wasm32"))]
mod export_gpu;
mod selection;
#[cfg(not(target_arch = "wasm32"))]
mod smoke_test;
mod wgpu_viewport;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    let start_time = std::time::Instant::now();
    let smoke_cfg = match smoke_test::parse_smoke_test_args(std::env::args().skip(1)) {
        Ok(cfg) => cfg,
        Err(err) => {
            eprintln!("CLI argument error: {err}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let exit_handle = smoke_test::SmokeTestExitHandle::new();
    let runner_exit = exit_handle.clone();

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("CartoCraft — Open-Source Cartography & VTT Core")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([960.0, 600.0]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };

    let run_res = eframe::run_native(
        "CartoCraft",
        native_options,
        Box::new(move |cc| {
            let mut app = app::CartoCraftApp::new(cc);
            if smoke_cfg.enabled {
                app = app.with_smoke_test(smoke_test::SmokeTestRunner::new(
                    smoke_cfg,
                    start_time,
                    runner_exit,
                ));
            }
            Ok(Box::new(app))
        }),
    );

    if let Err(err) = run_res {
        eprintln!("CartoCraft failed to start: {err}");
        return std::process::ExitCode::FAILURE;
    }
    exit_handle.exit_code()
}

#[cfg(target_arch = "wasm32")]
fn main() {
    // WebAssembly browser entrypoint (compiled with eframe WebRunner in Trunk builds).
    let _constructor: fn(&eframe::CreationContext<'_>) -> app::CartoCraftApp =
        app::CartoCraftApp::new;
    let _ = _constructor;
}
