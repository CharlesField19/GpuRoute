//! Restrained desktop surfaces and small, allocation-free line icons.
use eframe::egui::{self, Color32, Stroke};

#[derive(Clone, Copy)]
pub struct Palette {
    pub canvas: Color32,
    pub surface: Color32,
    pub elevated: Color32,
    pub header: Color32,
    pub status: Color32,
    pub text: Color32,
    pub secondary: Color32,
    pub muted: Color32,
    pub border: Color32,
    pub selection: Color32,
}
pub const CYAN: Color32 = Color32::from_rgb(111, 184, 201);
pub const AMBER: Color32 = Color32::from_rgb(207, 164, 106);
pub const GREEN: Color32 = Color32::from_rgb(110, 192, 158);
pub const PURPLE: Color32 = Color32::from_rgb(155, 134, 201);
impl Palette {
    pub fn for_theme(light: bool) -> Self {
        if light {
            Self {
                canvas: Color32::from_rgb(244, 245, 247),
                surface: Color32::WHITE,
                elevated: Color32::from_rgb(234, 236, 239),
                header: Color32::from_rgb(248, 249, 251),
                status: Color32::from_rgb(236, 238, 242),
                text: Color32::from_rgb(26, 29, 33),
                secondary: Color32::from_rgb(85, 91, 101),
                muted: Color32::from_rgb(125, 132, 144),
                border: Color32::from_rgb(222, 224, 227),
                selection: Color32::from_rgb(229, 240, 243),
            }
        } else {
            Self {
                canvas: Color32::from_rgb(24, 24, 24),
                surface: Color32::from_rgb(31, 31, 31),
                elevated: Color32::from_rgb(36, 36, 36),
                header: Color32::from_rgb(28, 28, 28),
                status: Color32::from_rgb(26, 26, 26),
                text: Color32::from_rgb(236, 236, 236),
                secondary: Color32::from_rgb(160, 160, 160),
                muted: Color32::from_rgb(136, 136, 136),
                border: Color32::from_rgb(49, 49, 49),
                selection: Color32::from_rgb(41, 49, 51),
            }
        }
    }
    pub fn from_ui(ui: &egui::Ui) -> Self {
        Self::for_theme(!ui.visuals().dark_mode)
    }
}

pub fn style(style: &mut egui::Style) {
    let p = Palette::for_theme(!style.visuals.dark_mode);
    let v = &mut style.visuals;
    v.override_text_color = Some(p.text);
    v.panel_fill = p.canvas;
    v.window_fill = p.surface;
    v.extreme_bg_color = p.surface;
    v.faint_bg_color = p.surface;
    v.selection.bg_fill = p.selection;
    v.selection.stroke = Stroke::new(1.0_f32, p.text);
    for widget in [&mut v.widgets.noninteractive, &mut v.widgets.inactive] {
        widget.bg_fill = p.elevated;
        widget.weak_bg_fill = p.elevated;
        widget.bg_stroke = Stroke::new(1.0_f32, p.border);
        widget.fg_stroke = Stroke::new(1.0_f32, p.secondary);
        widget.corner_radius = 8.into();
    }
    v.widgets.hovered.bg_fill = if v.dark_mode {
        Color32::from_gray(40)
    } else {
        p.elevated
    };
    v.widgets.hovered.weak_bg_fill = v.widgets.hovered.bg_fill;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.muted);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text);
    v.widgets.hovered.corner_radius = 8.into();
    v.widgets.active = v.widgets.hovered;
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, CYAN);
    v.window_stroke = Stroke::new(1.0_f32, p.border);
    v.window_corner_radius = 10.into();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.interact_size.y = 28.0;
}

fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    let c = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgb(c(a.r(), b.r()), c(a.g(), b.g()), c(a.b(), b.b()))
}

/// Paint-only feedback: interaction bounds never grow or move on hover/press.
fn button_surface(
    ui: &egui::Ui,
    response: &egui::Response,
    selected: bool,
    filled: bool,
) -> (Color32, f32) {
    let duration = ui.style().animation_time;
    let hover = ui.ctx().animate_bool_with_time(
        response.id.with("soft-hover"),
        ui.is_enabled() && (response.hovered() || response.has_focus()),
        duration,
    );
    let press = ui.ctx().animate_bool_with_time(
        response.id.with("soft-press"),
        ui.is_enabled() && (response.is_pointer_button_down_on() || response.clicked()),
        duration * 0.6,
    );
    let p = Palette::from_ui(ui);
    let base = if selected {
        p.selection
    } else if filled {
        p.elevated
    } else {
        p.canvas
    };
    let lit = if ui.visuals().dark_mode {
        Color32::from_rgb(46, 51, 53)
    } else {
        Color32::from_rgb(226, 237, 240)
    };
    let fill = blend(blend(base, lit, hover * 0.8), p.selection, press * 0.65);
    let outline = blend(
        fill,
        if selected || press > 0.0 {
            CYAN
        } else {
            p.muted
        },
        if selected {
            0.5
        } else {
            (hover * 0.4 + press * 0.4).min(0.8)
        },
    );
    ui.painter().rect_filled(response.rect, 7.0, fill);
    ui.painter().rect_stroke(
        response.rect.shrink(0.5),
        7.0,
        Stroke::new(1.0_f32, outline),
        egui::StrokeKind::Inside,
    );
    #[cfg(test)]
    ui.ctx()
        .data_mut(|d| d.insert_temp(response.id.with("soft-state"), (hover, press)));
    (
        if ui.is_enabled() {
            blend(
                p.secondary,
                p.text,
                if selected { 1.0 } else { hover.max(press) },
            )
        } else {
            p.muted
        },
        press,
    )
}

