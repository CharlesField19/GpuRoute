use super::{
    controller::*,
    icons::Icons,
    jobs::{JobCompletion, ScanRequest, UiJob},
    startup::Options,
};
use crate::platform::font;
use eframe::egui::{self, Color32, RichText};
use gpuroute::{domain::*, settings::AppSettings};
use std::{
    path::Path,
    time::{Duration, Instant},
};

fn system_string(key: &str, name: &str) -> Option<String> {
    use gpuroute::windows::registry::{Hive, RegistryKey};
    RegistryKey::open(
        Hive::CurrentUser,
        key,
        windows::Win32::System::Registry::KEY_READ,
    )
    .ok()
    .flatten()?
    .read(name)
    .ok()
    .flatten()?
    .string()
    .ok()
}
fn system_zh() -> bool {
    system_string(r"Control Panel\International", "LocaleName").is_some_and(|s| s.starts_with("zh"))
}
fn system_animation() -> bool {
    system_string(r"Control Panel\Desktop\WindowMetrics", "MinAnimate").is_none_or(|s| s != "0")
}
fn text(zh: bool, chinese: &str, english: &str) -> String {
    if zh { chinese } else { english }.into()
}

pub struct Application {
    c: Controller,
    options: Options,
    icons: Icons,
    job: Option<UiJob>,
    terminal: Option<JobCompletion>,
    started: Instant,
    first_ui_ms: Option<f64>,
    first_list_ms: Option<f64>,
    scan_ms: Option<f64>,
    scan_started: Option<Instant>,
    adapter: String,
    device_type: String,
    font_diagnostic: String,
    fonts: Option<Vec<font::FontChoice>>,
    settings_page: bool,
    confirm_cleanup: bool,
    confirm_delete: Option<Vec<AppIdentity>>,
    progress: String,
    search_focus: bool,
    table_focus: bool,
    scroll_to: Option<usize>,
    system_zh: bool,
    system_animations: bool,
    frames: usize,
    smoke_stage: u8,
    smoke_passed: bool,
    screenshot_requested: bool,
    screenshot_saved: bool,
    smoke_search_ms: f64,
    ready_at: Option<Instant>,
    first_list_from_ready_ms: Option<f64>,
    search_at: Option<Instant>,
    search_to_next_ui_ms: Option<f64>,
    restart_required: bool,
    exit_ready: bool,
    last_search_text: String,
}
impl Application {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        c: Controller,
        options: Options,
        started: Instant,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let mut definitions = egui::FontDefinitions::default();
        let mut diagnostics = Vec::new();
        // Selected UI and mono faces are installed for the life of this process. Changing
        // either is explicitly restart-required, so old atlases/mappings cannot accumulate.
        match font::selected_fonts(&c.settings.ui_font, &c.settings.mono_font) {
            Ok(fonts) => {
                for (i, (choice, bytes)) in fonts.iter().enumerate() {
                    let name = format!("selected-{i}");
                    let mut data = egui::FontData::from_static(bytes);
                    data.index = choice.index;
                    definitions.font_data.insert(name.clone(), data.into());
                    let family = if i == 0 {
                        egui::FontFamily::Proportional
                    } else {
                        egui::FontFamily::Monospace
                    };
                    definitions
                        .families
                        .entry(family)
                        .or_default()
                        .insert(0, name);
                    let requested = if i == 0 {
                        &c.settings.ui_font
                    } else {
                        &c.settings.mono_font
                    };
                    if !requested.eq_ignore_ascii_case(&choice.family) {
                        diagnostics.push(format!(
                            "Font unavailable / 字体不可用: {requested}; using / 使用 {}",
                            choice.family
                        ));
                    } else {
                        diagnostics.push(choice.family.clone());
                    }
                }
            }
            Err(error) => diagnostics.push(format!("FONT WARNING: {error}; egui Latin fallback")),
        }
        match font::system_cjk() {
            Ok((bytes, _)) => {
                definitions.font_data.insert(
                    "cjk-fallback".into(),
                    egui::FontData::from_static(bytes).into(),
                );
                for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                    definitions
                        .families
                        .entry(family)
                        .or_default()
                        .push("cjk-fallback".into());
                }
            }
            Err(error) => return Err(error.into()),
        }
        cc.egui_ctx.set_fonts(definitions);
        let info = cc.wgpu_render_state.as_ref().map(|r| r.adapter.get_info());
        let mut app = Self {
            c,
            options,
            icons: Icons::new(cc.egui_ctx.clone())?,
            job: None,
            terminal: None,
            started,
            first_ui_ms: None,
            first_list_ms: None,
            scan_ms: None,
            scan_started: None,
            adapter: info.as_ref().map(|i| i.name.clone()).unwrap_or_default(),
            device_type: info
                .map(|i| format!("{:?}", i.device_type))
                .unwrap_or_default(),
            font_diagnostic: diagnostics.join(" / "),
            fonts: None,
            settings_page: false,
            confirm_cleanup: false,
            confirm_delete: None,
            progress: String::new(),
            search_focus: false,
            table_focus: true,
            scroll_to: None,
            system_zh: system_zh(),
            system_animations: system_animation(),
            frames: 0,
            smoke_stage: 0,
            smoke_passed: false,
            screenshot_requested: false,
            screenshot_saved: false,
            smoke_search_ms: 0.0,
            ready_at: None,
            first_list_from_ready_ms: None,
            search_at: None,
            search_to_next_ui_ms: None,
            restart_required: false,
            exit_ready: false,
            last_search_text: String::new(),
        };
        app.apply_settings(&cc.egui_ctx);
        Ok(app)
    }
    fn zh(&self) -> bool {
        self.c.settings.language == "zh_CN"
            || (self.c.settings.language == "system" && self.system_zh)
    }
    fn apply_settings(&mut self, ctx: &egui::Context) {
        apply_runtime(ctx, &self.c.settings, self.system_animations);
    }
    fn start_scan(&mut self, ctx: &egui::Context) {
        let Some(id) = self.c.begin() else { return };
        self.icons.refresh();
        self.scan_started = Some(Instant::now());
        let snapshot = if self.c.mode == Mode::Preview {
            self.c.preview_snapshot()
        } else {
            vec![]
        };
        let wake = ctx.clone();
        match UiJob::spawn(
            ScanRequest {
                id,
                mode: self.c.mode,
                folders: self.c.folders.clone(),
                count: self.options.count,
                malformed: self.options.malformed,
                snapshot,
                load_gpus: self.c.gpus.is_empty(),
            },
            move || wake.request_repaint(),
        ) {
            Ok(job) => self.job = Some(job),
            Err(error) => {
                self.c.busy = false;
                self.c.error = Some(error.to_string())
            }
        }
        self.progress = text(self.zh(), "正在扫描…", "Scanning…");
    }
    fn receive(&mut self, ctx: &egui::Context) {
        self.icons.drain(ctx);
        if let Some(job) = &mut self.job {
            for event in job.progress.try_iter() {
                if let Some(value) = event.for_job(self.c.job_id) {
                    self.progress = format!("{value:?}")
                }
            }
            if self.terminal.is_none() {
                self.terminal = job.completion.try_recv().ok();
            }
            if self.terminal.is_some() {
                if job.join_if_finished() {
                    self.job.take();
                    let completion = self.terminal.take().unwrap();
                    if completion.result.job_id == self.c.job_id
                        && !self.c.cancelled
                        && !self.c.closing
                        && completion.result.value.is_ok()
                        && !completion.gpus.is_empty()
                    {
                        self.c.gpus = completion.gpus;
                    }
                    if completion.result.job_id == self.c.job_id && completion.result.value.is_ok()
                    {
                        self.ready_at = Some(Instant::now());
                    }
                    self.c.complete(completion.result);
                    self.scan_ms = self
                        .scan_started
                        .map(|t| t.elapsed().as_secs_f64() * 1000.0);
                    self.progress = text(self.zh(), "就绪 · F5 刷新", "Ready · F5 refresh");
                } else {
                    ctx.request_repaint_after(Duration::from_millis(10));
                }
            }
        }
    }
    fn request_close(&mut self) {
        self.c.closing = true;
        self.c.cancelled = true;
        if let Some(job) = &self.job {
            job.cancel.cancel()
        }
        self.icons.shutdown();
    }
    fn close_lifecycle(&mut self, ctx: &egui::Context) {
        if self.c.closing {
            let icons_joined = self.icons.join_if_finished();
            if self.job.is_none() && icons_joined {
                self.exit_ready = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close)
            } else {
                ctx.request_repaint_after(Duration::from_millis(20));
            }
        }
    }
    fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.input_mut(|i| {
            i.consume_key(egui::Modifiers::CTRL, egui::Key::F)
                || i.consume_key(egui::Modifiers::CTRL, egui::Key::K)
        }) {
            self.settings_page = false;
            self.search_focus = true;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F5)) {
            self.start_scan(ctx)
        }
        if !self.settings_page && self.table_focus && !ctx.memory(|m| m.any_popup_open()) {
            for (key, delta) in [(egui::Key::ArrowUp, -1), (egui::Key::ArrowDown, 1)] {
                let shift = ctx.input(|i| i.modifiers.shift);
                if ctx.input_mut(|i| {
                    i.consume_key(
                        if shift {
                            egui::Modifiers::SHIFT
                        } else {
                            egui::Modifiers::NONE
                        },
                        key,
                    )
                }) {
                    self.scroll_to = self.c.navigate(delta, shift);
                }
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::A)) {
                for &index in &self.c.visible {
                    self.c.selected.insert(self.c.apps[index].target.identity());
                }
            }
        }
    }
    fn header(&mut self, ctx: &egui::Context) {
        let zh = self.zh();
        let writable = self.c.mode.writable() && !self.c.busy && !self.c.closing;
        egui::TopBottomPanel::top("header").show(ctx, |ui| {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.heading("GpuRoute");
                ui.label(
                    RichText::new("1.1.0 PREVIEW")
                        .small()
                        .color(Color32::from_rgb(50, 165, 190)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .selectable_label(self.settings_page, text(zh, "设置", "Settings"))
                        .clicked()
                    {
                        self.settings_page = !self.settings_page
                    }
                    if ui
                        .selectable_label(!self.settings_page, text(zh, "应用", "Apps"))
                        .clicked()
                    {
                        self.settings_page = false
                    }
                });
            });
            let banner = match self.c.mode {
                Mode::Preview => text(
                    zh,
                    "DEMO / MOCK · 内存演示，不改真实偏好",
                    "DEMO / MOCK · In-memory preferences; no production writes",
                ),
                Mode::ReadOnly => text(
                    zh,
                    "REAL READ-ONLY · 真实只读，禁止写入",
                    "REAL READ-ONLY · Native scan; all preference writes disabled",
                ),
                Mode::Live => text(
                    zh,
                    "LIVE · 将写入真实 Windows 图形偏好",
                    "LIVE · Actions write real Windows GPU preferences",
                ),
            };
            ui.colored_label(
                if self.c.mode == Mode::Live {
                    Color32::LIGHT_RED
                } else {
                    Color32::from_rgb(60, 170, 170)
                },
                banner,
            );
            if !self.settings_page {
                ui.add_space(6.0);
                let counts = [
                    self.c.apps.len(),
                    self.c
                        .apps
                        .iter()
                        .filter(|a| a.preference.mode == PreferenceMode::HighPerformance)
                        .count(),
                    self.c
                        .apps
                        .iter()
                        .filter(|a| a.preference.mode == PreferenceMode::PowerSaving)
                        .count(),
                    self.c
                        .apps
                        .iter()
                        .filter(|a| matches!(a.preference.mode, PreferenceMode::Specific(_)))
                        .count(),
                ];
                ui.columns(4, |columns| {
                    for (i, col) in columns.iter_mut().enumerate() {
                        egui::Frame::group(col.style()).show(col, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.label(text(
                                zh,
                                ["全部软件", "高性能", "节能", "指定硬件"][i],
                                [
                                    "All apps",
                                    "High performance",
                                    "Power saving",
                                    "Specific GPU",
                                ][i],
                            ));
                            ui.label(RichText::new(counts[i].to_string()).size(24.0).monospace());
                        });
                    }
                });
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    let search = ui.add_sized(
                        [300.0, 28.0],
                        egui::TextEdit::singleline(&mut self.c.search)
                            .id_salt("search")
                            .hint_text(text(
                                zh,
                                "搜索应用、发布者、路径 · Ctrl+F",
                                "Search apps, publisher, path · Ctrl+F",
                            )),
                    );
                    if self.search_focus {
                        search.request_focus();
                        self.search_focus = false;
                        self.table_focus = false;
                    }
                    if search.has_focus() {
                        self.table_focus = false;
                        if ui.input_mut(|i| {
                            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)
                        }) {
                            search.surrender_focus();
                            self.table_focus = true;
                            self.scroll_to = self.c.navigate(1, false);
                        }
                    }
                    if search.changed() && self.last_search_text != self.c.search {
                        self.c.refilter();
                        self.last_search_text = self.c.search.clone();
                    }
                    for (filter, ch, en) in [
                        (Filter::All, "全部", "All"),
                        (Filter::Assigned, "已指定", "Assigned"),
                        (Filter::Unassigned, "未指定", "Unassigned"),
                    ] {
                        if ui
                            .selectable_label(self.c.filter == filter, text(zh, ch, en))
                            .clicked()
                        {
                            self.c.filter = filter;
                            self.c.refilter()
                        }
                    }
                    ui.label(format!("{} / {}", self.c.visible.len(), self.c.apps.len()));
                });
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            !self.c.busy && !self.c.closing,
                            egui::Button::new(text(zh, "刷新 · F5", "Refresh · F5")),
                        )
                        .clicked()
                    {
                        self.start_scan(ctx)
                    }
                    if self.c.busy && ui.button(text(zh, "取消扫描", "Cancel scan")).clicked() {
                        self.c.cancelled = true;
                        if let Some(job) = &self.job {
                            job.cancel.cancel()
                        }
                        self.progress = text(
                            zh,
                            "正在取消；等待系统调用返回…",
                            "Cancelling; waiting for synchronous OS calls…",
                        );
                    }
                    if ui
                        .add_enabled(
                            !self.c.busy
                                && !self.c.closing
                                && self.c.mode != Mode::Preview
                                && !self.options.readonly_output,
                            egui::Button::new(text(zh, "添加便携目录", "Add portable folder")),
                        )
                        .on_hover_text(text(
                            zh,
                            "仅当前运行保留。演示模式不会扫描真实目录。",
                            "Retained for this run. Mock mode never scans real directories.",
                        ))
                        .clicked()
                    {
                        match gpuroute::windows::system::pick_folder() {
                            Ok(Some(folder)) => {
                                if !self.c.folders.contains(&folder) {
                                    self.c.folders.push(folder)
                                }
                                self.start_scan(ctx)
                            }
                            Ok(None) => {}
                            Err(e) => self.c.error = Some(e),
                        }
                    }
                    if ui
                        .add_enabled(
                            !self.options.readonly_output && !self.c.closing,
                            egui::Button::new(text(
                                zh,
                                "系统图形设置",
                                "Windows graphics settings",
                            )),
                        )
                        .clicked()
                    {
                        if let Err(e) = gpuroute::windows::system::open_graphics_settings() {
                            self.c.error = Some(e)
                        }
                    }
                    let missing = self
                        .c
                        .apps
                        .iter()
                        .filter(|a| matches!(&a.source,AppSource::Other(s)if s=="已失效"))
                        .count();
                    if missing > 0
                        && ui
                            .add_enabled(
                                writable,
                                egui::Button::new(format!(
                                    "{} ({missing})",
                                    text(zh, "清理失效记录", "Clean missing records")
                                )),
                            )
                            .clicked()
                    {
                        self.confirm_cleanup = true
                    }
                    if !self.c.selected.is_empty() {
                        ui.label(format!(
                            "{} {}",
                            self.c.selected.len(),
                            text(zh, "已选择", "selected")
                        ));
                        for (mode, ch, en) in [
                            (PreferenceMode::HighPerformance, "高性能", "High"),
                            (PreferenceMode::PowerSaving, "节能", "Power"),
                            (PreferenceMode::Default, "重置 GPU", "Reset GPU"),
                        ] {
                            if ui
                                .add_enabled(writable, egui::Button::new(text(zh, ch, en)))
                                .clicked()
                            {
                                let keys: Vec<_> = self.c.selected.iter().cloned().collect();
                                for key in keys {
                                    self.c.assign(&key, mode.clone())
                                }
                            }
                        }
                        if ui
                            .add_enabled(
                                writable,
                                egui::Button::new(text(zh, "删除完整记录", "Delete full records")),
                            )
                            .clicked()
                        {
                            self.confirm_delete = Some(self.c.selected.iter().cloned().collect())
                        }
                    }
                });
            }
            ui.add_space(6.0);
        });
    }
    fn table(&mut self, ui: &mut egui::Ui) {
        let zh = self.zh();
        let row_height = self.c.settings.font_size as f32 + 20.0;
        let width = ui.available_width();
        let app_w = (width * 0.27).clamp(160.0, 300.0);
        let pref_w = (width * 0.25).clamp(150.0, 260.0);
        let source_w = (width * 0.13).clamp(75.0, 125.0);
        let size_w = (width * 0.08).clamp(45.0, 85.0);
        let columns = [
            0.0,
            30.0,
            30.0 + app_w,
            30.0 + app_w + pref_w,
            30.0 + app_w + pref_w + source_w,
            30.0 + app_w + pref_w + source_w + size_w,
            width,
        ];
        ui.horizontal(|ui| {
            for (label, w) in [
                (text(zh, "应用名称", "Application"), app_w),
                (text(zh, "GPU 偏好", "GPU preference"), pref_w),
                (text(zh, "来源 / 状态", "Source / status"), source_w),
                (text(zh, "大小", "Size"), size_w),
                (
                    text(zh, "完整路径", "Full path"),
                    (width - columns[5]).max(80.0),
                ),
            ] {
                ui.add_sized(
                    [w - 8.0, 22.0],
                    egui::Label::new(RichText::new(label).strong()).truncate(),
                );
            }
        });
        ui.separator();
        let options = self.c.options();
        let mut actions = Vec::new();
        let mut deletes = Vec::new();
        let mut native_action = None;
        let mut scroll = egui::ScrollArea::vertical().auto_shrink([false, false]);
        if let Some(row) = self.scroll_to.take() {
            scroll = scroll
                .vertical_scroll_offset(row as f32 * (row_height + ui.spacing().item_spacing.y));
        }
        scroll.show_rows(ui, row_height, self.c.visible.len(), |ui, range| {
            for row in range {
                let index = self.c.visible[row];
                let app = &self.c.apps[index];
                let key = app.target.identity();
                let path = app.target.storage_name().to_owned();
                let selected = self.c.selected.contains(&key);
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), row_height),
                    egui::Sense::hover(),
                );
                if selected {
                    ui.painter()
                        .rect_filled(rect, 3.0, ui.visuals().selection.bg_fill);
                } else if row % 2 == 0 {
                    ui.painter()
                        .rect_filled(rect, 0.0, ui.visuals().faint_bg_color);
                }
                let cell = |i: usize| {
                    egui::Rect::from_min_max(
                        egui::pos2(rect.left() + columns[i] + 4.0, rect.top() + 3.0),
                        egui::pos2(
                            (rect.left() + columns[i + 1] - 4.0)
                                .max(rect.left() + columns[i] + 5.0),
                            rect.bottom() - 3.0,
                        ),
                    )
                };
                if let AppTarget::FilePath(path) = &app.target {
                    if let Some(texture) = self.icons.get(path) {
                        ui.put(cell(0), egui::Image::new((texture, egui::vec2(22.0, 22.0))));
                    } else {
                        ui.put(cell(0), egui::Label::new("□"));
                    }
                }
                let response = ui
                    .put(
                        cell(1),
                        egui::Button::new(&app.name)
                            .selected(selected)
                            .frame(false)
                            .truncate(),
                    )
                    .on_hover_text(format!(
                        "{}\n{} {}\n{:?}\n{}\n{}",
                        app.name, app.publisher, app.version, app.source, path, app.preference.raw
                    ));
                let old = app.preference.mode.clone();
                let label = self.c.mode_label(&old, zh);
                let running = app.is_running;
                let source = source_label(&app.source, zh);
                let size = app.size_mb;
                let target = app.target.clone();
                let mut mode = old.clone();
                ui.scope_builder(egui::UiBuilder::new().max_rect(cell(2)), |ui| {
                    ui.set_clip_rect(cell(2));
                    ui.add_enabled_ui(
                        self.c.mode.writable() && !self.c.busy && !self.c.closing,
                        |ui| {
                            egui::ComboBox::from_id_salt((&key, "gpu"))
                                .width(cell(2).width() - 8.0)
                                .selected_text(label)
                                .show_ui(ui, |ui| {
                                    if let PreferenceMode::Specific(id) = &old {
                                        if !self
                                            .c
                                            .gpus
                                            .iter()
                                            .any(|g| g.adapter_id.eq_ignore_ascii_case(id))
                                        {
                                            ui.add_enabled(
                                                false,
                                                egui::Label::new(format!(
                                                    "{}: {id}",
                                                    text(zh, "不可用显卡", "Unavailable GPU")
                                                )),
                                            );
                                        }
                                    }
                                    for (_, option) in &options {
                                        ui.selectable_value(
                                            &mut mode,
                                            option.clone(),
                                            self.c.mode_label(option, zh),
                                        );
                                    }
                                });
                        },
                    );
                });
                if mode != old {
                    actions.push((key.clone(), mode));
                }
                ui.put(
                    cell(3),
                    egui::Label::new(if running {
                        text(zh, "● 运行中", "● Running")
                    } else {
                        source
                    })
                    .truncate(),
                );
                ui.put(
                    cell(4),
                    egui::Label::new(if size >= 1024.0 {
                        format!("{:.1} GiB", size / 1024.0)
                    } else if size > 0.0 {
                        format!("{size:.0} MiB")
                    } else {
                        "—".into()
                    })
                    .truncate(),
                );
                ui.put(
                    cell(5),
                    egui::Label::new(RichText::new(&path).monospace()).truncate(),
                )
                .on_hover_text(&path);
                if response.clicked() {
                    self.table_focus = true;
                    let modifiers = ui.input(|i| i.modifiers);
                    self.c.select(row, modifiers.ctrl, modifiers.shift)
                }
                if response.secondary_clicked() && !selected {
                    self.table_focus = true;
                    self.c.select(row, false, false)
                }
                response.context_menu(|ui| {
                    if ui
                        .button(text(zh, "复制完整路径", "Copy full path"))
                        .clicked()
                    {
                        ui.ctx().copy_text(path.clone());
                        ui.close_menu()
                    }
                    let real = !self.options.readonly_output && self.c.mode != Mode::Preview;
                    let existing = match &target {
                        AppTarget::FilePath(p) => Path::new(p).is_file(),
                        AppTarget::ApplicationId(_) => true,
                    };
                    if ui
                        .add_enabled(
                            real && existing && !self.c.busy,
                            egui::Button::new(text(zh, "启动程序", "Launch application")),
                        )
                        .clicked()
                    {
                        native_action = Some((target.clone(), true));
                        ui.close_menu()
                    }
                    if ui
                        .add_enabled(
                            real && existing
                                && matches!(target, AppTarget::FilePath(_))
                                && !self.c.busy,
                            egui::Button::new(text(zh, "打开所在位置", "Open location")),
                        )
                        .clicked()
                    {
                        native_action = Some((target.clone(), false));
                        ui.close_menu()
                    }
                    ui.separator();
                    for (_, option) in &options {
                        if ui
                            .add_enabled(
                                self.c.mode.writable()
                                    && !self.c.busy
                                    && !self.options.readonly_output,
                                egui::Button::new(self.c.mode_label(option, zh)),
                            )
                            .clicked()
                        {
                            for selected in &self.c.selected {
                                actions.push((selected.clone(), option.clone()));
                            }
                            ui.close_menu()
                        }
                    }
                    if ui
                        .add_enabled(
                            self.c.mode.writable() && !self.c.busy && !self.options.readonly_output,
                            egui::Button::new(text(
                                zh,
                                "删除完整记录（含附加标志）",
                                "Delete full record (including extra flags)",
                            )),
                        )
                        .clicked()
                    {
                        deletes.extend(self.c.selected.iter().cloned());
                        ui.close_menu()
                    }
                });
            }
        });
        for (key, mode) in actions {
            self.c.assign(&key, mode)
        }
        if !deletes.is_empty() {
            self.confirm_delete = Some(deletes)
        }
        if let Some((target, launch)) = native_action {
            let result = if launch {
                gpuroute::windows::system::launch(&target)
            } else {
                gpuroute::windows::system::open_location(&target)
            };
            if let Err(e) = result {
                self.c.error = Some(e)
            }
        }
        if self.first_list_ms.is_none() && !self.c.apps.is_empty() {
            self.first_list_ms = Some(self.started.elapsed().as_secs_f64() * 1000.0);
            self.first_list_from_ready_ms =
                self.ready_at.map(|t| t.elapsed().as_secs_f64() * 1000.0);
        }
        if self.search_at.is_some() {
            self.search_to_next_ui_ms = self
                .search_at
                .take()
                .map(|t| t.elapsed().as_secs_f64() * 1000.0);
        }
    }
    fn settings(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let zh = self.zh();
        let mut candidate = ctx
            .data(|d| d.get_temp::<AppSettings>(egui::Id::new("settings-draft")))
            .unwrap_or_else(|| self.c.settings.clone());
        ui.heading(text(zh, "语言与外观", "Language & appearance"));
        ui.label(text(
            zh,
            "保存成功后应用；字体、渲染设置重启生效。",
            "Applied after successful save. Font and renderer changes require restart.",
        ));
        egui::Grid::new("settings-grid")
            .num_columns(2)
            .spacing([30.0, 14.0])
            .show(ui, |ui| {
                ui.label(text(zh, "界面语言", "Language"));
                choice(
                    ui,
                    "language",
                    &mut candidate.language,
                    &[
                        ("system", "跟随系统 / System"),
                        ("zh_CN", "简体中文"),
                        ("en_US", "English"),
                    ],
                );
                ui.end_row();
                ui.label(text(zh, "主题", "Theme"));
                choice(
                    ui,
                    "theme",
                    &mut candidate.theme,
                    &[
                        ("system", "跟随系统 / System"),
                        ("light", "浅色 / Light"),
                        ("dark", "深色 / Dark"),
                    ],
                );
                ui.end_row();
                ui.label(text(zh, "界面缩放", "UI scale"));
                ui.add(egui::Slider::new(&mut candidate.ui_scale, 80..=150).suffix("%"));
                ui.end_row();
                ui.label(text(zh, "字体大小", "Font size"));
                ui.add(egui::Slider::new(&mut candidate.font_size, 11..=20).suffix(" px"));
                ui.end_row();
                ui.label(text(zh, "已安装字体", "Installed fonts"));
                if self.fonts.is_none()
                    && ui
                        .button(text(zh, "读取字体列表", "Load font list"))
                        .clicked()
                {
                    self.fonts = Some(font::installed_fonts())
                } else if let Some(fonts) = &self.fonts {
                    ui.label(format!(
                        "{} {}",
                        fonts.len(),
                        text(zh, "字体家族", "families")
                    ));
                }
                ui.end_row();
                for (id, label, value, mono) in [
                    (
                        "ui-font",
                        text(zh, "界面字体（重启生效）", "UI font (restart)"),
                        &mut candidate.ui_font,
                        false,
                    ),
                    (
                        "mono-font",
                        text(zh, "等宽字体（重启生效）", "Mono font (restart)"),
                        &mut candidate.mono_font,
                        true,
                    ),
                ] {
                    ui.label(label);
                    egui::ComboBox::from_id_salt(id)
                        .selected_text(value.clone())
                        .width(300.0)
                        .show_ui(ui, |ui| {
                            if let Some(fonts) = &self.fonts {
                                for font in fonts.iter().filter(|f| !mono || f.mono) {
                                    ui.selectable_value(value, font.family.clone(), &font.family);
                                }
                            } else {
                                ui.label(text(
                                    zh,
                                    "请先读取真实字体列表",
                                    "Load the actual installed font list first",
                                ));
                            }
                        });
                    ui.end_row();
                }
                ui.label(text(zh, "控件动画", "Control animations"));
                choice(
                    ui,
                    "animation",
                    &mut candidate.ui_animation,
                    &[
                        ("system", "跟随系统 / System"),
                        ("on", "开 / On"),
                        ("off", "关 / Off"),
                    ],
                );
                ui.end_row();
                ui.label(text(
                    zh,
                    "硬件加速（重启生效）",
                    "Hardware acceleration (restart)",
                ));
                ui.checkbox(
                    &mut candidate.hardware_accel,
                    text(
                        zh,
                        "关闭时真正使用 CPU / WARP",
                        "Off genuinely selects CPU / WARP",
                    ),
                );
                ui.end_row();
                ui.label(text(
                    zh,
                    "自身渲染 GPU（重启生效）",
                    "Own rendering GPU (restart)",
                ));
                egui::ComboBox::from_id_salt("renderer")
                    .selected_text(&candidate.render_gpu)
                    .width(300.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut candidate.render_gpu,
                            "auto".into(),
                            text(zh, "自动", "Auto"),
                        );
                        for gpu in &self.c.gpus {
                            if is_full_adapter_id(&gpu.adapter_id) {
                                ui.selectable_value(
                                    &mut candidate.render_gpu,
                                    gpu.adapter_id.clone(),
                                    &gpu.name,
                                );
                            }
                        }
                        if candidate.render_gpu != "auto"
                            && !self
                                .c
                                .gpus
                                .iter()
                                .any(|g| g.adapter_id == candidate.render_gpu)
                        {
                            ui.colored_label(
                                Color32::LIGHT_RED,
                                text(
                                    zh,
                                    "所选 GPU 不可用或尚未扫描；不会静默切换",
                                    "Selected GPU unavailable/not scanned; no silent fallback",
                                ),
                            );
                        }
                    });
                ui.end_row();
            });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui.button(text(zh, "保存并应用", "Save & apply")).clicked() {
                self.persist_settings(candidate.clone(), ctx);
                candidate = self.c.settings.clone();
            }
            if ui
                .button(text(zh, "恢复外观默认值", "Reset appearance defaults"))
                .clicked()
            {
                let defaults = AppSettings::default();
                candidate.language = defaults.language;
                candidate.theme = defaults.theme;
                candidate.ui_scale = defaults.ui_scale;
                candidate.font_size = defaults.font_size;
                candidate.ui_font = defaults.ui_font;
                candidate.mono_font = defaults.mono_font;
                candidate.ui_animation = defaults.ui_animation;
                self.persist_settings(candidate.clone(), ctx);
                candidate = self.c.settings.clone();
            }
        });
        // Immediate-mode edits must survive until explicit Save without becoming runtime state.
        // Store the editable tree in egui temp data; applied settings only change transactionally.
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("settings-draft"), candidate));
        if self.restart_required {
            ui.colored_label(
                Color32::from_rgb(210, 160, 50),
                text(
                    zh,
                    "已保存：字体或渲染器更改需要重启。",
                    "Saved: font or renderer changes require restart.",
                ),
            );
        }
        ui.separator();
        ui.label(format!("D3D12 · {} / {}", self.adapter, self.device_type));
        ui.label(&self.font_diagnostic);
        egui::CollapsingHeader::new(text(zh, "检测到的显卡", "Detected graphics adapters")).show(
            ui,
            |ui| {
                for gpu in &self.c.gpus {
                    ui.label(format!("{} · {} · {} MiB", gpu.name, gpu.role, gpu.vram_mb))
                        .on_hover_text(format!(
                            "{}\n{}\n{}",
                            gpu.adapter_id, gpu.driver_version, gpu.pnp_device_id
                        ));
                }
            },
        );
        if let Some(config) = &self.c.config {
            ui.label(format!(
                "{}: {}",
                text(zh, "配置文件", "Configuration"),
                config.path().display()
            ));
            for diagnostic in config.diagnostics() {
                ui.colored_label(Color32::from_rgb(210, 160, 50), diagnostic);
            }
            if let Some(path) = config.backup_path() {
                ui.label(format!(
                    "{}: {}",
                    text(zh, "恢复备份", "Recovery backup"),
                    path.display()
                ));
            }
        } else {
            ui.label(text(
                zh,
                "自动冒烟：配置只保存在内存中",
                "Automated smoke: configuration lives only in memory",
            ));
        }
        ui.label(text(zh,"额外目录仅当前运行保留。系统调用无法强行中断；关闭时等待安全结束。","Extra folders last this run. Synchronous OS calls cannot be forcibly interrupted; close waits safely."));
        for folder in &self.c.folders {
            ui.monospace(folder.display().to_string());
        }
    }
    fn persist_settings(&mut self, candidate: AppSettings, ctx: &egui::Context) {
        let old = &self.c.settings;
        let restart = old.ui_font != candidate.ui_font
            || old.mono_font != candidate.mono_font
            || old.hardware_accel != candidate.hardware_accel
            || old.render_gpu != candidate.render_gpu;
        if self.c.save_settings(candidate) {
            self.restart_required |= restart;
            self.apply_settings(ctx)
        }
        ctx.data_mut(|d| d.remove::<AppSettings>(egui::Id::new("settings-draft")));
    }
    fn dialogs(&mut self, ctx: &egui::Context) {
        let zh = self.zh();
        if self.confirm_cleanup {
            egui::Window::new(text(zh,"确认清理失效记录","Confirm missing-record cleanup"))
                .collapsible(false).resizable(false).show(ctx,|ui| {
                    ui.label(text(zh,"仅删除目前仍确认失效的偏好记录（含附加标志），不会删除程序文件。失败项目保留。","Delete only preference records still confirmed missing, including extra flags. Never deletes program files. Failed records remain."));
                    ui.horizontal(|ui| {
                        if ui.button(text(zh,"确认清理","Confirm cleanup")).clicked() {
                            self.c.cleanup(gpuroute::scanner::classify_target);
                            self.confirm_cleanup=false;
                        }
                        if ui.button(text(zh,"取消","Cancel")).clicked() {
                            self.confirm_cleanup=false;
                        }
                    });
                });
        }
        if let Some(keys) = self.confirm_delete.clone() {
            egui::Window::new(text(
                zh,
                "确认删除完整偏好记录",
                "Confirm full preference deletion",
            ))
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.label(format!(
                    "{}: {}",
                    text(
                        zh,
                        "删除完整记录及所有附加标志，不删除文件",
                        "Delete full records and all extra flags, never files"
                    ),
                    keys.len()
                ));
                ui.horizontal(|ui| {
                    if ui.button(text(zh, "确认删除", "Confirm delete")).clicked() {
                        for key in &keys {
                            self.c.delete(key)
                        }
                        self.confirm_delete = None
                    }
                    if ui.button(text(zh, "取消", "Cancel")).clicked() {
                        self.confirm_delete = None
                    }
                });
            });
        }
    }
    fn smoke(&mut self, ctx: &egui::Context) {
        if self.options.output.is_none() {
            return;
        }
        if self.started.elapsed()
            > Duration::from_secs(30) + Duration::from_millis(self.options.hold_ms.unwrap_or(0))
        {
            self.c.error = Some("Smoke deadline exceeded".into());
            self.write_metrics();
            self.request_close();
            return;
        }
        if self.c.busy {
            return;
        }
        if self.options.readonly_output && self.smoke_stage == 0 {
            self.smoke_passed = self.c.error.is_none();
            self.smoke_stage = 2;
            self.settings_page = self.options.screenshot_settings;
            ctx.request_repaint();
        }
        match self.smoke_stage {
            0 if !self.options.readonly_output && !self.c.apps.is_empty() => {
                let start = Instant::now();
                self.search_at = Some(start);
                self.c.search = "设计工具".into();
                self.c.refilter();
                self.smoke_search_ms = start.elapsed().as_secs_f64() * 1000.0;
                self.smoke_passed = self.c.visible.len() == self.options.count / 4;
                self.smoke_stage = 1;
                ctx.request_repaint();
            }
            1 if !self.options.readonly_output => {
                if let Some(&i) = self.c.visible.first() {
                    let key = self.c.apps[i].target.identity();
                    self.c.select(0, false, false);
                    self.c.assign(&key, PreferenceMode::HighPerformance);
                    self.smoke_passed &=
                        self.c.apps[i].preference.mode == PreferenceMode::HighPerformance;
                    self.c.assign(&key, PreferenceMode::Default);
                    self.smoke_passed &= self.c.apps[i].preference.mode == PreferenceMode::Default;
                    self.c.delete(&key);
                    self.c.assign(&key, PreferenceMode::PowerSaving);
                    self.smoke_passed &= self.c.apps[i].preference.extra_flags.is_empty();
                    if let Some(gpu) = self.c.gpus.first() {
                        let specific = PreferenceMode::Specific(gpu.adapter_id.clone());
                        self.c.assign(&key, specific.clone());
                        self.smoke_passed &= self.c.apps[i].preference.mode == specific;
                    }
                    let before = self.c.apps[i].clone();
                    if let Store::Mock { fail, .. } = &mut self.c.service.store {
                        *fail = true;
                    }
                    self.c.assign(&key, PreferenceMode::HighPerformance);
                    self.smoke_passed &= self.c.apps[i] == before;
                    if let Store::Mock { fail, .. } = &mut self.c.service.store {
                        *fail = false;
                    }
                }
                let old = self.c.settings.clone();
                let mut candidate = old.clone();
                candidate.ui_scale = 115;
                self.c.config_failure = true;
                self.persist_settings(candidate, ctx);
                self.smoke_passed &= self.c.settings == old;
                self.c.config_failure = false;
                let mut animated = old.clone();
                animated.ui_animation = "off".into();
                self.persist_settings(animated, ctx);
                self.smoke_passed &= ctx.style().animation_time == 0.0;
                self.persist_settings(old, ctx);
                self.c.error = None;
                self.c.search.clear();
                self.c.refilter();
                self.smoke_stage = 2;
                ctx.request_repaint();
            }
            2 if self.options.readonly_output
                || self.started.elapsed() >= Duration::from_millis(700) =>
            {
                if !self.screenshot_requested {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                    self.screenshot_requested = true;
                }
                if self.screenshot_saved {
                    if self.options.readonly_output {
                        self.write_metrics();
                        self.request_close();
                        return;
                    }
                    let hold = self.options.hold_ms.unwrap_or(0);
                    if self.started.elapsed() >= Duration::from_millis(hold) {
                        self.request_close()
                    } else {
                        ctx.request_repaint_after(
                            Duration::from_millis(hold) - self.started.elapsed(),
                        )
                    }
                }
            }
            _ => ctx.request_repaint_after(Duration::from_secs(2)),
        }
    }
    fn write_metrics(&self) {
        if let Some(directory) = &self.options.output {
            let _ = std::fs::create_dir_all(directory);
            let value = serde_json::json!({
            "version":env!("CARGO_PKG_VERSION"), "mode":format!("{:?}",self.c.mode),
                "scenario":if self.options.readonly_output{"READ_ONLY_CHECK"}else{"MOCK_CONTROLLER"},
                "adapter":self.adapter,"device_type":self.device_type,"rows":self.c.apps.len(),
                "first_ui_cpu_ms":self.first_ui_ms,"first_list_cpu_ms":self.first_list_ms,
                "first_list_from_ready_cpu_ms":self.first_list_from_ready_ms,
                "scan_commit_ms":self.scan_ms,"search_controller_ms":self.smoke_search_ms,
                "search_through_next_ui_cpu_ms":self.search_to_next_ui_ms,
                "scenario_passed":self.smoke_passed,"screenshot_saved":self.screenshot_saved,
                "font":self.font_diagnostic,"frames":self.frames,"error":self.c.error,
            "note":"CPU/controller timings are NOT input-to-present latency. MOCK_CONTROLLER smoke uses isolated memory and never opens production config/preferences. READ_ONLY_CHECK is a separate explicitly requested native read-only scan; it never writes preferences/configuration or launches apps."
            });
            if let Ok(bytes) = serde_json::to_vec_pretty(&value) {
                let _ = std::fs::write(directory.join("smoke.json"), bytes);
            }
        }
    }
}

