use super::{
    controller::*,
    icons::Icons,
    jobs::{JobCompletion, ScanRequest, UiJob},
    presentation::{self, Icon, Palette, AMBER, CYAN, GREEN, PURPLE},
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

#[derive(Clone)]
struct ContextSnapshot {
    response: egui::Response,
    target: AppTarget,
    selected: Vec<AppIdentity>,
}
#[cfg(test)]
struct RowProbe {
    key: AppIdentity,
    rect: egui::Rect,
    name: egui::Response,
    clip: egui::Rect,
    gpu: egui::Rect,
    inherited: egui::Rect,
    combo: Option<egui::Response>,
    popup_power: Option<egui::Pos2>,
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
    context: Option<ContextSnapshot>,
    modal_gesture: bool,
    renderer_gpus: Option<Vec<GpuAdapter>>,
    #[cfg(test)]
    row_probes: Vec<RowProbe>,
    #[cfg(test)]
    header_probes: Vec<egui::Rect>,
    #[cfg(test)]
    native_intents: Vec<(AppTarget, bool)>,
}
impl Application {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        mut c: Controller,
        options: Options,
        started: Instant,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let defaults = AppSettings::default();
        c.settings.font_size = defaults.font_size;
        c.settings.ui_font = defaults.ui_font;
        c.settings.mono_font = defaults.mono_font;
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
            context: None,
            modal_gesture: false,
            renderer_gpus: None,
            #[cfg(test)]
            row_probes: Vec::new(),
            #[cfg(test)]
            header_probes: Vec::new(),
            #[cfg(test)]
            native_intents: Vec::new(),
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
        if ctx.is_context_menu_open()
            || self.context.is_some()
            || self.confirm_cleanup
            || self.confirm_delete.is_some()
            || self.c.busy
            || ctx.input(|i| {
                i.events.iter().any(|event| {
                    matches!(
                        event,
                        egui::Event::PointerButton {
                            button: egui::PointerButton::Secondary,
                            ..
                        }
                    )
                })
            })
        {
            return;
        }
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
    fn dialog_open(&self) -> bool {
        self.confirm_cleanup || self.confirm_delete.is_some()
    }
    fn background_blocked(&self) -> bool {
        self.modal_gesture || self.context.is_some() || self.dialog_open()
    }
    fn header(&mut self, ctx: &egui::Context) {
        let zh = self.zh();
        let show_search = !self.settings_page && ctx.available_rect().width() >= 440.0;
        let title_height = 48.0;
        let writable = self.c.mode.writable() && !self.c.busy && !self.c.closing;
        let search_enabled = !self.c.busy
            && !self.c.closing
            && self.context.is_none()
            && !self.confirm_cleanup
            && self.confirm_delete.is_none();
        egui::TopBottomPanel::top("titlebar")
            .exact_height(title_height)
            .frame(
                egui::Frame::NONE.fill(Palette::for_theme(!ctx.style().visuals.dark_mode).canvas),
            )
            .show(ctx, |ui| {
                if self.background_blocked() {
                    ui.disable();
                }
                let p = Palette::from_ui(ui);
                let (bar, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), title_height),
                    egui::Sense::hover(),
                );
                let search_w = 330.0_f32.min((bar.width() - 280.0).max(100.0));
                let search_rect = egui::Rect::from_center_size(
                    egui::pos2(bar.center().x, bar.top() + 23.0),
                    egui::vec2(search_w, 28.0),
                );
                Icon::Logo.paint(
                    ui.painter(),
                    egui::Rect::from_min_size(
                        bar.min + egui::vec2(8.0, 14.0),
                        egui::vec2(18.0, 18.0),
                    ),
                    CYAN,
                );
                ui.painter().text(
                    bar.min + egui::vec2(34.0, 23.0),
                    egui::Align2::LEFT_CENTER,
                    "GpuRoute",
                    egui::FontId::proportional(self.c.settings.font_size as f32),
                    p.text,
                );
                for (i, icon, label) in [
                    (0, Icon::Close, text(zh, "关闭", "Close")),
                    (
                        1,
                        Icon::Maximize,
                        text(zh, "最大化 / 还原", "Maximize / restore"),
                    ),
                    (2, Icon::Minimize, text(zh, "最小化", "Minimize")),
                ] {
                    let rect = egui::Rect::from_min_size(
                        egui::pos2(bar.right() - 40.0 - i as f32 * 36.0, bar.top() + 9.0),
                        egui::vec2(32.0, 28.0),
                    );
                    let response = ui.put(rect, egui::Button::new("").frame(false));
                    icon.paint(
                        ui.painter(),
                        rect,
                        if i == 0 && response.hovered() {
                            Color32::LIGHT_RED
                        } else {
                            p.secondary
                        },
                    );
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), &label)
                    });
                    let activate = response.clicked()
                        || (i == 0
                            && response.is_pointer_button_down_on()
                            && ui.input(|i| i.pointer.primary_down()));
                    response.on_hover_text(label);
                    if activate {
                        match i {
                            0 => self.request_close(),
                            1 => ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(
                                !ctx.input(|i| i.viewport().maximized.unwrap_or(false)),
                            )),
                            _ => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
                        }
                    }
                }
                // Drag only title-bar blank regions, never the input or window buttons.
                for (id, left, right) in [
                    (
                        "left",
                        bar.left() + 5.0,
                        if !show_search {
                            bar.right() - 116.0
                        } else {
                            search_rect.left() - 8.0
                        },
                    ),
                    (
                        "right",
                        if !show_search {
                            bar.right()
                        } else {
                            search_rect.right() + 8.0
                        },
                        bar.right() - 116.0,
                    ),
                ] {
                    if right > left {
                        let r = egui::Rect::from_min_max(
                            egui::pos2(left, bar.top()),
                            egui::pos2(right, bar.top() + 46.0),
                        );
                        let response = ui.interact(
                            r,
                            egui::Id::new(("title-drag", id)),
                            egui::Sense::click_and_drag(),
                        );
                        if response.drag_started() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                        }
                        if response.double_clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(
                                !ctx.input(|i| i.viewport().maximized.unwrap_or(false)),
                            ));
                        }
                    }
                }
                if show_search {
                    let search = ui
                        .add_enabled_ui(search_enabled && !self.settings_page, |ui| {
                            ui.put(
                                search_rect,
                                egui::TextEdit::singleline(&mut self.c.search)
                                    .desired_width(f32::INFINITY)
                                    .id_salt("search")
                                    .margin(egui::vec2(28.0, 5.0))
                                    .font(egui::FontId::proportional(
                                        (self.c.settings.font_size as f32 - 1.5).max(10.0),
                                    ))
                                    .hint_text(text(zh, "搜索应用、路径", "Search apps or paths")),
                            )
                        })
                        .inner;
                    Icon::Search.paint(
                        ui.painter(),
                        egui::Rect::from_min_size(
                            search_rect.min + egui::vec2(7.0, 6.0),
                            egui::vec2(16.0, 16.0),
                        ),
                        p.muted,
                    );
                    #[cfg(test)]
                    ctx.data_mut(|d| {
                        d.insert_temp(
                            egui::Id::new("legacy-search"),
                            search.rect.expand2(egui::vec2(28.0, 5.0)),
                        )
                    });
                    if search_enabled && self.search_focus {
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
                    if search_enabled && search.changed() && self.last_search_text != self.c.search
                    {
                        self.c.refilter();
                        self.last_search_text = self.c.search.clone();
                    }
                }
                ui.painter().line_segment(
                    [
                        egui::pos2(bar.left(), bar.bottom() - 1.0),
                        egui::pos2(bar.right(), bar.bottom() - 1.0),
                    ],
                    egui::Stroke::new(1.0_f32, p.border),
                );
            });
        if self.settings_page {
            return;
        }
        egui::TopBottomPanel::top("header")
            .frame(
                egui::Frame::NONE
                    .fill(Palette::for_theme(!ctx.style().visuals.dark_mode).canvas)
                    .inner_margin(egui::Margin::symmetric(16, 12)),
            )
            .show(ctx, |ui| {
                if self.background_blocked() {
                    ui.disable();
                }
                if !self.settings_page {
                    let counts = self.c.display_counts();
                    ui.columns(4, |columns| {
                        for (i, col) in columns.iter_mut().enumerate() {
                            let p = Palette::from_ui(col);
                            let (rect, _) = col.allocate_exact_size(
                                egui::vec2(col.available_width(), 82.0),
                                egui::Sense::hover(),
                            );
                            col.painter().rect_filled(rect, 12.0, p.surface);
                            col.painter().rect_stroke(
                                rect,
                                12.0,
                                egui::Stroke::new(1.0_f32, p.border),
                                egui::StrokeKind::Inside,
                            );
                            col.painter().circle_filled(
                                rect.min + egui::vec2(17.0, 19.0),
                                3.5,
                                [CYAN, AMBER, GREEN, PURPLE][i],
                            );
                            let title = text(
                                zh,
                                ["全部软件", "高性能", "节能", "指定硬件"][i],
                                [
                                    "All apps",
                                    "High performance",
                                    "Power saving",
                                    "Specific GPU",
                                ][i],
                            );
                            let painter = col
                                .painter()
                                .with_clip_rect(col.clip_rect().intersect(rect.shrink(4.0)));
                            painter.text(
                                rect.min + egui::vec2(28.0, 19.0),
                                egui::Align2::LEFT_CENTER,
                                title,
                                egui::FontId::proportional(
                                    (self.c.settings.font_size as f32 - 1.5).max(10.0),
                                ),
                                p.secondary,
                            );
                            painter.text(
                                rect.min + egui::vec2(14.0, 53.0),
                                egui::Align2::LEFT_CENTER,
                                counts[i].to_string(),
                                egui::FontId::monospace(self.c.settings.font_size as f32 + 14.0),
                                p.text,
                            );
                        }
                    });
                    ui.add_space(4.0);
                    self.filter_tools(ui, ctx, search_enabled);
                    let missing = self
                        .c
                        .apps
                        .iter()
                        .filter(|a| matches!(&a.source,AppSource::Other(s)if s=="已失效"))
                        .count();
                    if self.c.busy || missing > 0 {
                        ui.horizontal(|ui| {
                            if self.c.busy && {
                                let cancel = ui
                                    .push_id("cancel-task", |ui| {
                                        ui.button(text(zh, "取消任务", "Cancel task"))
                                    })
                                    .inner;
                                cancel.clicked()
                                    || (self.c.batch.is_some()
                                        && cancel.is_pointer_button_down_on()
                                        && ui.input(|i| i.pointer.primary_down()))
                            } {
                                // The Cancel button disappears when the batch ends. Own
                                // the matching release instead of giving it to its neighbor.
                                self.modal_gesture |= ui.input(|i| i.pointer.any_down());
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
                        });
                    }
                }
                ui.add_space(6.0);
            });
    }
    fn filter_tools(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, search_enabled: bool) {
        let zh = self.zh();
        let (strip, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), egui::Sense::hover());
        let tools_width = 4.0 * 32.0 + 3.0 * 8.0;
        let filter_rect = egui::Rect::from_min_max(
            strip.min + egui::vec2(6.0, 1.0),
            egui::pos2(
                (strip.right() - tools_width - 8.0).max(strip.left() + 6.0),
                strip.top() + 30.0,
            ),
        );
        let mut filters = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("legacy-filters")
                .max_rect(filter_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        filters.set_clip_rect(filters.clip_rect().intersect(filter_rect));
        filters.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
        if !search_enabled {
            filters.disable();
        }
        for (filter, ch, en) in [
            (Filter::All, "全部", "All"),
            (Filter::Assigned, "已指定", "Assigned"),
            (Filter::Unassigned, "未指定", "Unassigned"),
        ] {
            let response =
                presentation::text_button(&mut filters, &text(zh, ch, en), self.c.filter == filter);
            #[cfg(test)]
            self.header_probes.push(response.rect);
            if response.clicked() {
                self.c.filter = filter;
                self.c.refilter();
            }
        }
        for (i, icon, label) in [
            (0, Icon::Refresh, text(zh, "刷新 · F5", "Refresh · F5")),
            (1, Icon::Folder, text(zh, "添加目录", "Add folder")),
            (
                2,
                Icon::External,
                text(zh, "系统显卡设置", "Windows graphics settings"),
            ),
            (3, Icon::Settings, text(zh, "设置", "Settings")),
        ] {
            let rect = egui::Rect::from_min_size(
                egui::pos2(
                    strip.right() - tools_width + i as f32 * 40.0,
                    strip.top() + 1.0,
                ),
                egui::vec2(32.0, 28.0),
            );
            let mut tool = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("legacy-tool", i))
                    .max_rect(rect),
            );
            if self.c.closing
                || (i < 2 && self.c.busy)
                || ((i == 1 || i == 2)
                    && (self.c.mode == Mode::Preview || self.options.readonly_output))
            {
                tool.disable();
            }
            let response = icon.button(&mut tool, &label);
            #[cfg(test)]
            ctx.data_mut(|d| d.insert_temp(egui::Id::new(("legacy-tool", i)), response.rect));
            if response.clicked() {
                match i {
                    0 => self.start_scan(ctx),
                    1 => match gpuroute::windows::system::pick_folder() {
                        Ok(Some(folder)) => {
                            if !self.c.folders.contains(&folder) {
                                self.c.folders.push(folder);
                            }
                            self.start_scan(ctx);
                        }
                        Ok(None) => {}
                        Err(error) => self.c.error = Some(error),
                    },
                    2 => {
                        if let Err(error) = gpuroute::windows::system::open_graphics_settings() {
                            self.c.error = Some(error)
                        }
                    }
                    _ => self.settings_page = true,
                }
            }
        }
    }
    fn table(&mut self, ui: &mut egui::Ui) {
        #[cfg(test)]
        self.row_probes.clear();
        let zh = self.zh();
        let narrow = ui.available_width() < super::layout::NARROW;
        let row_height = self.c.settings.font_size as f32 + 25.0;
        ui.spacing_mut().item_spacing.y = 0.0;
        let palette = Palette::from_ui(ui);
        // Keep a dedicated scrollbar gutter; cell geometry must never extend
        // beneath a scrollbar or the rounded container's inner boundary.
        let width = (ui.available_width() - 14.0).max(1.0);
        let pref_w = if narrow {
            (width * 0.38).clamp(76.0, 180.0)
        } else {
            (width * 0.25).clamp(145.0, 232.0)
        };
        let app_w = if narrow {
            (width - pref_w - 30.0).max(40.0)
        } else {
            (width * 0.28).clamp(130.0, 280.0)
        };
        let columns = [0.0, 30.0, 30.0 + app_w, 30.0 + app_w + pref_w, width];
        let (head, _) = ui.allocate_exact_size(egui::vec2(width, 33.0), egui::Sense::hover());
        ui.painter().rect_filled(head, 0.0, palette.header);
        let mut headers = vec![
            (text(zh, "名称", "Name"), 0.0),
            (text(zh, "显卡设置", "Graphics"), columns[2]),
        ];
        if !narrow {
            headers.push((text(zh, "路径", "Path"), columns[3]));
        }
        for (label, x) in headers {
            ui.painter().text(
                egui::pos2(head.left() + x + 8.0, head.center().y),
                egui::Align2::LEFT_CENTER,
                label,
                egui::FontId::proportional((self.c.settings.font_size as f32 - 2.5).max(9.0)),
                palette.muted,
            );
        }
        let options = self.c.options();
        let mut actions = Vec::new();
        let mut deletes = Vec::new();
        let mut native_action = None;
        let mut scroll = egui::ScrollArea::vertical()
            .max_height(ui.available_height().max(0.0))
            .auto_shrink([false, false])
            .enable_scrolling(!self.background_blocked());
        if let Some(row) = self.scroll_to.take() {
            scroll = scroll
                .vertical_scroll_offset(row as f32 * (row_height + ui.spacing().item_spacing.y));
        }
        #[cfg(test)]
        if let Some(offset) = ui
            .ctx()
            .data(|d| d.get_temp::<f32>(egui::Id::new("test-list-offset")))
        {
            scroll = scroll.vertical_scroll_offset(offset);
        }
        let _scrolled = scroll.show_rows(ui, row_height, self.c.visible.len(), |ui, range| {
            if self.background_blocked() {
                ui.disable();
            }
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
                // Only the allocation above advances the virtual-list parent.
                let mut row_ui =
                    ui.new_child(egui::UiBuilder::new().id_salt(("row", &key)).max_rect(rect));
                let ui = &mut row_ui;
                let hovered = !self.background_blocked()
                    && ui.input(|i| i.pointer.hover_pos().is_some_and(|p| rect.contains(p)))
                    && ui.clip_rect().intersects(rect);
                let hover = ui.ctx().animate_bool_with_time(
                    egui::Id::new(("row-hover", &key)),
                    hovered && !selected,
                    ui.style().animation_time,
                );
                if selected {
                    ui.painter()
                        .rect_filled(rect, 6.0, ui.visuals().selection.bg_fill);
                    ui.painter().rect_filled(
                        egui::Rect::from_min_size(
                            rect.min + egui::vec2(0.0, 8.0),
                            egui::vec2(2.0, rect.height() - 16.0),
                        ),
                        1.0,
                        CYAN,
                    );
                } else {
                    let blend =
                        |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * hover).round() as u8;
                    let bg = Color32::from_rgb(
                        blend(palette.surface.r(), palette.elevated.r()),
                        blend(palette.surface.g(), palette.elevated.g()),
                        blend(palette.surface.b(), palette.elevated.b()),
                    );
                    ui.painter().rect_filled(rect, 6.0, bg);
                }
                ui.painter().line_segment(
                    [rect.left_bottom(), rect.right_bottom()],
                    egui::Stroke::new(0.5_f32, palette.border),
                );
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
                let name_rect = cell(1);
                let path_rect = cell(3);
                if let AppTarget::FilePath(path) = &app.target {
                    if let Some(texture) = self.icons.get(path) {
                        ui.put(cell(0), egui::Image::new((texture, egui::vec2(16.0, 16.0))));
                    } else {
                        Icon::App.paint(ui.painter(), cell(0), palette.secondary);
                    }
                } else {
                    Icon::App.paint(ui.painter(), cell(0), palette.secondary);
                }
                presentation::cell_label(
                    ui,
                    name_rect,
                    egui::Label::new(&app.name)
                        .halign(egui::Align::Min)
                        .sense(egui::Sense::hover())
                        .truncate(),
                );
                let response = ui
                    .interact(
                        cell(1),
                        egui::Id::new(("app-name", &key)),
                        egui::Sense::click(),
                    )
                    .on_hover_text(format!(
                        "{}\n{} {}\n{:?}\n{}\n{}",
                        app.name, app.publisher, app.version, app.source, path, app.preference.raw
                    ));
                #[cfg(test)]
                self.row_probes.push(RowProbe {
                    key: key.clone(),
                    rect,
                    name: response.clone(),
                    clip: ui.clip_rect().intersect(cell(2)),
                    gpu: cell(2),
                    inherited: ui.clip_rect(),
                    combo: None,
                    popup_power: None,
                });
                let old = app.preference.mode.clone();
                let label = self.c.mode_label(&old, zh);
                let target = app.target.clone();
                let mut mode = old.clone();
                let table_clip = ui.clip_rect();
                ui.scope_builder(egui::UiBuilder::new().max_rect(cell(2)), |ui| {
                    ui.set_clip_rect(ui.clip_rect().intersect(cell(2)));
                    let tint = match &old {
                        PreferenceMode::HighPerformance => Some(AMBER),
                        PreferenceMode::PowerSaving => Some(GREEN),
                        PreferenceMode::Specific(_) => Some(PURPLE),
                        _ => None,
                    };
                    if let Some(tint) = tint {
                        let base = palette.elevated;
                        let blend =
                            |a: u8, b: u8| (a as f32 * 0.95 + b as f32 * 0.05).round() as u8;
                        let bg = Color32::from_rgb(
                            blend(base.r(), tint.r()),
                            blend(base.g(), tint.g()),
                            blend(base.b(), tint.b()),
                        );
                        let style = ui.style_mut();
                        for widget in [
                            &mut style.visuals.widgets.inactive,
                            &mut style.visuals.widgets.hovered,
                            &mut style.visuals.widgets.active,
                        ] {
                            widget.bg_fill = bg;
                            widget.weak_bg_fill = bg;
                            widget.bg_stroke = egui::Stroke::new(1.0_f32, palette.border);
                        }
                    }
                    #[cfg(test)]
                    {
                        self.row_probes.last_mut().unwrap().clip = ui.clip_rect();
                    }
                    // egui's proximity hit testing can otherwise pick a clipped
                    // control a few points beyond the viewport. Existing popups
                    // retain their own input. Do not disable controls just
                    // because the mouse is elsewhere during keyboard navigation.
                    let inside = ui.input(|i| {
                        i.events.iter().all(|event| match event {
                            egui::Event::PointerButton { pos, .. } => table_clip.contains(*pos),
                            _ => true,
                        })
                    });
                    ui.add_enabled_ui(
                        inside && self.c.mode.writable() && !self.c.busy && !self.c.closing,
                        |ui| {
                            let _combo = egui::ComboBox::from_id_salt((&key, "gpu"))
                                .width(cell(2).width() - 8.0)
                                .truncate()
                                .selected_text(RichText::new(label).color(match &old {
                                    PreferenceMode::HighPerformance => {
                                        if ui.visuals().dark_mode {
                                            Color32::from_rgb(232, 202, 155)
                                        } else {
                                            Color32::from_rgb(138, 90, 26)
                                        }
                                    }
                                    PreferenceMode::PowerSaving => {
                                        if ui.visuals().dark_mode {
                                            Color32::from_rgb(155, 213, 189)
                                        } else {
                                            Color32::from_rgb(31, 111, 82)
                                        }
                                    }
                                    PreferenceMode::Specific(_) => {
                                        if ui.visuals().dark_mode {
                                            Color32::from_rgb(199, 184, 234)
                                        } else {
                                            Color32::from_rgb(82, 58, 138)
                                        }
                                    }
                                    _ => palette.text,
                                }))
                                .show_ui(ui, |ui| {
                                    if self.background_blocked() || self.c.busy || self.c.closing {
                                        ui.disable();
                                    }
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
                                        let _response = ui.selectable_value(
                                            &mut mode,
                                            option.clone(),
                                            self.c.mode_label(option, zh),
                                        );
                                        #[cfg(test)]
                                        if *option == PreferenceMode::PowerSaving {
                                            let point = _response.rect.center();
                                            if ui.clip_rect().contains(point) {
                                                self.row_probes.last_mut().unwrap().popup_power =
                                                    Some(point);
                                            }
                                        }
                                    }
                                });
                            #[cfg(test)]
                            {
                                self.row_probes.last_mut().unwrap().combo = Some(_combo.response);
                            }
                        },
                    );
                });
                if mode != old {
                    actions.push((key.clone(), mode));
                }
                if !narrow {
                    presentation::cell_label(
                        ui,
                        path_rect,
                        egui::Label::new(
                            RichText::new(&path)
                                .monospace()
                                .small()
                                .color(palette.muted),
                        )
                        .halign(egui::Align::Min)
                        .truncate(),
                    )
                    .on_hover_text(&path);
                }
                if response.clicked() {
                    self.table_focus = true;
                    let modifiers = ui.input(|i| i.modifiers);
                    self.c.select(row, modifiers.ctrl, modifiers.shift)
                }
                if response.secondary_clicked() && !selected {
                    self.table_focus = true;
                    self.c.select(row, false, false)
                }
                if response.secondary_clicked() {
                    let mut response = response;
                    response.id = egui::Id::new("app-context-owner");
                    self.context = Some(ContextSnapshot {
                        response,
                        target,
                        selected: self.c.selected.iter().cloned().collect(),
                    });
                }
            }
        });
        #[cfg(test)]
        ui.ctx().data_mut(|d| {
            d.insert_temp(
                egui::Id::new("table-scroll"),
                (
                    _scrolled.state.offset.y,
                    (_scrolled.content_size.y - _scrolled.inner_rect.height()).max(0.0),
                    _scrolled.inner_rect,
                ),
            )
        });
        // Render from the retained owner, not from whichever virtual row now
        // occupies its old position. Scroll/filter may remove the origin row.
        if let Some(snapshot) = self.context.clone() {
            let target = snapshot.target;
            let path = target.storage_name().to_owned();
            let mut response = snapshot.response;
            // Refresh input flags from this frame while keeping identity/geometry.
            if !response.secondary_clicked() || response.context_menu_opened() {
                response = ui.interact(egui::Rect::NOTHING, response.id, egui::Sense::hover());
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
                            self.c.mode.writable() && !self.c.busy && !self.options.readonly_output,
                            egui::Button::new(self.c.mode_label(option, zh)),
                        )
                        .clicked()
                    {
                        for selected in &snapshot.selected {
                            actions.push((selected.clone(), option.clone()));
                        }
                        ui.close_menu()
                    }
                }
                if ui
                    .add_enabled(
                        self.c.mode.writable() && !self.c.busy && !self.options.readonly_output,
                        egui::Button::new(text(zh, "删除完整记录", "Delete full record")),
                    )
                    .clicked()
                {
                    deletes.extend(snapshot.selected.iter().cloned());
                    ui.close_menu()
                }
            });
            if !response.context_menu_opened() {
                self.context = None;
            }
        }
        if let Some((_, mode)) = actions.first() {
            let keys: Vec<_> = actions.iter().map(|(key, _)| key.clone()).collect();
            self.c.start_batch(&keys, BatchAction::Assign(mode.clone()));
        }
        if !deletes.is_empty() {
            self.confirm_delete = Some(deletes)
        }
        if let Some((target, launch)) = native_action {
            #[cfg(test)]
            self.native_intents.push((target, launch));
            #[cfg(not(test))]
            {
                let result = if launch {
                    gpuroute::windows::system::launch(&target)
                } else {
                    gpuroute::windows::system::open_location(&target)
                };
                if let Err(e) = result {
                    self.c.error = Some(e)
                }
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
    fn settings(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, frame: Option<&eframe::Frame>) {
        let zh = self.zh();
        if self.options.software && self.c.settings.render_gpu != "auto" {
            ui.label(text(zh, "当前仅临时使用 WARP；保存前不会更改所选显卡。", "Temporary WARP session; the saved GPU is unchanged unless you save a new selection."));
        }
        if self.renderer_gpus.is_none() {
            let mut scan = gpuroute::scanner::ScanContext::new(Default::default());
            self.renderer_gpus = Some(match gpuroute::windows::system::enumerate_gpus(&mut scan) {
                Ok(gpus) => gpus,
                Err(error) => {
                    self.c.error = Some(format!("Renderer inventory: {error}"));
                    Vec::new()
                }
            });
        }
        let mut candidate = ctx
            .data(|d| d.get_temp::<AppSettings>(egui::Id::new("settings-edit")))
            .unwrap_or_else(|| self.c.settings.clone());
        ui.add_space(16.0);
        if presentation::text_button(ui, &text(zh, "返回", "Back"), false).clicked() {
            self.settings_page = false;
        }
        ui.add_space(8.0);
        ui.heading(text(zh, "语言与外观", "Language & appearance"));
        ui.add_space(6.0);
        let mut scale_active = false;
        let system = text(zh, "跟随系统", "System");
        let light = text(zh, "浅色", "Light");
        let dark = text(zh, "深色", "Dark");
        presentation::section(ui, |ui| {
            presentation::setting_row(
                ui,
                &text(zh, "界面语言", "Language"),
                &text(zh, "切换显示语言", "Choose the interface language"),
                |ui| {
                    choice(
                        ui,
                        "language",
                        &mut candidate.language,
                        &[
                            ("system", &system),
                            ("zh_CN", "简体中文"),
                            ("en_US", "English"),
                        ],
                    );
                },
            );
            presentation::setting_row(
                ui,
                &text(zh, "主题", "Theme"),
                &text(
                    zh,
                    "深色、浅色或跟随系统",
                    "Dark, light or system appearance",
                ),
                |ui| {
                    choice(
                        ui,
                        "theme",
                        &mut candidate.theme,
                        &[("system", &system), ("light", &light), ("dark", &dark)],
                    );
                },
            );
            presentation::setting_row(
                ui,
                &text(zh, "界面缩放", "UI scale"),
                &text(zh, "范围 80%–150%", "Range 80%–150%"),
                |ui| {
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.spacing_mut().interact_size.y = 18.0;
                        ui.spacing_mut().slider_rail_height = 2.0;
                        ui.spacing_mut().slider_width = (ui.available_width() - 80.0).max(10.0);
                        let slider = ui.add(
                            egui::Slider::new(&mut candidate.ui_scale, 80..=150).show_value(false),
                        );
                        let number =
                            ui.add(egui::DragValue::new(&mut candidate.ui_scale).range(80..=150));
                        ui.label("%");
                        scale_active = slider.dragged() || number.has_focus();
                    });
                },
            );
        });
        ui.add_space(8.0);
        ui.heading(text(zh, "动画", "Animation"));
        presentation::section(ui, |ui| {
            presentation::setting_row(
                ui,
                &text(zh, "界面动画", "Control animations"),
                &text(
                    zh,
                    "菜单、下拉框与提示动画",
                    "Menus, drop-downs and tooltips",
                ),
                |ui| {
                    choice(
                        ui,
                        "animation",
                        &mut candidate.ui_animation,
                        &[
                            ("system", &system),
                            ("on", &text(zh, "开", "On")),
                            ("off", &text(zh, "关", "Off")),
                        ],
                    );
                },
            );
        });
        ui.add_space(8.0);
        ui.heading(text(
            zh,
            "硬件加速与渲染",
            "Hardware acceleration & rendering",
        ));
        presentation::section(ui, |ui| {
            presentation::setting_row(
                ui,
                &text(zh, "硬件加速", "Hardware acceleration"),
                &text(
                    zh,
                    "关闭后使用 CPU/WARP，重启生效",
                    "Off uses CPU/WARP; restart required",
                ),
                |ui| {
                    let _hardware_combo = egui::ComboBox::from_id_salt("hardware-accel")
                        .truncate()
                        .selected_text(text(
                            zh,
                            if candidate.hardware_accel {
                                "开"
                            } else {
                                "关"
                            },
                            if candidate.hardware_accel {
                                "On"
                            } else {
                                "Off"
                            },
                        ))
                        .width(ui.available_width())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut candidate.hardware_accel,
                                true,
                                text(zh, "开", "On"),
                            );
                            ui.selectable_value(
                                &mut candidate.hardware_accel,
                                false,
                                text(zh, "关", "Off"),
                            );
                        });
                    #[cfg(test)]
                    ctx.data_mut(|d| {
                        d.insert_temp(
                            egui::Id::new("settings-control-hardware"),
                            _hardware_combo.response.rect,
                        )
                    });
                },
            );
            presentation::setting_row(
                ui,
                &text(zh, "渲染 GPU", "Rendering GPU"),
                &text(
                    zh,
                    "重启生效；不可用时明确提示，不静默替换",
                    "Restart required; unavailable devices are not silently replaced",
                ),
                |ui| {
                    let _renderer_combo=egui::ComboBox::from_id_salt("renderer")
                     .truncate()
                     .selected_text(if candidate.render_gpu=="auto"{text(zh,"自动","Auto")}else{
                         self.renderer_gpus.iter().flatten()
                             .find(|gpu|gpu.adapter_id.eq_ignore_ascii_case(&candidate.render_gpu))
                             .map(|gpu|gpu.name.clone())
                             .unwrap_or_else(||text(zh,"已保存的显卡","Saved GPU"))
                     })
                      .width(ui.available_width())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut candidate.render_gpu,
                            "auto".into(),
                            text(zh, "自动", "Auto"),
                        );
                        for gpu in specific_gpus(self.renderer_gpus.as_deref().unwrap_or_default()) {
                                ui.selectable_value(
                                    &mut candidate.render_gpu,
                                    gpu.adapter_id.clone(),
                                    &gpu.name,
                                );
                        }
                        if candidate.render_gpu != "auto"
                            && !self
                                .renderer_gpus
                                .iter()
                                .flatten()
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
                    })
                    .response
                     .on_hover_text(text(zh, "重复硬件 ID 只在唯一连接桌面时可选择；不会静默换卡。", "Duplicate hardware IDs require one desktop-attached adapter; never silently selects another GPU."));
                    #[cfg(test)]
                    ctx.data_mut(|d| {
                        d.insert_temp(egui::Id::new("renderer-control"), _renderer_combo.rect)
                    });
                },
            );
        });
        self.autosave_settings(candidate, scale_active, ctx, frame);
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
    }
    fn autosave_settings(
        &mut self,
        candidate: AppSettings,
        editing_scale: bool,
        ctx: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        let edit = egui::Id::new("settings-edit");
        let attempted = egui::Id::new("settings-last-attempt");
        ctx.data_mut(|d| d.insert_temp(edit, candidate.clone()));
        if candidate == self.c.settings {
            ctx.data_mut(|d| {
                d.remove::<AppSettings>(edit);
                d.remove::<AppSettings>(attempted);
            });
            return;
        }
        if editing_scale
            || ctx.data(|d| d.get_temp::<AppSettings>(attempted)).as_ref() == Some(&candidate)
        {
            return;
        }
        ctx.data_mut(|d| d.insert_temp(attempted, candidate.clone()));
        self.persist_settings(candidate, ctx, frame);
        if ctx.data(|d| d.get_temp::<AppSettings>(edit)).as_ref() == Some(&self.c.settings) {
            ctx.data_mut(|d| {
                d.remove::<AppSettings>(edit);
                d.remove::<AppSettings>(attempted);
            });
        }
    }
    fn persist_settings(
        &mut self,
        candidate: AppSettings,
        ctx: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        if candidate.render_gpu != "auto"
            || candidate.render_gpu != self.c.settings.render_gpu
            || candidate.hardware_accel != self.c.settings.hardware_accel
        {
            if let Err(error) = frame
                .ok_or_else(|| "No native window for renderer validation".to_owned())
                .and_then(|window| {
                    crate::platform::renderer::validate_window(
                        window,
                        &candidate.render_gpu,
                        candidate.hardware_accel,
                    )
                })
            {
                self.c.error = Some(format!(
                    "Settings not saved: {error}. Select Auto or an available GPU."
                ));
                return;
            }
        }
        let old = &self.c.settings;
        let restart = old.ui_font != candidate.ui_font
            || old.mono_font != candidate.mono_font
            || old.hardware_accel != candidate.hardware_accel
            || old.render_gpu != candidate.render_gpu;
        if self.c.save_settings(candidate) {
            self.restart_required |= restart;
            self.apply_settings(ctx)
        }
    }
    fn dialogs(&mut self, ctx: &egui::Context) {
        let zh = self.zh();
        if self.confirm_cleanup {
            let modal = egui::Modal::new(egui::Id::new("cleanup-confirmation")).show(ctx,|ui| {
                    ui.heading(text(zh,"确认清理失效记录","Confirm missing-record cleanup"));
                    ui.label(text(zh,"仅删除目前仍确认失效的偏好记录（含附加标志），不会删除程序文件。失败项目保留。","Delete only preference records still confirmed missing, including extra flags. Never deletes program files. Failed records remain."));
                    ui.horizontal(|ui| {
                        if ui.button(text(zh,"取消","Cancel")).clicked() {
                            self.confirm_cleanup=false;
                        }
                        if ui.button(text(zh,"确认清理","Confirm cleanup")).clicked() {
                            self.c.cleanup(gpuroute::scanner::classify_target);
                            self.confirm_cleanup=false;
                        }
                    });
                });
            if modal.should_close() {
                self.confirm_cleanup = false;
            }
        }
        if let Some(keys) = self.confirm_delete.clone() {
            let modal = egui::Modal::new(egui::Id::new("delete-confirmation")).show(ctx, |ui| {
                ui.heading(text(
                    zh,
                    "确认删除完整偏好记录",
                    "Confirm full preference deletion",
                ));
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
                    if ui.button(text(zh, "取消", "Cancel")).clicked() {
                        self.confirm_delete = None
                    }
                    if ui.button(text(zh, "确认删除", "Confirm delete")).clicked() {
                        self.c.start_batch(&keys, BatchAction::Delete);
                        self.confirm_delete = None
                    }
                });
            });
            if modal.should_close() {
                self.confirm_delete = None;
            }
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
                self.persist_settings(candidate, ctx, None);
                self.smoke_passed &= self.c.settings == old;
                self.c.config_failure = false;
                let mut animated = old.clone();
                animated.ui_animation = "off".into();
                self.persist_settings(animated, ctx, None);
                self.smoke_passed &= ctx.style().animation_time == 0.0;
                self.persist_settings(old, ctx, None);
                self.c.error = None;
                self.c.search.clear();
                self.c.refilter();
                self.settings_page = self.options.screenshot_settings;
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
                "scan_warning_count":self.c.warnings.len(),
            "note":"CPU/controller timings are NOT input-to-present latency. MOCK_CONTROLLER smoke uses isolated memory and never opens production config/preferences. READ_ONLY_CHECK is a separate explicitly requested native read-only scan; it never writes preferences/configuration or launches apps."
            });
            if let Ok(bytes) = serde_json::to_vec_pretty(&value) {
                let _ = std::fs::write(directory.join("smoke.json"), bytes);
            }
        }
    }
}

