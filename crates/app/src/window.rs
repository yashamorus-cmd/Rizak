//! Власна рамка вікна: без смуги заголовка, кнопки вікна — у верхній панелі програми.
use crate::app::App;
use crate::icons::{self, Icon};
use eframe::egui::{self, CursorIcon, PointerButton, ResizeDirection, Sense, ViewportCommand};
use rizak_core::tr;

/// На Linux смугу заголовка часто малює не система, а бібліотека вікон: сіру, чужу програмі. Там малюємо кнопки самі.
/// Windows і macOS мають свою смугу, звичну людям, — її лишаємо.
pub const OWN_FRAME: bool = cfg!(all(unix, not(target_os = "macos")));
/// Ширина смужки біля краю вікна, за яку його розтягують, точок.
const EDGE: f32 = 5.0;

fn state(ctx: &egui::Context) -> (bool, bool) {
    ctx.input(|i| (i.viewport().maximized.unwrap_or(false), i.viewport().fullscreen.unwrap_or(false)))
}

/// Розгорнути вікно або повернути йому розмір; з повного екрана — вийти.
fn toggle(ctx: &egui::Context) {
    let (maximized, fullscreen) = state(ctx);
    ctx.send_viewport_cmd(if fullscreen { ViewportCommand::Fullscreen(false) } else { ViewportCommand::Maximized(!maximized) });
}

pub fn toggle_fullscreen(ctx: &egui::Context) {
    ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!state(ctx).1));
}

fn handle_id() -> egui::Id {
    egui::Id::unique("window handle")
}

/// Порожнє місце верхньої панелі тягне вікно, подвійне клацання розгортає його. Кликати до кнопок панелі: вони мають бути зверху.
pub fn handle(ui: &mut egui::Ui) {
    // висоту панелі знаємо лише з попереднього кадру
    let Some(rect) = ui.data(|d| d.get_temp::<egui::Rect>(handle_id())).filter(|_| OWN_FRAME) else { return };
    let grip = ui.interact(rect, handle_id(), Sense::click_and_drag());
    if grip.double_clicked() {
        toggle(ui.ctx());
    } else if grip.drag_started_by(PointerButton::Primary) {
        ui.send_viewport_cmd(ViewportCommand::StartDrag);
    }
}

/// Запам'ятати місце верхньої панелі для `handle` наступного кадру.
pub fn remember_bar(ctx: &egui::Context, rect: egui::Rect) {
    ctx.data_mut(|d| d.insert_temp(handle_id(), rect));
}

/// Кнопки вікна; панель заповнюється справа наліво, тож «Закрити» — крайня.
pub fn buttons(ui: &mut egui::Ui) {
    if !OWN_FRAME {
        return;
    }
    let ctx = ui.ctx().clone();
    let (maximized, fullscreen) = state(&ctx);
    if icons::button(ui, Icon::Close, "", tr("Закрити вікно"), true, false) {
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }
    let (icon, tip) = if maximized || fullscreen { (Icon::Restore, tr("Зменшити вікно")) } else { (Icon::Maximize, tr("Розгорнути вікно")) };
    if icons::button(ui, icon, "", tip, true, false) {
        toggle(&ctx);
    }
    if icons::button(ui, Icon::Minimize, "", tr("Згорнути вікно"), true, false) {
        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
    }
    ui.separator();
}

/// Який край вікна під вказівником.
fn edge(rect: egui::Rect, at: egui::Pos2) -> Option<(ResizeDirection, CursorIcon)> {
    let (west, east) = (at.x < rect.left() + EDGE, at.x > rect.right() - EDGE);
    let (north, south) = (at.y < rect.top() + EDGE, at.y > rect.bottom() - EDGE);
    Some(match (north, south, west, east) {
        (true, _, true, _) => (ResizeDirection::NorthWest, CursorIcon::ResizeNwSe),
        (true, _, _, true) => (ResizeDirection::NorthEast, CursorIcon::ResizeNeSw),
        (_, true, true, _) => (ResizeDirection::SouthWest, CursorIcon::ResizeNeSw),
        (_, true, _, true) => (ResizeDirection::SouthEast, CursorIcon::ResizeNwSe),
        (true, ..) => (ResizeDirection::North, CursorIcon::ResizeVertical),
        (_, true, ..) => (ResizeDirection::South, CursorIcon::ResizeVertical),
        (_, _, true, _) => (ResizeDirection::West, CursorIcon::ResizeHorizontal),
        (_, _, _, true) => (ResizeDirection::East, CursorIcon::ResizeHorizontal),
        _ => return None,
    })
}

impl App {
    /// Край вікна розтягує його: системної рамки, яка це робила, немає. Кликати наприкінці кадру, щоб вказівник був наш.
    pub fn window_edges(&self, ctx: &egui::Context) {
        let (maximized, fullscreen) = state(ctx);
        let Some(at) = ctx.pointer_latest_pos().filter(|_| OWN_FRAME && !maximized && !fullscreen) else { return };
        let Some((direction, cursor)) = edge(ctx.content_rect(), at) else { return };
        ctx.set_cursor_icon(cursor);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Window;
    use eframe::egui::{Key, Modifiers, ViewportId, pos2};

    fn commands(out: &egui::FullOutput) -> Vec<ViewportCommand> {
        out.viewport_output.get(&ViewportId::ROOT).map(|v| v.commands.clone()).unwrap_or_default()
    }

    #[test]
    fn edges_of_the_window() {
        let rect = egui::Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(1280.0, 800.0));
        let at = |x, y| edge(rect, pos2(x, y)).map(|e| e.0);
        assert_eq!(at(640.0, 400.0), None);
        assert_eq!(at(2.0, 400.0), Some(ResizeDirection::West));
        assert_eq!(at(1278.0, 400.0), Some(ResizeDirection::East));
        assert_eq!(at(640.0, 1.0), Some(ResizeDirection::North));
        assert_eq!(at(640.0, 799.0), Some(ResizeDirection::South));
        assert_eq!(at(1.0, 1.0), Some(ResizeDirection::NorthWest));
        assert_eq!(at(1279.0, 799.0), Some(ResizeDirection::SouthEast));
        assert_eq!(at(1279.0, 1.0), Some(ResizeDirection::NorthEast));
        assert_eq!(at(1.0, 799.0), Some(ResizeDirection::SouthWest));
    }

    /// Смуги заголовка немає, тож закрити, згорнути й розгорнути вікно мають уміти кнопки панелі, а F11 — повний екран.
    #[test]
    fn window_is_managed_from_the_toolbar() {
        if !OWN_FRAME {
            return;
        }
        let mut w = Window::new();
        for (name, command) in [
            ("Закрити вікно", ViewportCommand::Close),
            ("Розгорнути вікно", ViewportCommand::Maximized(true)),
            ("Згорнути вікно", ViewportCommand::Minimized(true)),
        ] {
            let at = w.find(name).unwrap_or_else(|| panic!("немає «{name}»"));
            let button = |pressed| egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            let frames = [w.frame(vec![egui::Event::PointerMoved(at)]), w.frame(vec![button(true)]), w.frame(vec![button(false)])];
            assert!(frames.iter().any(|out| commands(out).contains(&command)), "{name}");
        }
        let event = |pressed| egui::Event::Key { key: Key::F11, physical_key: Some(Key::F11), pressed, repeat: false, modifiers: Modifiers::NONE };
        assert!(commands(&w.frame(vec![event(true)])).contains(&ViewportCommand::Fullscreen(true)));
    }
}