impl eframe::App for Application {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.frames += 1;
        if self.first_ui_ms.is_none() {
            self.first_ui_ms = Some(self.started.elapsed().as_secs_f64() * 1000.0)
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.exit_ready {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if !self.c.closing {
                self.request_close()
            }
        }
        self.receive(ctx);
        for event in ctx.input(|i| i.events.clone()) {
            if let egui::Event::Screenshot { image, .. } = event {
                if let Some(directory) = &self.options.output {
                    match save_bmp(&directory.join("application.bmp"), &image) {
                        Ok(()) => self.screenshot_saved = true,
                        Err(error) => self.c.error = Some(error.to_string()),
                    }
                    self.write_metrics();
                }
            }
        }
        if self.frames == 1 {
            self.start_scan(ctx)
        }
        if !self.c.closing {
            self.shortcuts(ctx)
        }
        self.header(ctx);
        egui::TopBottomPanel::bottom("footer").show(ctx, |ui| {
            if self.c.closing {
                ui.colored_label(
                    Color32::LIGHT_RED,
                    text(
                        self.zh(),
                        "正在安全关闭，等待工作线程结束…",
                        "Closing safely; waiting for worker joins…",
                    ),
                );
            } else {
                ui.horizontal(|ui| {
                    ui.label(&self.progress);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.small(format!("D3D12 · {} · {}", self.adapter, self.device_type));
                    });
                });
            }
            if let Some(error) = self.c.error.clone() {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(Color32::LIGHT_RED, &error);
                    if ui
                        .small_button(text(self.zh(), "关闭提示", "Dismiss"))
                        .clicked()
                    {
                        self.c.error = None
                    }
                });
            }
            if !self.c.warnings.is_empty() {
                egui::CollapsingHeader::new(format!(
                    "{} ({})",
                    text(
                        self.zh(),
                        "扫描警告 / 清理失败",
                        "Scan warnings / cleanup failures"
                    ),
                    self.c.warnings.len()
                ))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(120.0)
                        .show(ui, |ui| {
                            for warning in &self.c.warnings {
                                ui.label(warning);
                            }
                        });
                });
            }
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_enabled_ui(!self.c.closing && !self.c.busy, |ui| {
                if self.settings_page {
                    egui::ScrollArea::vertical().show(ui, |ui| self.settings(ui, ctx));
                } else {
                    self.table(ui)
                }
            });
        });
        self.dialogs(ctx);
        self.smoke(ctx);
        self.close_lifecycle(ctx);
    }
}