impl eframe::App for Application {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.update_frame(ctx, Some(frame));
    }
}

impl Application {
    fn update_frame(&mut self, ctx: &egui::Context, frame: Option<&eframe::Frame>) {
        self.frames += 1;
        if let Some(window) = frame {
            let (size, maximized) = ctx.input(|i| {
                (
                    i.viewport().outer_rect.map(|r| r.size()),
                    i.viewport().maximized.unwrap_or(false)
                        || i.viewport().fullscreen.unwrap_or(false),
                )
            });
            let signature = (
                size.map(|v| (v.x as i32, v.y as i32)),
                maximized,
                ctx.pixels_per_point().to_bits(),
            );
            let key = egui::Id::new("native-window-shape");
            if ctx.data(|d| d.get_temp::<(Option<(i32, i32)>, bool, u32)>(key)) != Some(signature) {
                if let Err(error) = crate::platform::window::round_window(
                    window,
                    if maximized {
                        0
                    } else {
                        (10.0 * ctx.pixels_per_point()).round() as i32
                    },
                ) {
                    self.c.error = Some(error);
                }
                ctx.data_mut(|d| d.insert_temp(key, signature));
            }
        }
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
        if !self.background_blocked() && super::layout::resize_edges(ctx) {
            self.modal_gesture = true;
        }
        let batch_at_start = self.c.batch.is_some();
        let owned_at_start = self.background_blocked();
        let dialog_at_start = self.dialog_open();
        if owned_at_start && (!dialog_at_start || !self.modal_gesture) {
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
        }
        if self.context.is_some() || self.dialog_open() {
            self.modal_gesture = true;
        }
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
        if !self.c.closing && !owned_at_start {
            self.shortcuts(ctx)
        }
        self.header(ctx);
        if self.c.busy || self.c.closing || self.c.error.is_some() {
            egui::TopBottomPanel::bottom("footer")
                .frame(
                    egui::Frame::NONE
                        .fill(Palette::for_theme(!ctx.style().visuals.dark_mode).status)
                        .inner_margin(egui::Margin::symmetric(14, 6)),
                )
                .show(ctx, |ui| {
                    if self.background_blocked() {
                        ui.disable();
                    }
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
                            if self.c.busy {
                                ui.add(
                                    egui::Label::new(RichText::new(&self.progress).small())
                                        .truncate(),
                                )
                                .on_hover_text(&self.progress);
                            }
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
                });
        }
        // A very small luminance fade, not a moving or cross-clickable old page.
        let page_progress = ctx.animate_bool_with_time(
            egui::Id::new("settings-page-feedback"),
            self.settings_page,
            ctx.style().animation_time,
        );
        let page_opacity = if self.settings_page {
            0.92 + 0.08 * page_progress
        } else {
            1.0 - 0.08 * page_progress
        };
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(Palette::for_theme(!ctx.style().visuals.dark_mode).canvas)
                    .inner_margin(egui::Margin {
                        left: 16,
                        right: 16,
                        top: 0,
                        bottom: 12,
                    }),
            )
            .show(ctx, |ui| {
                ui.set_opacity(page_opacity);
                ui.add_enabled_ui(!self.c.closing && !self.c.busy, |ui| {
                    if self.settings_page {
                        ui.add_enabled_ui(!self.background_blocked(), |ui| {
                            egui::ScrollArea::vertical()
                                .show(ui, |ui| self.settings(ui, ctx, frame));
                        });
                    } else {
                        let p = Palette::from_ui(ui);
                        let _table_frame = egui::Frame::NONE
                            .fill(p.surface)
                            .stroke(egui::Stroke::new(1.0_f32, p.border))
                            .corner_radius(12)
                            .inner_margin(8)
                            .show(ui, |ui| self.table(ui));
                        #[cfg(test)]
                        ctx.data_mut(|d| {
                            d.insert_temp(egui::Id::new("table-frame"), _table_frame.response.rect)
                        });
                    }
                });
            });
        if !dialog_at_start && self.dialog_open() {
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
                m.close_popup();
            });
        }
        if !self.c.closing {
            self.dialogs(ctx);
        }
        if self.context.is_none() && !self.dialog_open() && !ctx.input(|i| i.pointer.any_down()) {
            self.modal_gesture = false;
        }
        if batch_at_start && self.c.batch.is_some() {
            self.c
                .step_batch(if self.c.mode == Mode::Preview { 32 } else { 1 });
            self.progress = if let Some(batch) = &self.c.batch {
                format!(
                    "Batch {}/{} · {} failed",
                    batch.completed, batch.total, batch.failed
                )
            } else if self.c.cancelled {
                text(
                    self.zh(),
                    "已取消；已完成的更改保留",
                    "Cancelled; completed changes retained",
                )
            } else {
                text(self.zh(), "批量操作结束", "Batch finished")
            };
            ctx.request_repaint();
        } else if self.c.batch.is_some() {
            ctx.request_repaint();
        }
        self.smoke(ctx);
        self.close_lifecycle(ctx);
    }
}

