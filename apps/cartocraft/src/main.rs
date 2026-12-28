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
mod wgpu_viewport;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("CartoCraft — Open-Source Cartography & VTT Core")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([960.0, 600.0]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };

    eframe::run_native(
        "CartoCraft",
        native_options,
        Box::new(|cc| Ok(Box::new(app::CartoCraftApp::new(cc)))),
    )
}

#[cfg(target_arch = "wasm32")]
fn main() {
    // WebAssembly browser entrypoint (compiled with eframe WebRunner in Trunk builds).
    let _constructor: fn(&eframe::CreationContext<'_>) -> app::CartoCraftApp =
        app::CartoCraftApp::new;
    let _ = _constructor;
}