fn choice(ui: &mut egui::Ui, id: &str, value: &mut String, choices: &[(&str, &str)]) {
    egui::ComboBox::from_id_salt(id)
        .selected_text(
            choices
                .iter()
                .find(|(key, _)| *key == value)
                .map(|(_, label)| *label)
                .unwrap_or(value),
        )
        .width(300.0)
        .show_ui(ui, |ui| {
            for (key, label) in choices {
                ui.selectable_value(value, (*key).into(), *label);
            }
        });
}

fn apply_runtime(ctx: &egui::Context, settings: &AppSettings, system_animations: bool) {
    ctx.set_theme(match settings.theme.as_str() {
        "light" => egui::ThemePreference::Light,
        "dark" => egui::ThemePreference::Dark,
        _ => egui::ThemePreference::System,
    });
    ctx.set_zoom_factor(settings.ui_scale as f32 / 100.0);
    let size = settings.font_size as f32;
    let animate = match settings.ui_animation.as_str() {
        "off" => false,
        "on" => true,
        _ => system_animations,
    };
    ctx.all_styles_mut(|s| {
        s.animation_time = if animate { 0.12 } else { 0.0 };
        for (id, font) in &mut s.text_styles {
            font.size = match id {
                egui::TextStyle::Heading => size + 9.0,
                egui::TextStyle::Small => size - 1.0,
                _ => size,
            };
        }
        s.spacing.button_padding = egui::vec2(9.0, 5.0);
    });
}