pub fn text_button(ui: &mut egui::Ui, label: &str, selected: bool) -> egui::Response {
    let font = ui
        .style()
        .text_styles
        .get(&egui::TextStyle::Button)
        .cloned()
        .unwrap_or_else(|| egui::FontId::proportional(13.0));
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, Color32::PLACEHOLDER);
    let size = egui::vec2(
        (galley.size().x + 18.0).min(ui.available_width().max(0.0)),
        ui.spacing().interact_size.y.max(28.0),
    );
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let (color, press) = button_surface(ui, &response, selected, false);
    ui.painter()
        .with_clip_rect(ui.clip_rect().intersect(rect.shrink(3.0)))
        .galley(
            rect.center() - galley.size() * 0.5 + egui::vec2(0.0, 0.7 * press),
            galley,
            color,
        );
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, ui.is_enabled(), selected, label)
    });
    response
}

pub fn cell_label(ui: &mut egui::Ui, rect: egui::Rect, label: egui::Label) -> egui::Response {
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
        |ui| {
            ui.set_clip_rect(ui.clip_rect().intersect(rect));
            ui.add(label)
        },
    )
    .inner
}

pub fn section(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui)) {
    let p = Palette::from_ui(ui);
    egui::Frame::NONE
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(12)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            contents(ui);
        });
}

pub const SETTINGS_CONTROL_WIDTH: f32 = 240.0;

pub fn setting_row(
    ui: &mut egui::Ui,
    title: &str,
    description: &str,
    control: impl FnOnce(&mut egui::Ui),
) {
    let p = Palette::from_ui(ui);
    egui::Frame::NONE
        .inner_margin(egui::Margin::symmetric(16, 10))
        .show(ui, |ui| {
            let width = ui.available_width();
            let controls = (width * 0.45).clamp(90.0, SETTINGS_CONTROL_WIDTH);
            let height = (ui.text_style_height(&egui::TextStyle::Body) * 2.0 + 8.0).max(42.0);
            let (row, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
            let left = egui::Rect::from_min_max(
                row.min,
                egui::pos2(row.right() - controls - 14.0, row.bottom()),
            );
            let right =
                egui::Rect::from_min_max(egui::pos2(row.right() - controls, row.top()), row.max);
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(left)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
                |ui| {
                    ui.set_clip_rect(ui.clip_rect().intersect(left));
                    ui.add(egui::Label::new(title).truncate());
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(description).small().color(p.secondary),
                        )
                        .truncate(),
                    );
                },
            );
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(right)
                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
                |ui| {
                    ui.set_clip_rect(ui.clip_rect().intersect(right));
                    control(ui);
                },
            );
        });
    ui.painter().line_segment(
        [ui.min_rect().left_bottom(), ui.min_rect().right_bottom()],
        Stroke::new(0.5_f32, p.border),
    );
}

