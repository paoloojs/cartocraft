//! Native CLI `--smoke-test` harness for verifying startup latency, `eframe`/`wgpu`
//! frame rendering, and deterministic self-closing exit codes without extra dependencies.

use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Instant;

/// Default number of complete `eframe`/`wgpu` frames rendered before closing in smoke-test mode.
pub const DEFAULT_SMOKE_TEST_FRAMES: u64 = 3;

/// Parsed CLI configuration for `--smoke-test` runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SmokeTestConfig {
    /// Whether `--smoke-test` mode was requested.
    pub enabled: bool,
    /// Number of rendered frames before emitting telemetry and closing cleanly.
    pub target_frames: u64,
    /// Optional startup latency budget in milliseconds (`first_frame_ms <= limit`).
    pub max_startup_ms: Option<u128>,
}

impl Default for SmokeTestConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            target_frames: DEFAULT_SMOKE_TEST_FRAMES,
            max_startup_ms: None,
        }
    }
}

/// Parses native CLI arguments (excluding argv\[0\]) into a [`SmokeTestConfig`].
///
/// # Errors
/// Returns a human-readable error message on missing flag values, invalid integers,
/// or unrecognized arguments. Never panics.
pub fn parse_smoke_test_args(
    args: impl IntoIterator<Item = String>,
) -> Result<SmokeTestConfig, String> {
    let mut cfg = SmokeTestConfig::default();
    let mut iter = args.into_iter();

    while let Some(arg) = iter.next() {
        if arg == "--smoke-test" {
            cfg.enabled = true;
        } else if arg == "--max-startup-ms" {
            let Some(val) = iter.next() else {
                return Err("missing value for --max-startup-ms <MS>".to_string());
            };
            cfg.max_startup_ms = Some(parse_ms_value(&val)?);
        } else if let Some(val) = arg.strip_prefix("--max-startup-ms=") {
            cfg.max_startup_ms = Some(parse_ms_value(val)?);
        } else {
            return Err(format!("unrecognized argument: {arg}"));
        }
    }

    Ok(cfg)
}

fn parse_ms_value(raw: &str) -> Result<u128, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("empty value for --max-startup-ms".to_string());
    }
    trimmed.parse::<u128>().map_err(|_| {
        format!("invalid --max-startup-ms value '{raw}': expected non-negative integer")
    })
}

/// Shared exit status handle written by [`SmokeTestRunner`] and read when `eframe::run_native` returns.
#[derive(Debug, Clone)]
pub struct SmokeTestExitHandle(Arc<AtomicU8>);

impl SmokeTestExitHandle {
    /// Creates a new handle initialized to `ExitCode::SUCCESS`.
    #[must_use]
    pub fn new() -> Self {
        Self(Arc::new(AtomicU8::new(0)))
    }

    /// Converts the recorded status into a process [`ExitCode`].
    pub fn exit_code(&self) -> ExitCode {
        if self.0.load(Ordering::SeqCst) == 0 {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        }
    }

    fn set_failed(&self) {
        self.0.store(1, Ordering::SeqCst);
    }
}

/// Frame-driven smoke-test controller attached to [`crate::app::CartoCraftApp`] on native targets.
pub struct SmokeTestRunner {
    config: SmokeTestConfig,
    start_time: Instant,
    rendered_frames: u64,
    first_frame_ms: Option<u128>,
    completed: bool,
    exit_handle: SmokeTestExitHandle,
}

impl SmokeTestRunner {
    /// Creates a new [`SmokeTestRunner`] anchored at `start_time` (captured at the top of `main`).
    #[must_use]
    pub fn new(
        config: SmokeTestConfig,
        start_time: Instant,
        exit_handle: SmokeTestExitHandle,
    ) -> Self {
        Self {
            config,
            start_time,
            rendered_frames: 0,
            first_frame_ms: None,
            completed: false,
            exit_handle,
        }
    }

    /// Advances the smoke-test state machine at the end of a rendered UI frame.
    pub fn on_frame(&mut self, ctx: &egui::Context, gpu_pipeline_ready: bool) {
        if !self.config.enabled || self.completed {
            return;
        }

        self.rendered_frames = self.rendered_frames.saturating_add(1);
        if self.first_frame_ms.is_none() {
            self.first_frame_ms = Some(self.start_time.elapsed().as_millis());
        }

        if self.rendered_frames < self.config.target_frames {
            ctx.request_repaint();
            return;
        }

        self.completed = true;
        let first_frame_ms = self.first_frame_ms.unwrap_or(0);
        let total_ms = self.start_time.elapsed().as_millis();
        let frames = self.rendered_frames;

        if let Some(limit) = self.config.max_startup_ms
            && first_frame_ms > limit
        {
            eprintln!(
                "SMOKE_TEST status=fail reason=startup_budget_exceeded first_frame_ms={first_frame_ms} max_startup_ms={limit} total_ms={total_ms} frames={frames} gpu_pipeline_ready={gpu_pipeline_ready}"
            );
            self.exit_handle.set_failed();
        } else {
            println!(
                "SMOKE_TEST status=ok first_frame_ms={first_frame_ms} total_ms={total_ms} frames={frames} gpu_pipeline_ready={gpu_pipeline_ready}"
            );
        }

        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn parse_empty_args_disables_smoke_test() {
        let cfg = parse_smoke_test_args(Vec::<String>::new()).expect("empty args");
        assert!(!cfg.enabled);
        assert_eq!(cfg.target_frames, 3);
        assert_eq!(cfg.max_startup_ms, None);
    }

    #[test]
    fn parse_smoke_test_flag_only() {
        let cfg = parse_smoke_test_args(to_strings(&["--smoke-test"])).expect("smoke flag");
        assert!(cfg.enabled);
        assert_eq!(cfg.target_frames, 3);
        assert_eq!(cfg.max_startup_ms, None);
    }

    #[test]
    fn parse_smoke_test_with_max_startup_budget() {
        let cfg = parse_smoke_test_args(to_strings(&["--smoke-test", "--max-startup-ms", "250"]))
            .expect("space-separated budget");
        assert!(cfg.enabled);
        assert_eq!(cfg.max_startup_ms, Some(250));

        let cfg_eq = parse_smoke_test_args(to_strings(&["--smoke-test", "--max-startup-ms=500"]))
            .expect("equals-separated budget");
        assert!(cfg_eq.enabled);
        assert_eq!(cfg_eq.max_startup_ms, Some(500));
    }

    #[test]
    fn parse_rejects_missing_or_invalid_args_without_panicking() {
        assert!(parse_smoke_test_args(to_strings(&["--smoke-test", "--max-startup-ms"])).is_err());
        assert!(parse_smoke_test_args(to_strings(&["--max-startup-ms="])).is_err());
        assert!(
            parse_smoke_test_args(to_strings(&["--smoke-test", "--max-startup-ms", "abc"]))
                .is_err()
        );
        assert!(
            parse_smoke_test_args(to_strings(&["--smoke-test", "--max-startup-ms", "-5"])).is_err()
        );
        assert!(parse_smoke_test_args(to_strings(&["--unknown-flag"])).is_err());
    }
}