fn source_label(source: &AppSource, zh: bool) -> String {
    match source {
        AppSource::Registry => text(zh, "已安装", "Installed"),
        AppSource::Shortcut => text(zh, "快捷方式", "Shortcut"),
        AppSource::Steam => "Steam".into(),
        AppSource::Folder => text(zh, "便携目录", "Portable"),
        AppSource::GraphicsPreference => text(zh, "图形偏好", "Graphics"),
        AppSource::Store => text(zh, "商店应用", "Store"),
        AppSource::Other(s) if s == "已失效" => text(zh, "已失效", "Missing"),
        AppSource::Other(s) if s == "不可访问" => text(zh, "不可访问", "Inaccessible"),
        AppSource::Other(s) => s.clone(),
    }
}
fn save_bmp(path: &Path, image: &egui::ColorImage) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?
    }
    let [width, height] = image.size;
    let stride = (width * 3 + 3) & !3;
    let mut bytes = vec![0u8; 54 + stride * height];
    bytes[..2].copy_from_slice(b"BM");
    let size = bytes.len() as u32;
    bytes[2..6].copy_from_slice(&size.to_le_bytes());
    bytes[10..14].copy_from_slice(&54u32.to_le_bytes());
    bytes[14..18].copy_from_slice(&40u32.to_le_bytes());
    bytes[18..22].copy_from_slice(&(width as i32).to_le_bytes());
    bytes[22..26].copy_from_slice(&(height as i32).to_le_bytes());
    bytes[26..28].copy_from_slice(&1u16.to_le_bytes());
    bytes[28..30].copy_from_slice(&24u16.to_le_bytes());
    for y in 0..height {
        for x in 0..width {
            let c = image.pixels[y * width + x];
            let offset = 54 + (height - 1 - y) * stride + x * 3;
            bytes[offset..offset + 3].copy_from_slice(&[c.b(), c.g(), c.r()]);
        }
    }
    std::fs::write(path, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn runtime_theme_fonts_scale_and_animations_really_apply() {
        let ctx = egui::Context::default();
        let mut settings = AppSettings {
            theme: "light".into(),
            font_size: 19,
            ui_scale: 140,
            ui_animation: "off".into(),
            ..Default::default()
        };
        apply_runtime(&ctx, &settings, true);
        let _ = ctx.run(Default::default(), |ctx| {
            assert!(!ctx.style().visuals.dark_mode);
            assert_eq!(ctx.style().animation_time, 0.0);
            assert_eq!(ctx.style().text_styles[&egui::TextStyle::Body].size, 19.0);
        });
        assert!((ctx.zoom_factor() - 1.4).abs() < 0.001);
        settings.theme = "dark".into();
        settings.ui_animation = "system".into();
        apply_runtime(&ctx, &settings, false);
        let _ = ctx.run(Default::default(), |ctx| {
            assert!(ctx.style().visuals.dark_mode);
            assert_eq!(ctx.style().animation_time, 0.0);
        });
        settings.ui_animation = "on".into();
        apply_runtime(&ctx, &settings, false);
        assert!(ctx.style().animation_time > 0.0);
    }
}