#[derive(Clone, Copy)]
pub enum Icon {
    Logo,
    Search,
    Refresh,
    Folder,
    External,
    Settings,
    Minimize,
    Maximize,
    Close,
    App,
}
impl Icon {
    pub fn paint(self, painter: &egui::Painter, rect: egui::Rect, color: Color32) {
        let r = egui::Rect::from_center_size(rect.center(), egui::vec2(16.0, 16.0));
        let point = |x: f32, y: f32| {
            egui::pos2(
                r.left() + x * r.width() / 24.0,
                r.top() + y * r.height() / 24.0,
            )
        };
        let stroke = Stroke::new(1.15_f32, color);
        let line = |a: [f32; 2], b: [f32; 2]| {
            painter.line_segment([point(a[0], a[1]), point(b[0], b[1])], stroke);
        };
        let box_path = |x, y, w, h| {
            let points = vec![
                point(x, y),
                point(x + w, y),
                point(x + w, y + h),
                point(x, y + h),
            ];
            painter.add(egui::Shape::closed_line(points, stroke));
        };
        match self {
            Self::Logo | Self::App => {
                box_path(3.0, 5.0, 18.0, 14.0);
                line([7.0, 10.0], [17.0, 10.0]);
                line([7.0, 14.0], [13.0, 14.0]);
            }
            Self::Search => {
                painter.circle_stroke(point(10.0, 10.0), 4.0, stroke);
                line([15.0, 15.0], [21.0, 21.0]);
            }
            Self::Refresh => {
                let points = (0..=18)
                    .map(|i| {
                        let a = 0.3 + i as f32 * 0.29;
                        point(12.0 + 8.0 * a.cos(), 12.0 + 8.0 * a.sin())
                    })
                    .collect();
                painter.add(egui::Shape::line(points, stroke));
                line([20.0, 4.0], [20.0, 9.0]);
                line([20.0, 9.0], [15.0, 9.0]);
            }
            Self::Folder => {
                painter.add(egui::Shape::closed_line(
                    vec![
                        point(3.0, 6.0),
                        point(9.0, 6.0),
                        point(11.0, 8.0),
                        point(21.0, 8.0),
                        point(21.0, 19.0),
                        point(3.0, 19.0),
                    ],
                    stroke,
                ));
            }
            Self::External => {
                line([13.0, 4.0], [20.0, 4.0]);
                line([20.0, 4.0], [20.0, 11.0]);
                line([10.0, 14.0], [20.0, 4.0]);
                painter.add(egui::Shape::line(
                    vec![
                        point(9.0, 5.0),
                        point(4.0, 5.0),
                        point(4.0, 20.0),
                        point(19.0, 20.0),
                        point(19.0, 15.0),
                    ],
                    stroke,
                ));
            }
            Self::Settings => {
                painter.circle_stroke(point(12.0, 12.0), 3.5, stroke);
                for i in 0..8 {
                    let a = i as f32 * std::f32::consts::TAU / 8.0;
                    line(
                        [12.0 + 7.0 * a.cos(), 12.0 + 7.0 * a.sin()],
                        [12.0 + 10.0 * a.cos(), 12.0 + 10.0 * a.sin()],
                    );
                }
            }
            Self::Minimize => line([6.0, 12.0], [18.0, 12.0]),
            Self::Maximize => box_path(6.0, 6.0, 12.0, 12.0),
            Self::Close => {
                line([6.0, 6.0], [18.0, 18.0]);
                line([18.0, 6.0], [6.0, 18.0]);
            }
        }
    }
    pub fn button(self, ui: &mut egui::Ui, label: &str) -> egui::Response {
        let (_, response) = ui.allocate_exact_size(egui::vec2(32.0, 28.0), egui::Sense::click());
        let (color, press) = button_surface(ui, &response, false, true);
        self.paint(
            ui.painter(),
            response.rect.translate(egui::vec2(0.0, 0.7 * press)),
            color,
        );
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
        });
        response.on_hover_text(label)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subtle_feedback_interpolates_hover_press_and_respects_animation_off() {
        let ctx = egui::Context::default();
        ctx.style_mut(|s| s.animation_time = 0.1);
        let mut id = egui::Id::NULL;
        let mut rect = egui::Rect::NOTHING;
        let mut run = |time, events| {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(320.0, 200.0),
                    )),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let response = text_button(ui, "All", false);
                        id = response.id;
                        rect = response.rect;
                    });
                },
            );
            (
                rect,
                ctx.data(|d| d.get_temp::<(f32, f32)>(id.with("soft-state")))
                    .unwrap(),
            )
        };
        let (initial, _) = run(0.0, vec![]);
        run(0.02, vec![egui::Event::PointerMoved(initial.center())]);
        let (hover_rect, (hover, _)) = run(0.06, vec![]);
        assert!(
            hover > 0.0 && hover < 1.0,
            "hover should interpolate, got {hover}"
        );
        assert_eq!(initial, hover_rect);
        run(
            0.20,
            vec![egui::Event::PointerButton {
                pos: initial.center(),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        let (pressed_rect, (_, press)) = run(0.23, vec![]);
        assert!(press > 0.0, "press should have visible feedback");
        assert_eq!(initial, pressed_rect);
        ctx.style_mut(|s| s.animation_time = 0.0);
        let (_, (_, press)) = run(
            0.30,
            vec![
                egui::Event::PointerButton {
                    pos: initial.center(),
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::PointerMoved(egui::pos2(300.0, 180.0)),
            ],
        );
        // A click can give one press pulse; it must disappear immediately next frame.
        let _ = press;
        let (_, state) = run(0.31, vec![]);
        assert_eq!(state, (0.0, 0.0));
    }
    #[test]
    fn restoration_palette_is_the_original_not_default_egui() {
        assert_eq!(
            Palette::for_theme(false).canvas,
            Color32::from_rgb(24, 24, 24)
        );
        assert_eq!(
            Palette::for_theme(true).canvas,
            Color32::from_rgb(244, 245, 247)
        );
        assert_eq!(
            Palette::for_theme(false).text,
            Color32::from_rgb(236, 236, 236)
        );
        assert_eq!(
            [CYAN, AMBER, GREEN, PURPLE],
            [
                Color32::from_rgb(111, 184, 201),
                Color32::from_rgb(207, 164, 106),
                Color32::from_rgb(110, 192, 158),
                Color32::from_rgb(155, 134, 201)
            ]
        );
    }
}
