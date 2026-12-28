//! Geometry shared by the resizable shell, list and settings.
use eframe::egui::{self, Pos2, Rect, ResizeDirection, Vec2};

pub const NARROW: f32 = 720.0;
pub const MIN_SIZE: Vec2 = egui::vec2(360.0, 560.0);

pub const DEFAULT_SIZE: Vec2 = egui::vec2(800.0, 600.0);

pub fn default_size(available: Vec2) -> Vec2 {
    let target = DEFAULT_SIZE;
    let scale = ((available.x - 32.0) / target.x)
        .min((available.y - 64.0) / target.y)
        .clamp(0.1, 1.0);
    target * scale
}

pub fn resize_direction(rect: Rect, pos: Pos2) -> Option<ResizeDirection> {
    if !rect.contains(pos) {
        return None;
    }
    let left = pos.x < rect.left() + 5.0;
    let right = pos.x > rect.right() - 5.0;
    let top = pos.y < rect.top() + 5.0;
    let bottom = pos.y > rect.bottom() - 5.0;
    match (left, right, top, bottom) {
        (true, _, true, _) => Some(ResizeDirection::NorthWest),
        (_, true, true, _) => Some(ResizeDirection::NorthEast),
        (true, _, _, true) => Some(ResizeDirection::SouthWest),
        (_, true, _, true) => Some(ResizeDirection::SouthEast),
        (true, _, _, _) => Some(ResizeDirection::West),
        (_, true, _, _) => Some(ResizeDirection::East),
        (_, _, true, _) => Some(ResizeDirection::North),
        (_, _, _, true) => Some(ResizeDirection::South),
        _ => None,
    }
}

pub fn resize_edges(ctx: &egui::Context) -> bool {
    if ctx.input(|i| {
        i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false)
    }) {
        return false;
    }
    let rect = ctx.available_rect();
    let hit = ctx.input(|i| {
        i.pointer
            .hover_pos()
            .and_then(|pos| resize_direction(rect, pos))
    });
    if let Some(direction) = hit {
        ctx.set_cursor_icon(match direction {
            ResizeDirection::North | ResizeDirection::South => egui::CursorIcon::ResizeVertical,
            ResizeDirection::East | ResizeDirection::West => egui::CursorIcon::ResizeHorizontal,
            ResizeDirection::NorthWest | ResizeDirection::SouthEast => egui::CursorIcon::ResizeNwSe,
            _ => egui::CursorIcon::ResizeNeSw,
        });
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn default_window_fits_available_area_with_four_three_ratio() {
        for available in [egui::vec2(1920.0, 1080.0), egui::vec2(1280.0, 720.0)] {
            let size = default_size(available);
            assert!((size.x / size.y - 4.0 / 3.0).abs() < 0.0001);
            assert!(size.y <= available.y - 64.0 && size.x <= available.x - 32.0);
        }
    }
    #[test]
    fn all_eight_edges_resize_but_content_does_not() {
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(504.0, 896.0));
        for pos in [
            egui::pos2(1.0, 1.0),
            egui::pos2(503.0, 1.0),
            egui::pos2(1.0, 895.0),
            egui::pos2(503.0, 895.0),
            egui::pos2(1.0, 300.0),
            egui::pos2(503.0, 300.0),
            egui::pos2(200.0, 1.0),
            egui::pos2(200.0, 895.0),
        ] {
            assert!(resize_direction(rect, pos).is_some());
        }
        assert!(resize_direction(rect, egui::pos2(20.0, 100.0)).is_none());
        assert!(resize_direction(rect, egui::pos2(-1.0, 100.0)).is_none());
    }
}