fn choice(ui: &mut egui::Ui, id: &str, value: &mut String, choices: &[(&str, &str)]) {
    let _combo = egui::ComboBox::from_id_salt(id)
        .truncate()
        .selected_text(
            choices
                .iter()
                .find(|(key, _)| *key == value)
                .map(|(_, label)| *label)
                .unwrap_or(value),
        )
        .width(ui.available_width())
        .show_ui(ui, |ui| {
            for (key, label) in choices {
                ui.selectable_value(value, (*key).into(), *label);
            }
        });
    #[cfg(test)]
    ui.ctx().data_mut(|d| {
        d.insert_temp(
            egui::Id::new(format!("settings-control-{id}")),
            _combo.response.rect,
        )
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
        presentation::style(s);
        s.wrap_mode = Some(egui::TextWrapMode::Truncate);
        s.animation_time = if animate { 0.10 } else { 0.0 };
        for (id, font) in &mut s.text_styles {
            font.size = match id {
                egui::TextStyle::Heading => size + 4.0,
                egui::TextStyle::Small => size - 2.0,
                _ => size,
            };
        }
        s.spacing.button_padding = egui::vec2(9.0, 5.0);
    });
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
    fn fixture() -> Application {
        let mut c = Controller::new(Mode::Preview, AppSettings::default(), None);
        c.settings.language = "en_US".into();
        c.apps = demo_rows(5000, true);
        // No icon/native IO in raw-input tests.
        for app in &mut c.apps {
            app.target = AppTarget::ApplicationId(app.target.storage_name().to_owned());
        }
        c.refilter();
        Application {
            c,
            options: Options::parse(&[]).unwrap(),
            icons: Icons::inert(),
            job: None,
            terminal: None,
            started: Instant::now(),
            first_ui_ms: None,
            first_list_ms: None,
            scan_ms: None,
            scan_started: None,
            adapter: String::new(),
            device_type: String::new(),
            font_diagnostic: String::new(),
            settings_page: false,
            confirm_cleanup: false,
            confirm_delete: None,
            progress: String::new(),
            search_focus: false,
            table_focus: true,
            scroll_to: None,
            system_zh: false,
            system_animations: false,
            frames: 10,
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
            context: None,
            modal_gesture: false,
            renderer_gpus: Some(vec![]),
            row_probes: vec![],
            header_probes: vec![],
            native_intents: vec![],
        }
    }
    fn frame(
        app: &mut Application,
        ctx: &egui::Context,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(940.0, 600.0),
                )),
                events,
                ..Default::default()
            },
            |ctx| {
                app.shortcuts(ctx);
                egui::CentralPanel::default().show(ctx, |ui| app.table(ui));
            },
        )
    }
    fn click(
        app: &mut Application,
        ctx: &egui::Context,
        pos: egui::Pos2,
        button: egui::PointerButton,
    ) -> egui::FullOutput {
        frame(
            app,
            ctx,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        frame(
            app,
            ctx,
            vec![egui::Event::PointerButton {
                pos,
                button,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        )
    }
    fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }
    fn text_position(output: &egui::FullOutput, text: &str) -> egui::Pos2 {
        output
            .shapes
            .iter()
            .find_map(|s| {
                if let egui::Shape::Text(t) = &s.shape {
                    (t.galley.job.text == text).then_some(t.pos + t.galley.size() * 0.5)
                } else {
                    None
                }
            })
            .unwrap_or_else(|| {
                let labels: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        egui::Shape::Text(t) => Some(t.galley.job.text.as_str()),
                        _ => None,
                    })
                    .collect();
                panic!("Missing menu text {text}: {labels:?}")
            })
    }
    #[test]
    fn raw_context_menu_freezes_assignment_and_copy_owner_across_keyboard_scroll_filter() {
        let ctx = egui::Context::default();
        let mut app = fixture();
        frame(&mut app, &ctx, vec![]);
        let pos = app.row_probes[2].name.rect.center();
        click(&mut app, &ctx, pos, egui::PointerButton::Secondary);
        assert!(ctx.is_context_menu_open());
        let owner = app.context.as_ref().unwrap().clone();
        let selection = app.c.selected.clone();
        let focus = app.c.focused.clone();
        frame(
            &mut app,
            &ctx,
            vec![
                key(egui::Key::A, egui::Modifiers::CTRL),
                key(egui::Key::ArrowDown, egui::Modifiers::NONE),
            ],
        );
        assert_eq!(app.c.selected, selection);
        assert_eq!(app.c.focused, focus);
        // Force virtual origin out of view while the menu is open.
        app.scroll_to = Some(4000);
        app.c.search = "设计工具".into();
        app.c.refilter();
        let output = frame(&mut app, &ctx, vec![]);
        assert_eq!(app.context.as_ref().unwrap().target, owner.target);
        assert_eq!(app.context.as_ref().unwrap().selected, owner.selected);
        let high = text_position(&output, "High performance");
        click(&mut app, &ctx, high, egui::PointerButton::Primary);
        assert!(
            app.c.batch.is_some(),
            "menu={:?} high={high:?} owner={:?}",
            ctx.is_context_menu_open(),
            app.context.as_ref().map(|s| s.target.clone())
        );
        while app.c.batch.is_some() {
            app.c.step_batch(32);
        }
        assert_eq!(
            app.c
                .apps
                .iter()
                .filter(|a| a.preference.mode == PreferenceMode::HighPerformance)
                .count(),
            1001
        ); // 1000 original, one new owner
        assert_eq!(
            app.c
                .apps
                .iter()
                .find(|a| a.target == owner.target)
                .unwrap()
                .preference
                .mode,
            PreferenceMode::HighPerformance
        );
        // Reopen and test the actual clipboard command, never launch a process.
        let ctx = egui::Context::default();
        let mut app = fixture();
        app.c.search.clear();
        app.c.refilter();
        app.scroll_to = Some(0);
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![]);
        let pos = app.row_probes[2].name.rect.center();
        click(&mut app, &ctx, pos, egui::PointerButton::Secondary);
        let path = app
            .context
            .as_ref()
            .unwrap()
            .target
            .storage_name()
            .to_owned();
        let output = frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::A, egui::Modifiers::CTRL)],
        );
        let output = click(
            &mut app,
            &ctx,
            text_position(&output, "Copy full path"),
            egui::PointerButton::Primary,
        );
        assert!(output
            .platform_output
            .commands
            .iter()
            .any(|c| matches!(c,egui::OutputCommand::CopyText(t) if *t==path)));
    }
    #[test]
    fn actual_virtual_rows_have_exact_stride_stable_ids_and_intersected_clip() {
        for font in [11, 20] {
            let ctx = egui::Context::default();
            let mut app = fixture();
            app.c.settings.font_size = font;
            apply_runtime(&ctx, &app.c.settings, false);
            frame(&mut app, &ctx, vec![]);
            let id = app.row_probes[2].name.id;
            let identity = app.row_probes[2].key.clone();
            for offset in [0, 2, 15, 140, 4200] {
                app.scroll_to = Some(offset);
                frame(&mut app, &ctx, vec![]);
                for rows in app.row_probes.windows(2) {
                    assert!(
                        (rows[1].rect.top() - rows[0].rect.top() - (font as f32 + 25.0)).abs()
                            < 0.1
                    );
                }
                for row in &app.row_probes {
                    assert_eq!(row.clip, row.clip.intersect(row.gpu));
                    assert_eq!(row.clip, row.clip.intersect(row.inherited));
                }
            }
            app.c.search = "设计工具".into();
            app.c.refilter();
            app.scroll_to = Some(0);
            frame(&mut app, &ctx, vec![]);
            assert_eq!(
                app.row_probes
                    .iter()
                    .find(|r| r.key == identity)
                    .unwrap()
                    .name
                    .id,
                id
            );
            let boundary = app
                .row_probes
                .iter()
                .find(|r| r.gpu.bottom() > r.clip.bottom())
                .unwrap();
            let pos = egui::pos2(boundary.gpu.center().x, boundary.clip.bottom() + 2.0);
            click(&mut app, &ctx, pos, egui::PointerButton::Primary);
            assert!(
                !ctx.memory(|m| m.any_popup_open()),
                "clipped overscan combo captured outside input: {pos:?}"
            );
        }
    }
    #[test]
    fn raw_menu_launch_and_location_emit_only_frozen_intents_never_external_actions() {
        for (label, launch) in [("Launch application", true), ("Open location", false)] {
            let ctx = egui::Context::default();
            let mut app = fixture();
            app.c.mode = Mode::ReadOnly;
            app.c.apps[0].target = AppTarget::FilePath(
                std::env::current_exe()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned(),
            );
            app.c.refilter();
            frame(&mut app, &ctx, vec![]);
            let pos = app.row_probes[0].name.rect.center();
            click(&mut app, &ctx, pos, egui::PointerButton::Secondary);
            let target = app.context.as_ref().unwrap().target.clone();
            let output = frame(
                &mut app,
                &ctx,
                vec![
                    key(egui::Key::A, egui::Modifiers::CTRL),
                    key(egui::Key::ArrowDown, egui::Modifiers::NONE),
                ],
            );
            app.scroll_to = Some(4000);
            frame(&mut app, &ctx, vec![]);
            click(
                &mut app,
                &ctx,
                text_position(&output, label),
                egui::PointerButton::Primary,
            );
            assert_eq!(app.native_intents, vec![(target, launch)]);
        }
    }
    #[test]
    fn raw_bulk_header_cancel_and_dialog_input_own_the_frozen_batch() {
        fn run(
            app: &mut Application,
            ctx: &egui::Context,
            events: Vec<egui::Event>,
        ) -> egui::FullOutput {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1220.0, 760.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    app.shortcuts(ctx);
                    app.header(ctx);
                    egui::CentralPanel::default().show(ctx, |ui| app.table(ui));
                },
            )
        }
        fn press(app: &mut Application, ctx: &egui::Context, pos: egui::Pos2) -> egui::FullOutput {
            run(
                app,
                ctx,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
            run(
                app,
                ctx,
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            )
        }
        let ctx = egui::Context::default();
        let mut app = fixture();
        app.c.search = "设计工具".into();
        app.c.refilter();
        run(&mut app, &ctx, vec![]);
        run(
            &mut app,
            &ctx,
            vec![key(egui::Key::A, egui::Modifiers::CTRL)],
        );
        assert_eq!(app.c.selected.len(), 1250);
        let filters = app.c.filter_count;
        let row = app.row_probes[0].name.rect.center();
        run(
            &mut app,
            &ctx,
            pointer(row, egui::PointerButton::Secondary, true),
        );
        run(
            &mut app,
            &ctx,
            pointer(row, egui::PointerButton::Secondary, false),
        );
        let output = run(&mut app, &ctx, vec![]);
        let mode_label = app.c.mode_label(&PreferenceMode::HighPerformance, false);
        let menu_option = output
            .shapes
            .iter()
            .rev()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.job.text == mode_label => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap();
        press(&mut app, &ctx, menu_option);
        assert_eq!(app.c.batch.as_ref().unwrap().total, 1250);
        app.c.step_batch(32);
        assert_eq!(app.c.batch.as_ref().unwrap().completed, 32);
        let after_first_chunk = app.c.apps.clone();
        let output = run(&mut app, &ctx, vec![]);
        press(&mut app, &ctx, text_position(&output, "Assigned"));
        assert_eq!(app.c.filter, Filter::All);
        assert_eq!(app.c.filter_count, filters);
        let output = run(&mut app, &ctx, vec![]);
        press(&mut app, &ctx, text_position(&output, "Cancel task"));
        assert!(app.c.cancelled);
        app.c.step_batch(32);
        assert!(!app.c.busy);
        assert_eq!(app.c.filter_count, filters + 1);
        assert_eq!(app.c.apps, after_first_chunk);
        app.confirm_delete = Some(app.c.selected.iter().cloned().collect());
        let frozen = app.confirm_delete.clone();
        let selected = app.c.selected.clone();
        let focus = app.c.focused.clone();
        run(
            &mut app,
            &ctx,
            vec![
                key(egui::Key::A, egui::Modifiers::CTRL),
                key(egui::Key::ArrowDown, egui::Modifiers::NONE),
                key(egui::Key::F5, egui::Modifiers::NONE),
            ],
        );
        assert_eq!(app.confirm_delete, frozen);
        assert_eq!(app.c.selected, selected);
        assert_eq!(app.c.focused, focus);
        assert!(!app.c.busy);
    }
    #[test]
    fn header_filters_remain_reachable_at_minimum_viewport_scale_font_extrema() {
        for scale in [80, 150] {
            for size in [11, 20] {
                let ctx = egui::Context::default();
                let mut app = fixture();
                app.c.settings.ui_scale = scale;
                app.c.settings.font_size = size;
                app.c.settings.language = "en_US".into();
                apply_runtime(&ctx, &app.c.settings, false);
                for _ in 0..2 {
                    app.header_probes.clear();
                    let _ = ctx.run(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(
                                    940.0 / (scale as f32 / 100.0),
                                    600.0 / (scale as f32 / 100.0),
                                ),
                            )),
                            ..Default::default()
                        },
                        |ctx| app.header(ctx),
                    );
                }
                assert_eq!(app.header_probes.len(), 3);
                for rect in &app.header_probes {
                    assert!(
                        rect.left() >= 0.0 && rect.right() <= 940.0 / (scale as f32 / 100.0) + 1.0,
                        "{scale}/{size}: {rect:?}"
                    );
                }
            }
        }
    }
    #[test]
    fn isolated_renderer_settings_refuse_synthetic_or_unvalidated_selection() {
        use gpuroute::settings::ConfigService;
        let ctx = egui::Context::default();
        let mut app = fixture();
        let path = std::env::temp_dir().join("opencode").join(format!(
            "gpuroute-renderer-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        app.c.config = Some(ConfigService::load(&path).unwrap());
        let mut candidate = app.c.settings.clone();
        candidate.render_gpu = "10DE&0002&00000002".into();
        app.persist_settings(candidate, &ctx, None);
        assert_eq!(app.c.settings.render_gpu, "auto");
        assert!(!path.exists());
        let mut candidate = app.c.settings.clone();
        candidate.render_gpu = "10DE&1CB1&11BC10DE".into();
        app.persist_settings(candidate, &ctx, None);
        assert!(
            !path.exists(),
            "an exact ID without a usable surface was saved"
        );
        let mut candidate = app.c.settings.clone();
        candidate.theme = "light".into();
        app.persist_settings(candidate, &ctx, None);
        assert_eq!(app.c.settings.theme, "light");
        assert_eq!(
            ConfigService::load(&path).unwrap().settings().render_gpu,
            "auto"
        );
        std::fs::remove_file(path).unwrap();
    }

    fn production_frame(
        app: &mut Application,
        ctx: &egui::Context,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1220.0, 760.0),
                )),
                events,
                ..Default::default()
            },
            |ctx| app.update_frame(ctx, None),
        )
    }
    fn pointer(pos: egui::Pos2, button: egui::PointerButton, pressed: bool) -> Vec<egui::Event> {
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    }
    fn production_click(
        app: &mut Application,
        ctx: &egui::Context,
        pos: egui::Pos2,
        button: egui::PointerButton,
    ) {
        production_frame(app, ctx, pointer(pos, button, true));
        production_frame(app, ctx, pointer(pos, button, false));
    }
    #[test]
    fn restoration_close_button_cancels_before_last_queued_write() {
        use gpuroute::preferences::PreferenceStore;
        let ctx = egui::Context::default();
        let mut app = fixture();
        app.c.mode = Mode::Live;
        app.options.readonly_output = true;
        production_frame(&mut app, &ctx, vec![]);
        let keys: Vec<_> = app.c.apps[..2]
            .iter()
            .map(|a| a.target.identity())
            .collect();
        app.c
            .start_batch(&keys, BatchAction::Assign(PreferenceMode::PowerSaving));
        production_frame(&mut app, &ctx, vec![]);
        let before = app.c.service.store.enumerate().unwrap();
        assert_eq!(before.len(), 1);
        production_frame(
            &mut app,
            &ctx,
            pointer(egui::pos2(1196.0, 23.0), egui::PointerButton::Primary, true),
        );
        assert!(app.c.closing);
        assert!(app.c.cancelled);
        assert_eq!(app.c.service.store.enumerate().unwrap(), before);
    }

    #[test]
    fn restoration_full_frame_layout_survives_language_theme_scale_extrema() {
        for language in ["zh_CN", "en_US"] {
            for theme in ["dark", "light"] {
                for (scale, font) in [(80, 11), (80, 20), (150, 11), (150, 20)] {
                    let ctx = egui::Context::default();
                    let mut app = fixture();
                    app.c.settings.language = language.into();
                    app.c.settings.theme = theme.into();
                    app.c.settings.ui_scale = scale;
                    app.c.settings.font_size = font;
                    app.apply_settings(&ctx);
                    let size = egui::vec2(940.0, 600.0) / (scale as f32 / 100.0);
                    for _ in 0..2 {
                        app.header_probes.clear();
                        let _ = ctx.run(
                            egui::RawInput {
                                screen_rect: Some(egui::Rect::from_min_size(
                                    egui::Pos2::ZERO,
                                    size,
                                )),
                                ..Default::default()
                            },
                            |ctx| app.update_frame(ctx, None),
                        );
                    }
                    let tools: Vec<_> = (0..4)
                        .map(|i| {
                            ctx.data(|d| {
                                d.get_temp::<egui::Rect>(egui::Id::new(("legacy-tool", i)))
                            })
                            .unwrap()
                        })
                        .collect();
                    for tool in &tools {
                        assert!(tool.right() <= size.x + 1.0);
                        assert!(
                            (tool.top() - tools[0].top()).abs() < 0.1,
                            "tool wrapped off its original strip"
                        );
                    }
                    let last_filter = app.header_probes.last().unwrap();
                    assert!(
                        last_filter.right() < tools[0].left()
                            || last_filter.bottom() <= tools[0].top(),
                        "responsive tools must not overlap filters"
                    );
                    assert_eq!(app.header_probes.len(), 3);
                    for rect in &app.header_probes {
                        assert!(
                            rect.right() <= size.x + 1.0,
                            "{language}/{theme}/{scale}/{font}: {rect:?}"
                        );
                    }
                    assert!(
                        !app.row_probes.is_empty(),
                        "list was crowded out at {language}/{scale}/{font}"
                    );
                    for rows in app.row_probes.windows(2) {
                        assert!(
                            (rows[1].rect.top() - rows[0].rect.top() - (font as f32 + 25.0)).abs()
                                < 0.1
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn subtle_feedback_page_transition_settles_without_idle_repaint_loop() {
        let ctx = egui::Context::default();
        let mut app = fixture();
        app.c.settings.ui_animation = "on".into();
        app.apply_settings(&ctx);
        for (page, base) in [(false, 0.0), (true, 1.0), (false, 2.0)] {
            app.settings_page = page;
            for frame in 0..8 {
                let output = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(800.0, 600.0),
                        )),
                        time: Some(base + frame as f64 * 0.05),
                        ..Default::default()
                    },
                    |ctx| app.update_frame(ctx, None),
                );
                if frame == 7 {
                    assert!(
                        output.viewport_output[&egui::ViewportId::ROOT].repaint_delay
                            > Duration::from_millis(16),
                        "page animation must settle"
                    );
                }
            }
        }
    }

    #[test]
    fn subtle_feedback_filters_are_inset_and_apps_switch_is_removed() {
        let ctx = egui::Context::default();
        let mut app = fixture();
        let run = |app: &mut Application, events| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(800.0, 600.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| app.update_frame(ctx, None),
            )
        };
        run(&mut app, vec![]);
        run(&mut app, vec![]);
        let all = app.header_probes[0];
        assert!(
            all.left() >= 22.0,
            "filter hover must stay inset from the content edge"
        );
        let output = run(&mut app, vec![egui::Event::PointerMoved(all.center())]);
        assert_eq!(
            app.header_probes[0], all,
            "hover must not change hit geometry"
        );
        for shape in &output.shapes {
            if let egui::Shape::Text(t) = &shape.shape {
                assert!(!["Apps only", "仅显示应用"].contains(&t.galley.job.text.as_str()));
            }
        }
        let settings = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::new(("legacy-tool", 3))))
            .unwrap();
        run(
            &mut app,
            pointer(settings.center(), egui::PointerButton::Primary, true),
        );
        run(
            &mut app,
            pointer(settings.center(), egui::PointerButton::Primary, false),
        );
        assert!(
            app.settings_page,
            "settings still opens on one normal click"
        );
    }

    #[test]
    fn compact_window_keeps_single_line_rows_and_back_below_titlebar() {
        for width in [360.0, 504.0, 800.0] {
            let ctx = egui::Context::default();
            let mut app = fixture();
            app.apply_settings(&ctx);
            let run = |app: &mut Application| {
                ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width, 600.0),
                        )),
                        ..Default::default()
                    },
                    |ctx| app.update_frame(ctx, None),
                )
            };
            run(&mut app);
            let output = run(&mut app);
            for row in &app.row_probes {
                assert_eq!(
                    row.rect.height(),
                    app.c.settings.font_size as f32 + 25.0,
                    "row must not grow when narrow"
                );
            }
            for shape in &output.shapes {
                if let egui::Shape::Text(t) = &shape.shape {
                    assert!(
                        t.galley.rows.len() <= 1,
                        "wrapped at {width}: {}",
                        t.galley.job.text
                    );
                }
            }
            app.settings_page = true;
            run(&mut app);
            let output = run(&mut app);
            let back = text_position(&output, "Back");
            assert!(
                back.y >= 64.0,
                "back button overlaps titlebar at {width}: {back:?}"
            );
        }
    }

    #[test]
    fn settings_controls_have_uniform_width_and_alignment() {
        for (width, language) in [(800.0, "zh_CN"), (800.0, "en_US"), (360.0, "en_US")] {
            let ctx = egui::Context::default();
            let mut app = fixture();
            app.c.settings.language = language.into();
            app.settings_page = true;
            let gpu = GpuAdapter {
                name: "A deliberately long saved graphics adapter name for truncation".into(),
                adapter_id: "VEN_1234&DEV_5678".into(),
                vendor: "Test".into(),
                role: "discrete".into(),
                vram_mb: 4096,
                driver_version: String::new(),
                pnp_device_id: String::new(),
            };
            app.c.settings.render_gpu = gpu.adapter_id.clone();
            app.renderer_gpus = Some(vec![gpu]);
            app.c.config_failure = true;
            app.apply_settings(&ctx);
            for _ in 0..3 {
                let _ = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width, 1200.0),
                        )),
                        ..Default::default()
                    },
                    |ctx| app.update_frame(ctx, None),
                );
            }
            let controls = [
                "settings-control-language",
                "settings-control-theme",
                "settings-control-animation",
                "settings-control-hardware",
                "renderer-control",
            ]
            .map(|key| {
                ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::new(key)))
                    .unwrap()
            });
            for rect in controls {
                assert!(
                    (rect.left() - controls[0].left()).abs() < 0.5,
                    "left alignment: {width}/{language}: {controls:?}"
                );
                assert!(
                    (rect.right() - controls[0].right()).abs() < 0.5,
                    "right alignment: {width}/{language}: {controls:?}"
                );
                assert!(
                    (rect.height() - controls[0].height()).abs() < 0.5,
                    "uniform height: {width}/{language}: {controls:?}"
                );
                assert!(
                    rect.left() >= 0.0 && rect.right() <= width,
                    "control escaped window: {rect:?}"
                );
            }
            assert!(
                app.c.error.is_none(),
                "opening settings must not write configuration"
            );
        }
    }

    #[test]
    fn portrait_saved_renderer_name_cannot_expand_narrow_settings() {
        for width in [240.0, 360.0, 504.0] {
            let ctx = egui::Context::default();
            let mut app = fixture();
            let gpu = GpuAdapter {
                name: "A very long saved graphics adapter name that must never expand the settings control".into(),
                adapter_id: "VEN_1234&DEV_5678".into(),
                vendor: "Test".into(),
                role: "discrete".into(),
                vram_mb: 4096,
                driver_version: String::new(),
                pnp_device_id: String::new(),
            };
            app.c.settings.render_gpu = gpu.adapter_id.clone();
            app.renderer_gpus = Some(vec![gpu]);
            app.settings_page = true;
            for _ in 0..3 {
                let _ = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width, 1200.0),
                        )),
                        ..Default::default()
                    },
                    |ctx| app.update_frame(ctx, None),
                );
            }
            let rect = ctx
                .data(|d| d.get_temp::<egui::Rect>(egui::Id::new("renderer-control")))
                .unwrap();
            assert!(
                rect.left() >= 0.0 && rect.right() <= width,
                "{width}: {rect:?}"
            );
            assert!(
                app.c.error.is_none(),
                "initial saved renderer must not trigger a settings write"
            );
        }
    }

    #[test]
    fn portrait_edge_press_starts_native_resize_without_selecting_a_row() {
        let ctx = egui::Context::default();
        let mut app = fixture();
        let before = app.c.selected.clone();
        let run = |app: &mut Application, events| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(504.0, 896.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| app.update_frame(ctx, None),
            )
        };
        run(&mut app, vec![]);
        run(&mut app, vec![]);
        let point = egui::pos2(2.0, 400.0);
        let output = run(
            &mut app,
            vec![
                egui::Event::PointerMoved(point),
                egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        assert!(output.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .contains(&egui::ViewportCommand::BeginResize(
                egui::ResizeDirection::West
            )));
        assert_eq!(app.c.selected, before);
        assert!(app.c.batch.is_none());
    }

    #[test]
    fn portrait_list_frame_contains_scroll_and_filtering_clamps_to_real_content() {
        let ctx = egui::Context::default();
        let mut app = fixture();
        let run = |app: &mut Application| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(504.0, 896.0),
                    )),
                    ..Default::default()
                },
                |ctx| app.update_frame(ctx, None),
            )
        };
        run(&mut app);
        run(&mut app);
        let frame = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::new("table-frame")))
            .unwrap();
        let (_, _, viewport) = ctx
            .data(|d| d.get_temp::<(f32, f32, egui::Rect)>(egui::Id::new("table-scroll")))
            .unwrap();
        assert!(frame.contains_rect(viewport));
        assert!(
            frame.bottom() <= 896.0 - 8.0,
            "container must fit inside content panel"
        );
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("test-list-offset"), 1_000_000.0_f32));
        run(&mut app);
        ctx.data_mut(|d| d.remove::<f32>(egui::Id::new("test-list-offset")));
        run(&mut app);
        run(&mut app);
        let (offset, max, _) = ctx
            .data(|d| d.get_temp::<(f32, f32, egui::Rect)>(egui::Id::new("table-scroll")))
            .unwrap();
        assert!(offset <= max + 0.1);
        for (query, expected) in [("00001", 1), ("no-such-portrait-app", 0)] {
            app.c.search = query.into();
            app.c.refilter();
            assert_eq!(app.c.visible.len(), expected);
            for _ in 0..3 {
                run(&mut app);
            }
            let (offset, max, _) = ctx
                .data(|d| d.get_temp::<(f32, f32, egui::Rect)>(egui::Id::new("table-scroll")))
                .unwrap();
            assert_eq!(max, 0.0);
            assert_eq!(
                offset, 0.0,
                "short/empty list must not retain surplus scrollbar range"
            );
        }
    }

    #[test]
    fn portrait_gpu_controls_stay_inside_their_cell_at_narrow_widths() {
        for width in [240.0, 360.0, 504.0, 940.0] {
            let ctx = egui::Context::default();
            let mut app = fixture();
            for _ in 0..3 {
                let _ = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width, 896.0),
                        )),
                        ..Default::default()
                    },
                    |ctx| app.update_frame(ctx, None),
                );
            }
            for row in &app.row_probes {
                let combo = row.combo.as_ref().unwrap();
                assert!(
                    combo.rect.right() <= row.clip.right() + 0.1,
                    "{width}: {:?} exceeds {:?}",
                    combo.rect,
                    row.clip
                );
            }
        }
    }

    #[test]
    fn portrait_pages_hide_removed_columns_and_manual_font_controls() {
        for settings in [false, true] {
            let ctx = egui::Context::default();
            let mut app = fixture();
            app.settings_page = settings;
            let run = |app: &mut Application| {
                ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(504.0, 896.0),
                        )),
                        ..Default::default()
                    },
                    |ctx| app.update_frame(ctx, None),
                )
            };
            run(&mut app);
            let output = run(&mut app);
            for shape in &output.shapes {
                if let egui::Shape::Text(t) = &shape.shape {
                    assert!(
                        ![
                            "Source",
                            "Size",
                            "Font size",
                            "UI font",
                            "Mono font",
                            "Save & apply",
                            "Reset appearance defaults",
                            "Reset"
                        ]
                        .contains(&t.galley.job.text.as_str()),
                        "obsolete UI: {}",
                        t.galley.job.text
                    );
                }
            }
        }
    }

    #[test]
    fn refinement_stationary_main_view_settles_without_continuous_repaint() {
        for theme in ["dark", "light"] {
            for pointer in [
                egui::pos2(5.0, 5.0),
                egui::pos2(420.0, 330.0),
                egui::pos2(480.0, 740.0),
            ] {
                let ctx = egui::Context::default();
                let mut app = fixture();
                app.c.settings.theme = theme.into();
                app.system_animations = true;
                apply_runtime(&ctx, &app.c.settings, true);
                for frame in 0..120 {
                    let output = ctx.run(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(1220.0, 760.0),
                            )),
                            time: Some(frame as f64 / 30.0),
                            events: if frame == 0 {
                                vec![egui::Event::PointerMoved(pointer)]
                            } else {
                                vec![]
                            },
                            ..Default::default()
                        },
                        |ctx| app.update_frame(ctx, None),
                    );
                    if frame > 100 {
                        let delay = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
                        assert!(
                            delay > Duration::from_millis(16),
                            "{theme} pointer {pointer:?}: {:?}",
                            ctx.repaint_causes()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn refinement_user_pages_have_no_technical_diagnostic_dump() {
        for zh in [false, true] {
            let ctx = egui::Context::default();
            let mut app = fixture();
            app.c.settings.language = if zh { "zh_CN" } else { "en_US" }.into();
            app.c.warnings.push("Hidden scan detail".into());
            app.font_diagnostic = "TECHNICAL FONT INVENTORY".into();
            let run = |app: &mut Application| {
                ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1220.0, 2000.0),
                        )),
                        ..Default::default()
                    },
                    |ctx| app.update_frame(ctx, None),
                )
            };
            run(&mut app);
            for settings in [false, true] {
                app.settings_page = settings;
                run(&mut app);
                let output = run(&mut app);
                if settings {
                    text_position(&output, if zh { "渲染 GPU" } else { "Rendering GPU" });
                }
                for shape in &output.shapes {
                    if let egui::Shape::Text(t) = &shape.shape {
                        for forbidden in [
                            "Scan warnings",
                            "扫描警告",
                            "Detected graphics adapters",
                            "检测到的显卡",
                            "TECHNICAL FONT INVENTORY",
                            "Automated smoke:",
                            "配置文件",
                            "Configuration:",
                            "D3D12",
                        ] {
                            assert!(
                                !t.galley.job.text.contains(forbidden),
                                "unexpected UI detail: {}",
                                t.galley.job.text
                            );
                        }
                    }
                }
            }
            assert_eq!(app.c.warnings, vec!["Hidden scan detail"]);
            app.settings_page = true;
            app.restart_required = true;
            app.c.error = Some("Actual save failure".into());
            run(&mut app);
            let output = run(&mut app);
            text_position(&output, "Actual save failure");
            text_position(
                &output,
                if zh {
                    "已保存：字体或渲染器更改需要重启。"
                } else {
                    "Saved: font or renderer changes require restart."
                },
            );
        }
    }

    #[test]
    fn restoration_footer_omits_idle_mode_and_ready_text() {
        for language in ["zh_CN", "en_US"] {
            let ctx = egui::Context::default();
            let mut app = fixture();
            app.c.settings.language = language.into();
            app.progress = if language == "zh_CN" {
                "就绪 · F5 刷新"
            } else {
                "Ready · F5 refresh"
            }
            .into();
            production_frame(&mut app, &ctx, vec![]);
            let output = production_frame(&mut app, &ctx, vec![]);
            for shape in &output.shapes {
                if let egui::Shape::Text(t) = &shape.shape {
                    let label = &t.galley.job.text;
                    assert!(!label.contains("演示预览") && !label.contains("No real writes"));
                    assert!(!label.contains("就绪") && !label.contains("Ready · F5"));
                }
            }
            app.c.busy = true;
            app.progress = "Task is running".into();
            let output = production_frame(&mut app, &ctx, vec![]);
            text_position(&output, "Task is running");
            app.c.error = Some("Actual error remains visible".into());
            let output = production_frame(&mut app, &ctx, vec![]);
            text_position(&output, "Actual error remains visible");
        }
    }

    #[test]
    fn restoration_selection_has_no_extra_toolbar_or_failure_drawer() {
        let ctx = egui::Context::default();
        let mut app = fixture();
        production_frame(&mut app, &ctx, vec![]);
        production_frame(&mut app, &ctx, vec![]);
        let top = app.row_probes[0].rect.top();
        app.c.selected.insert(app.c.apps[0].target.identity());
        app.c
            .operation_warnings
            .push("synthetic record detail".into());
        app.c.error = Some("Synthetic failure stays visible".into());
        app.c.warnings.push("synthetic scan warning".into());
        production_frame(&mut app, &ctx, vec![]);
        let output = production_frame(&mut app, &ctx, vec![]);
        assert!((app.row_probes[0].rect.top() - top).abs() < 0.1);
        text_position(&output, "Synthetic failure stays visible");
        assert_eq!(app.c.warnings.len(), 1);
        for shape in &output.shapes {
            if let egui::Shape::Text(t) = &shape.shape {
                let label = &t.galley.job.text;
                assert!(!label.contains("Operation failures"));
                assert!(![
                    "1 selected",
                    "High",
                    "Power",
                    "Reset GPU",
                    "Delete full records"
                ]
                .contains(&label.as_str()));
            }
        }
        assert_eq!(app.c.operation_warnings, vec!["synthetic record detail"]);
    }

    #[test]
    fn portrait_settings_autosave_keeps_back_navigation_and_tools_reachable() {
        let ctx = egui::Context::default();
        let mut app = fixture();
        app.settings_page = true;
        app.apply_settings(&ctx);
        production_frame(&mut app, &ctx, vec![]);
        let output = production_frame(&mut app, &ctx, vec![]);
        let back = text_position(&output, "Back");
        text_position(&output, "Language & appearance");
        assert!(
            text_position(&output, "English").x > 700.0,
            "settings controls must stay on the right, clear of descriptions"
        );
        let mut draft = app.c.settings.clone();
        draft.theme = "light".into();
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("settings-edit"), draft));
        production_click(&mut app, &ctx, back, egui::PointerButton::Primary);
        assert!(!app.settings_page);
        assert_eq!(app.c.settings.theme, "light");
        assert!(ctx
            .data(|d| d.get_temp::<AppSettings>(egui::Id::new("settings-edit")))
            .is_none());
        assert!(!app.c.busy);
        production_frame(&mut app, &ctx, vec![]);
        production_frame(&mut app, &ctx, vec![]);
        let gear = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::new(("legacy-tool", 3))))
            .unwrap();
        production_click(&mut app, &ctx, gear.center(), egui::PointerButton::Primary);
        assert!(
            app.settings_page,
            "the original settings tool must remain reachable"
        );
    }

    #[test]
    fn portrait_autosave_failure_keeps_edit_without_retrying_each_frame() {
        let ctx = egui::Context::default();
        let mut app = fixture();
        app.settings_page = true;
        app.c.config_failure = true;
        let mut draft = app.c.settings.clone();
        draft.theme = "light".into();
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("settings-edit"), draft));
        let run = |app: &mut Application, events: Vec<egui::Event>| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1220.0, 2000.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| app.update_frame(ctx, None),
            )
        };
        run(&mut app, vec![]);
        let output = run(&mut app, vec![]);
        text_position(&output, "Animation");
        text_position(&output, "Hardware acceleration & rendering");
        assert!(app.c.error.is_some());
        assert_eq!(app.c.settings.theme, "system");
        assert_eq!(
            ctx.data(|d| d.get_temp::<AppSettings>(egui::Id::new("settings-edit")))
                .unwrap()
                .theme,
            "light"
        );
        app.c.error = None;
        app.c.config_failure = false;
        run(&mut app, vec![]);
        assert_eq!(
            app.c.settings.theme, "system",
            "failed edit must not automatically retry"
        );
        assert!(app.c.error.is_none());
        let mut corrected = app.c.settings.clone();
        corrected.theme = "dark".into();
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("settings-edit"), corrected));
        run(&mut app, vec![]);
        assert_eq!(app.c.settings.theme, "dark");
    }

    #[test]
    fn portrait_autosave_has_no_initial_write_and_defers_scale_until_drag_end() {
        let ctx = egui::Context::default();
        let mut app = fixture();
        app.c.config_failure = true;
        let initial = app.c.settings.clone();
        app.autosave_settings(initial.clone(), false, &ctx, None);
        assert!(
            app.c.error.is_none(),
            "unchanged settings must not attempt a write"
        );
        let mut edited = initial.clone();
        edited.ui_scale = 115;
        app.autosave_settings(edited.clone(), true, &ctx, None);
        assert_eq!(app.c.settings, initial);
        assert!(app.c.error.is_none());
        app.c.config_failure = false;
        app.autosave_settings(edited.clone(), false, &ctx, None);
        assert_eq!(app.c.settings, edited);
        assert!(!app.restart_required);
    }

    #[test]
    fn restoration_shell_has_integrated_search_and_original_palette() {
        let ctx = egui::Context::default();
        let mut app = fixture();
        app.c.settings.theme = "dark".into();
        app.apply_settings(&ctx);
        production_frame(&mut app, &ctx, vec![]);
        let output = production_frame(&mut app, &ctx, vec![]);
        let search = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::new("legacy-search")))
            .expect("search belongs to the integrated title bar");
        assert!(search.top() < 46.0 && search.bottom() <= 46.0);
        assert!((search.width() - 330.0).abs() < 1.0, "{search:?}");
        assert_eq!(
            ctx.style().visuals.panel_fill,
            Color32::from_rgb(24, 24, 24)
        );
        assert!(!output.shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Text(t) if t.galley.job.text == "1.1.0 PREVIEW")));
        let result = production_frame(
            &mut app,
            &ctx,
            pointer(search.center(), egui::PointerButton::Primary, true),
        );
        assert!(!result.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .iter()
            .any(|c| matches!(c, egui::ViewportCommand::StartDrag)));
        production_frame(
            &mut app,
            &ctx,
            pointer(search.center(), egui::PointerButton::Primary, false),
        );
        production_frame(&mut app, &ctx, vec![egui::Event::Text("needle".into())]);
        assert_eq!(app.c.search, "needle");
    }

    #[test]
    fn production_menu_dismissal_and_dialog_keyboard_cannot_write_behind_overlay() {
        use gpuroute::preferences::PreferenceStore;
        let ctx = egui::Context::default();
        let mut app = fixture();
        let selected = app.c.apps[0].target.identity();
        app.c.selected.insert(selected.clone());
        production_frame(&mut app, &ctx, vec![]);
        production_frame(&mut app, &ctx, vec![]);
        let high = app.header_probes[1].center();
        let row = app.row_probes[0].name.rect.center();
        production_click(&mut app, &ctx, row, egui::PointerButton::Secondary);
        assert!(app.context.is_some());
        production_click(&mut app, &ctx, high, egui::PointerButton::Primary);
        assert!(app.context.is_none());
        assert!(!app.c.busy);
        assert!(app.c.service.store.enumerate().unwrap().is_empty());

        let target = app.c.apps[0].target.clone();
        app.c
            .service
            .store
            .write(&target, "GpuPreference=1;")
            .unwrap();
        app.scroll_to = Some(0);
        production_frame(&mut app, &ctx, vec![]);
        production_frame(&mut app, &ctx, vec![]);
        let row = app.row_probes[0].name.rect.center();
        production_click(&mut app, &ctx, row, egui::PointerButton::Secondary);
        let output = production_frame(&mut app, &ctx, vec![]);
        let delete = text_position(&output, "Delete full record");
        production_click(&mut app, &ctx, delete, egui::PointerButton::Primary);
        assert_eq!(app.confirm_delete, Some(vec![selected]));
        production_frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
        );
        production_frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        assert!(!app.c.busy, "Tab/Enter activated a non-confirmation action");
        assert_eq!(
            app.c.service.store.read(&target).unwrap().as_deref(),
            Some("GpuPreference=1;")
        );
        if app.confirm_delete.is_none() {
            // Keyboard focus may animate the list to a previously focused row.
            // Pin the test viewport while reopening the original target's menu.
            ctx.data_mut(|d| d.insert_temp(egui::Id::new("test-list-offset"), 0.0_f32));
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
            app.scroll_to = Some(0);
            production_frame(&mut app, &ctx, vec![]);
            production_frame(&mut app, &ctx, vec![]);
            let row = app.row_probes[0].name.rect.center();
            production_click(&mut app, &ctx, row, egui::PointerButton::Secondary);
            let output = production_frame(&mut app, &ctx, vec![]);
            production_click(
                &mut app,
                &ctx,
                text_position(&output, "Delete full record"),
                egui::PointerButton::Primary,
            );
        }
        let output = production_frame(&mut app, &ctx, vec![]);
        production_click(
            &mut app,
            &ctx,
            text_position(&output, "Confirm delete"),
            egui::PointerButton::Primary,
        );
        production_frame(&mut app, &ctx, vec![]);
        assert_eq!(app.c.service.store.read(&target).unwrap(), None);
    }

    #[test]
    fn production_cancel_or_close_owns_last_queued_record_and_keeps_scan_warning() {
        use gpuroute::preferences::PreferenceStore;
        for closing in [false, true] {
            let ctx = egui::Context::default();
            let mut app = fixture();
            // Run the native scheduler with the in-memory counted-by-inventory
            // store; never instantiate a native writable preference store.
            app.c.mode = Mode::Live;
            app.options.readonly_output = true; // No shell actions or folder picker in this fixture.
            production_frame(&mut app, &ctx, vec![]);
            production_frame(&mut app, &ctx, vec![]);
            let keys: Vec<_> = app.c.apps[..2]
                .iter()
                .map(|a| a.target.identity())
                .collect();
            app.c.warnings.push("unrelated native scan warning".into());
            let filters = app.c.filter_count;
            app.c
                .start_batch(&keys, BatchAction::Assign(PreferenceMode::PowerSaving));
            let output = production_frame(&mut app, &ctx, vec![]);
            assert_eq!(app.c.batch.as_ref().unwrap().completed, 1);
            let first = app.c.service.store.enumerate().unwrap();
            assert_eq!(first.len(), 1);
            if closing {
                let mut raw = egui::RawInput::default();
                raw.viewports
                    .get_mut(&egui::ViewportId::ROOT)
                    .unwrap()
                    .events
                    .push(egui::ViewportEvent::Close);
                let _ = ctx.run(raw, |ctx| app.update_frame(ctx, None));
            } else {
                let cancel = text_position(&output, "Cancel task");
                production_click(&mut app, &ctx, cancel, egui::PointerButton::Primary);
            }
            assert!(app.c.cancelled);
            assert!(app.c.batch.is_none());
            assert_eq!(app.c.service.store.enumerate().unwrap(), first);
            assert_eq!(app.c.filter_count, filters + 1);
            assert_eq!(app.c.warnings, ["unrelated native scan warning"]);
        }
    }

    #[test]
    fn production_combo_clips_both_edges_when_another_combo_is_open() {
        let ctx = egui::Context::default();
        let mut app = fixture();
        app.c.settings.ui_animation = "off".into();
        apply_runtime(&ctx, &app.c.settings, false);
        production_frame(&mut app, &ctx, vec![]);
        production_frame(&mut app, &ctx, vec![]);
        for top in [true, false] {
            let edge = |row: &RowProbe| {
                let combo = row.combo.as_ref().unwrap();
                let clip = row.inherited;
                if top {
                    combo.rect.top() < clip.top() && combo.rect.bottom() > clip.top()
                } else {
                    combo.rect.top() < clip.bottom() && combo.rect.bottom() > clip.bottom()
                }
            };
            (0..48)
                .find(|offset| {
                    ctx.data_mut(|d| {
                        d.insert_temp(egui::Id::new("test-list-offset"), *offset as f32)
                    });
                    production_frame(&mut app, &ctx, vec![]);
                    app.row_probes.iter().any(&edge)
                })
                .unwrap_or_else(|| panic!("no partially clipped trigger at top={top}"));
            let row = app
                .row_probes
                .iter()
                .find(|r| edge(r))
                .expect("a partially clipped trigger");
            let boundary = row.combo.as_ref().unwrap().id;
            let outside = egui::pos2(
                row.combo.as_ref().unwrap().rect.center().x,
                if top {
                    row.inherited.top() - 1.0
                } else {
                    row.inherited.bottom() + 1.0
                },
            );
            let other = app.row_probes[6].combo.as_ref().unwrap();
            let (pos, id) = (other.rect.center(), other.id);
            production_click(&mut app, &ctx, pos, egui::PointerButton::Primary);
            assert!(egui::ComboBox::is_open(&ctx, id));
            production_frame(
                &mut app,
                &ctx,
                pointer(outside, egui::PointerButton::Primary, true),
            );
            assert!(
                !app.row_probes
                    .iter()
                    .filter_map(|r| r.combo.as_ref())
                    .find(|r| r.id == boundary)
                    .unwrap()
                    .enabled(),
                "clipped trigger was armed while another popup owned input"
            );
            production_frame(
                &mut app,
                &ctx,
                pointer(outside, egui::PointerButton::Primary, false),
            );
            assert!(
                !egui::ComboBox::is_open(&ctx, boundary),
                "outside clicked the {} trigger",
                if top { "top" } else { "bottom" }
            );
            assert!(app.c.batch.is_none());
            production_frame(
                &mut app,
                &ctx,
                vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
            );
        }
        app.c.warnings.push("unrelated scan warning".into());
        production_frame(&mut app, &ctx, vec![]);
        production_frame(&mut app, &ctx, vec![]);
        let row = &app.row_probes[6];
        let (identity, pos) = (row.key.clone(), row.combo.as_ref().unwrap().rect.center());
        production_click(&mut app, &ctx, pos, egui::PointerButton::Primary);
        production_frame(&mut app, &ctx, vec![]);
        let option = app
            .row_probes
            .iter()
            .find(|row| row.key == identity)
            .unwrap()
            .popup_power
            .unwrap();
        production_click(&mut app, &ctx, option, egui::PointerButton::Primary);
        production_frame(&mut app, &ctx, vec![]);
        assert_eq!(
            app.c
                .apps
                .iter()
                .find(|a| a.target.identity() == identity)
                .unwrap()
                .preference
                .mode,
            PreferenceMode::PowerSaving
        );
        assert_eq!(app.c.warnings, ["unrelated scan warning"]);
    }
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
