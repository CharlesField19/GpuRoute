use super::{
    app::Application,
    controller::{Controller, Mode},
    probe,
};
use eframe::{egui, egui_wgpu};
use gpuroute::settings::*;
use std::{path::PathBuf, sync::Arc, time::Instant};

#[derive(Clone, Debug)]
pub struct Options {
    pub mode: Mode,
    pub count: usize,
    pub malformed: bool,
    pub software: bool,
    pub output: Option<PathBuf>,
    pub hold_ms: Option<u64>,
    pub language: Option<String>,
    pub theme: Option<String>,
    pub readonly_output: bool,
    pub screenshot_settings: bool,
}
impl Options {
    pub fn parse(args: &[String]) -> Result<Self, String> {
        let mut options = Self {
            mode: Mode::Preview,
            count: 5000,
            malformed: false,
            software: false,
            output: None,
            hold_ms: None,
            language: None,
            theme: None,
            readonly_output: false,
            screenshot_settings: false,
        };
        let mut args = args.iter();
        let mut mode_set = false;
        while let Some(arg) = args.next() {
            let mut value = || {
                args.next()
                    .cloned()
                    .ok_or_else(|| format!("Missing value for {arg}"))
            };
            match arg.as_str() {
                "--preview" | "--read-only" | "--live" => {
                    if mode_set {
                        return Err(
                            "Choose one capability: --preview, --read-only, or --live".into()
                        );
                    }
                    mode_set = true;
                    options.mode = match arg.as_str() {
                        "--live" => Mode::Live,
                        "--read-only" => Mode::ReadOnly,
                        _ => Mode::Preview,
                    };
                }
                "--demo" | "--demo-rows" => {
                    options.count = value()?.parse().map_err(|_| "Invalid demo row count")?;
                    if ![100, 1000, 5000, 10000].contains(&options.count) {
                        return Err("Demo rows must be 100, 1000, 5000 or 10000".into());
                    }
                }
                "--malformed" | "--unknown-adapter" => options.malformed = true,
                "--software" => options.software = true,
                "--smoke-output" | "--readonly-output" => {
                    if options.output.is_some() {
                        return Err("Choose one evidence output mode".into());
                    }
                    options.output = Some(PathBuf::from(value()?));
                    options.readonly_output = arg == "--readonly-output";
                }
                "--screenshot-settings" => options.screenshot_settings = true,
                "--hold-ms" => {
                    options.hold_ms = Some(value()?.parse().map_err(|_| "Invalid hold duration")?);
                    if options.hold_ms.is_some_and(|ms| ms > 120000) {
                        return Err("Hold duration exceeds 120000ms".into());
                    }
                }
                "--language" => {
                    let v = value()?;
                    if !["zh_CN", "en_US", "system"].contains(&v.as_str()) {
                        return Err("Invalid language".into());
                    }
                    options.language = Some(v)
                }
                "--theme" => {
                    let v = value()?;
                    if !["light", "dark", "system"].contains(&v.as_str()) {
                        return Err("Invalid theme".into());
                    }
                    options.theme = Some(v)
                }
                _ => return Err(format!("Unknown option: {arg}")),
            }
        }
        if options.output.is_some() && options.mode != Mode::Preview && !options.readonly_output {
            return Err("Automated smoke is preview-only; real capabilities cannot be combined with --smoke-output".into());
        }
        if options.readonly_output && options.mode != Mode::ReadOnly {
            return Err("--readonly-output requires explicit --read-only; never live".into());
        }
        if options.screenshot_settings && options.output.is_none() {
            return Err("--screenshot-settings requires an evidence output mode".into());
        }
        if options.hold_ms.is_some() && options.output.is_none() {
            return Err("--hold-ms requires --smoke-output".into());
        }
        Ok(options)
    }
}

