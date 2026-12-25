//! Compatibility-only technical probe. Never selected by normal application startup.
use crate::platform;

use eframe::{egui, egui_wgpu};
use serde_json::json;
use std::{
    path::PathBuf,
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};

struct Probe {
    started: Instant,
    output: Option<PathBuf>,
    adapter: String,
    device_type: String,
    font: String,
    search: String,
    rows: Vec<String>,
    visible: Vec<usize>,
    worker: mpsc::Receiver<usize>,
    worker_done: bool,
    frames: usize,
    first_ui_ms: Option<f64>,
    list_ms: f64,
    screenshot_requested: bool,
    error: Option<String>,
}

impl Probe {
    fn new(cc: &eframe::CreationContext<'_>, started: Instant, output: Option<PathBuf>) -> Self {
        let mut fonts = egui::FontDefinitions::default();
        let mut font = String::new();
        if let Ok((data, path)) = platform::font::system_cjk() {
            fonts.font_data.insert(
                "system-cjk".into(),
                egui::FontData::from_static(data).into(),
            );
            for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts
                    .families
                    .entry(family)
                    .or_default()
                    .insert(0, "system-cjk".into());
            }
            font = path.display().to_string();
        }
        cc.egui_ctx.set_fonts(fonts);
        let info = cc.wgpu_render_state.as_ref().map(|r| r.adapter.get_info());
        let (tx, worker) = mpsc::channel();
        let ctx = cc.egui_ctx.clone();
        std::thread::spawn(move || {
            let count = (0..5000).filter(|i| i % 2 == 0).count();
            let _ = tx.send(count);
            ctx.request_repaint();
        });
        Self {
            started,
            output,
            adapter: info.as_ref().map(|i| i.name.clone()).unwrap_or_default(),
            device_type: info
                .map(|i| format!("{:?}", i.device_type))
                .unwrap_or_default(),
            font,
            search: String::new(),
            rows: (0..5000)
                .map(|i| format!("中文应用程序 {i:04} — 图形首选项 / GPU preference"))
                .collect(),
            visible: (0..5000).collect(),
            worker,
            worker_done: false,
            frames: 0,
            first_ui_ms: None,
            list_ms: 0.0,
            screenshot_requested: false,
            error: None,
        }
    }

    fn save_evidence(&self, image: &egui::ColorImage) -> Result<(), Box<dyn std::error::Error>> {
        let dir = self
            .output
            .as_ref()
            .ok_or("missing probe output directory")?;
        std::fs::create_dir_all(dir)?;
        // BMP uses only basic I/O; no image codec or font is added to the distribution.
        let width = image.size[0];
        let height = image.size[1];
        let stride = (width * 3 + 3) & !3;
        let mut bmp = vec![0u8; 54 + stride * height];
        bmp[0..2].copy_from_slice(b"BM");
        let len = bmp.len() as u32;
        bmp[2..6].copy_from_slice(&len.to_le_bytes());
        bmp[10..14].copy_from_slice(&54u32.to_le_bytes());
        bmp[14..18].copy_from_slice(&40u32.to_le_bytes());
        bmp[18..22].copy_from_slice(&(width as i32).to_le_bytes());
        bmp[22..26].copy_from_slice(&(height as i32).to_le_bytes());
        bmp[26..28].copy_from_slice(&1u16.to_le_bytes());
        bmp[28..30].copy_from_slice(&24u16.to_le_bytes());
        for y in 0..height {
            for x in 0..width {
                let color = image.pixels[y * width + x];
                let offset = 54 + (height - 1 - y) * stride + x * 3;
                bmp[offset..offset + 3].copy_from_slice(&[color.b(), color.g(), color.r()]);
            }
        }
        std::fs::write(dir.join("chinese.bmp"), bmp)?;
        std::fs::write(
            dir.join("probe.json"),
            serde_json::to_vec_pretty(&json!({
                "version": env!("CARGO_PKG_VERSION"), "adapter": self.adapter,
                "device_type": self.device_type, "font": self.font,
                "rows": self.rows.len(), "worker_done": self.worker_done,
                "first_ui_ms": self.first_ui_ms, "first_list_ui_ms": self.list_ms,
                "screenshot_size": image.size, "frames": self.frames,
                "note": "UI timing is CPU submission, not input-to-present latency; no real preferences accessed"
            }))?,
        )?;
        Ok(())
    }
}