pub fn run() -> Result<(), String> {
    let started = Instant::now();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args
        .iter()
        .any(|a| a == "--probe-output" || a == "--technical-probe")
    {
        let mut iter = args.iter();
        while let Some(arg) = iter.next() {
            match arg.as_str() {
                "--probe-output" => {
                    iter.next().ok_or("Missing probe output path")?;
                }
                "--technical-probe" | "--software" => {}
                _ => return Err(format!("Unknown technical probe option: {arg}")),
            }
        }
        return probe::run().map_err(|e| e.to_string());
    }
    let options = Options::parse(&args)?;
    let output = options.output.clone();
    let diagnostic = output
        .clone()
        .unwrap_or_else(|| std::env::temp_dir().join("opencode/gpuroute-preview"));
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        let _ = std::fs::create_dir_all(&diagnostic);
        let _ = std::fs::write(diagnostic.join("error.txt"), p.to_string());
        hook(p);
    }));
    // Automated scenarios are fully in memory, ignoring all production/preview config overrides.
    let config = if output.is_none() {
        Some(
            ConfigService::load(
                resolve_config_path(if options.mode == Mode::Live {
                    ConfigMode::Live
                } else {
                    ConfigMode::Preview
                })
                .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?,
        )
    } else {
        None
    };
    let mut settings = config
        .as_ref()
        .map(|c| c.settings().clone())
        .unwrap_or_default();
    if let Some(language) = &options.language {
        settings.language = language.clone()
    }
    if let Some(theme) = &options.theme {
        settings.theme = theme.clone()
    }
    let software = options.software || !settings.hardware_accel;
    let selected = settings.render_gpu.clone();
    let controller = Controller::new(options.mode, settings, config);
    let mut setup = egui_wgpu::WgpuSetupCreateNew::default();
    setup.instance_descriptor.backends = wgpu::Backends::DX12;
    let default_descriptor = setup.device_descriptor.clone();
    setup.device_descriptor = Arc::new(move |adapter| {
        let mut d = default_descriptor(adapter);
        d.required_limits.max_non_sampler_bindings = 4096;
        d.memory_hints = wgpu::MemoryHints::Manual {
            suballocated_device_memory_block_size: 1_048_576..4_194_304,
        };
        d
    });
    setup.native_adapter_selector = Some(Arc::new(move |adapters, surface| {
        let compatible: Vec<_> = adapters
            .iter()
            .filter(|a| {
                let i = a.get_info();
                (i.device_type == wgpu::DeviceType::Cpu) == software
                    && surface.is_none_or(|s| a.is_surface_supported(s))
            })
            .collect();
        if software || selected == "auto" {
            return compatible.first().map(|a| (*a).clone()).ok_or_else(|| {
                format!(
                    "No compatible {} adapter",
                    if software { "CPU/WARP" } else { "hardware" }
                )
            });
        }
        // Validate the full routing ID against actual native metadata, not just vendor/device.
        let mut context = gpuroute::scanner::ScanContext::new(Default::default());
        let gpus =
            gpuroute::windows::system::enumerate_gpus(&mut context).map_err(|e| e.to_string())?;
        let gpu = requested_renderer(&gpus, &selected)?;
        let matches = compatible.into_iter().filter_map(|adapter| {
            let (luid, desktop) =
                crate::platform::renderer::dx12_identity(adapter, &gpu.adapter_id)?;
            Some((adapter, luid, desktop))
        });
        crate::platform::renderer::unique_adapter(matches)
            .cloned()
            .map_err(|reason| format!("Rendering GPU {selected} cannot be selected: {reason}"))
    }));
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1220.0, 760.0])
            .with_min_inner_size([940.0, 600.0]),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: egui_wgpu::WgpuConfiguration {
            wgpu_setup: setup.into(),
            desired_maximum_frame_latency: Some(1),
            ..Default::default()
        },
        ..Default::default()
    };
    eframe::run_native(
        "GpuRoute 1.1.0 Preview",
        native,
        Box::new(move |cc| {
            Ok(Box::new(Application::new(
                cc, controller, options, started,
            )?))
        }),
    )
    .map_err(|e| e.to_string())
}

pub(super) fn requested_renderer<'a>(
    gpus: &'a [gpuroute::domain::GpuAdapter],
    selected: &str,
) -> Result<&'a gpuroute::domain::GpuAdapter, String> {
    gpus.iter().find(|g|g.adapter_id.eq_ignore_ascii_case(selected)).ok_or_else(||format!("Requested rendering GPU unavailable: {selected}. Edit preview settings or select auto; no silent fallback."))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn parse(args: &[&str]) -> Result<Options, String> {
        Options::parse(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }
    #[test]
    fn invalid_cli_never_escalates_to_live() {
        assert_eq!(parse(&[]).unwrap().mode, Mode::Preview);
        for args in [
            vec!["--live", "--smoke-output", "x"],
            vec!["--read-only", "--live"],
            vec!["--demo", "400"],
            vec!["--typo"],
            vec!["--language", "invalid"],
            vec!["--smoke-output"],
            vec!["--live", "--readonly-output", "x"],
            vec!["--readonly-output", "x"],
            vec!["--screenshot-settings"],
        ] {
            assert!(parse(&args).is_err(), "{args:?}")
        }
    }
}