impl eframe::App for Probe {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.frames += 1;
        if self.worker.try_recv().is_ok() {
            self.worker_done = true;
        }
        let events = ctx.input(|i| i.events.clone());
        for event in events {
            if let egui::Event::Screenshot { image, .. } = event {
                match self.save_evidence(&image) {
                    Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                    Err(error) => self.error = Some(error.to_string()),
                }
            }
        }
        egui::TopBottomPanel::top("header").show(ctx, |ui| {
            ui.heading("GpuRoute 1.1.0 — 中文与渲染技术验证");
            ui.colored_label(
                egui::Color32::YELLOW,
                "独立预览 · 演示数据 · 不读取或修改真实图形偏好",
            );
            ui.label(format!("{} / {}", self.adapter, self.device_type));
            ui.label(format!("系统字体：{}", self.font));
            ui.horizontal(|ui| {
                ui.label("搜索应用 / Search:");
                if ui.text_edit_singleline(&mut self.search).changed() {
                    let query = self.search.to_lowercase();
                    self.visible = self
                        .rows
                        .iter()
                        .enumerate()
                        .filter_map(|(i, r)| r.to_lowercase().contains(&query).then_some(i))
                        .collect();
                }
                ui.label(format!("{} / 5000", self.visible.len()));
            });
            ui.label(if self.worker_done {
                "后台任务：已完成（2500 项）"
            } else {
                "后台任务：处理中"
            });
            if self.font.is_empty() {
                ui.colored_label(egui::Color32::RED, "错误：未找到系统中文字体");
            }
            if let Some(error) = &self.error {
                ui.colored_label(egui::Color32::RED, error);
            }
        });
        let list_started = Instant::now();
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show_rows(ui, 28.0, self.visible.len(), |ui, range| {
                for row in range {
                    ui.horizontal(|ui| {
                        ui.set_min_height(28.0);
                        ui.label(format!("{:04}", self.visible[row]));
                        ui.label(&self.rows[self.visible[row]]);
                        ui.label("系统默认 / System default");
                    });
                }
            });
        });
        if self.first_ui_ms.is_none() {
            self.first_ui_ms = Some(self.started.elapsed().as_secs_f64() * 1000.0);
            self.list_ms = list_started.elapsed().as_secs_f64() * 1000.0;
        }
        if let Some(dir) = &self.output {
            if self.frames >= 3 && self.worker_done && !self.screenshot_requested {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                self.screenshot_requested = true;
            }
            if self.started.elapsed() > Duration::from_secs(25) {
                let _ = std::fs::create_dir_all(dir);
                let _ = std::fs::write(
                    dir.join("error.txt"),
                    self.error
                        .as_deref()
                        .unwrap_or("Screenshot/worker timed out"),
                );
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }
}

pub fn run() -> eframe::Result {
    let started = Instant::now();
    let args: Vec<String> = std::env::args().collect();
    let software = args.iter().any(|a| a == "--software");
    let output = args
        .windows(2)
        .find(|a| a[0] == "--probe-output")
        .map(|a| PathBuf::from(&a[1]));
    if let Some(dir) = output.clone() {
        let previous_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |panic| {
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(dir.join("error.txt"), panic.to_string());
            previous_hook(panic);
        }));
    }
    let mut setup = egui_wgpu::WgpuSetupCreateNew::default();
    setup.instance_descriptor.backends = wgpu::Backends::DX12;
    let default_descriptor = setup.device_descriptor.clone();
    setup.device_descriptor = Arc::new(move |adapter| {
        let mut descriptor = default_descriptor(adapter);
        // This UI has a bounded icon cache, not a million simultaneously bound resources.
        // D3D12 eagerly reserves its descriptor heap at this requested limit.
        descriptor.required_limits.max_non_sampler_bindings = 4096;
        descriptor.memory_hints = wgpu::MemoryHints::Manual {
            suballocated_device_memory_block_size: 1_048_576..4_194_304,
        };
        descriptor
    });
    setup.native_adapter_selector = Some(Arc::new(move |adapters, surface| {
        adapters
            .iter()
            .find(|adapter| {
                let cpu = adapter.get_info().device_type == wgpu::DeviceType::Cpu;
                cpu == software && surface.is_none_or(|s| adapter.is_surface_supported(s))
            })
            .cloned()
            .ok_or_else(|| {
                format!(
                    "No compatible {} graphics adapter",
                    if software { "CPU/WARP" } else { "hardware" }
                )
            })
    }));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1000.0, 700.0]),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: egui_wgpu::WgpuConfiguration {
            wgpu_setup: setup.into(),
            desired_maximum_frame_latency: Some(1),
            ..Default::default()
        },
        ..Default::default()
    };
    let result = eframe::run_native(
        "GpuRoute 1.1.0 Preview",
        options,
        Box::new(move |cc| Ok(Box::new(Probe::new(cc, started, output)))),
    );
    if let Err(error) = &result {
        if let Some(dir) = args
            .windows(2)
            .find(|a| a[0] == "--probe-output")
            .map(|a| PathBuf::from(&a[1]))
        {
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(dir.join("error.txt"), error.to_string());
        }
    }
    result
}
