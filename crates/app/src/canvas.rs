//! Полотно: сітка, креслення, рух і масштаб, вибір і правка мишкою, малювання, лінійка.
use crate::desk::Desk;
use crate::gpu::{Batch, Gpu, Look};
use crate::opened::Opened;
use crate::scene::{Mesh, View, inside, touches};
use crate::text::{num, percent, size};
use crate::theme::{self, PARTS, Palette};
use crate::tools::{Change, Draft, Grab, Grip, NodeEdit, Setup, Snap, Tool, cut_off, every15, grid_node, slice};
use eframe::egui::{self, Align2, Color32, CursorIcon, FontId, Key, Modifiers, PointerButton, Pos2, Rect, Stroke, StrokeKind, Vec2, pos2, vec2};
use rizak_core::{Affine, Bounds, Node, NodeKind, Pt, nodes, pt, tf, tr};
use std::sync::{Arc, Mutex};

/// Що показати поверх креслення.
#[derive(Clone, Copy, PartialEq)]
pub enum Overlay {
    None,
    Problems,
    Parts,
}

/// Що зараз тягнуть.
enum Drag {
    Box(Pt),
    Ruler,
    Edit(Grab),
    /// Some — місце на екрані, де цим самим натисканням поставили першу точку фігури.
    Draw(Option<Pos2>),
    /// Вузол i: де він був і де натиснули.
    Node {
        i: usize,
        from: Pt,
        press: Pt,
    },
    NodeBox(Pt),
    /// Лінія розрізу; місце на екрані, де натиснули.
    Blade(Pos2),
}

#[derive(Default)]
pub struct Canvas {
    gpu: Arc<Mutex<Option<Result<Gpu, String>>>>,
    drag: Option<Drag>,
    /// Початок і кінець виміру; без кінця — ще міряємо.
    pub ruler: Option<(Pt, Option<Pt>)>,
    pub draft: Draft,
    pub nodes: NodeEdit,
    /// Початок лінії розрізу.
    blade: Option<Pt>,
    /// Де опиниться наступна точка фігури.
    aim: Pt,
    /// Куди клікнули інструментом «Текст».
    pub text_at: Option<Pt>,
    pub set: Setup,
    #[cfg(test)]
    pub area: Option<Rect>,
}

/// Як близько до лінії чи точки треба клікнути, точок екрана.
const REACH: f64 = 7.0;
/// Прилипання до точок об'єктів сильніше.
const SNAP: f64 = 1.5 * REACH;
/// Відступ рамки з ручками від вибраного: щоб не закривати вузлів і щоб дрібне було за що взяти.
const OUTSET: f32 = 9.0;
/// Більше номерів деталей на екрані однаково не прочитати.
const MAX_LABELS: usize = 300;

pub fn to_screen(view: &View, r: Rect, p: Pt) -> Pos2 {
    pos2((r.center().x as f64 + (p.x - view.center.x) * view.zoom) as f32, (r.center().y as f64 - (p.y - view.center.y) * view.zoom) as f32)
}
fn to_doc(view: &View, r: Rect, p: Pos2) -> Pt {
    view.center + pt((p.x - r.center().x) as f64, (r.center().y - p.y) as f64) * (1.0 / view.zoom)
}

fn travel(ui: &egui::Ui, r: Rect, resp: &egui::Response, v: &mut View, panning: bool) {
    if panning {
        let d = resp.drag_delta();
        v.center = v.center - pt(d.x as f64, -d.y as f64) * (1.0 / v.zoom);
    }
    if let Some(c) = resp.hover_pos() {
        let (wheel, pinch) = ui.input(|i| (i.smooth_scroll_delta.y as f64, i.zoom_delta() as f64));
        // Ctrl+коліщатко egui вже перетворює на pinch
        let k = if pinch != 1.0 { pinch } else { (wheel * 0.005).exp() };
        if k != 1.0 {
            let under = to_doc(v, r, c);
            v.zoom = (v.zoom * k).clamp(1e-5, 1e5);
            v.center = v.center + under - to_doc(v, r, c);
        }
    }
}

/// Готові лінії, які полотно малює замість креслення; не більше трьох разом.
pub struct Film {
    pub mesh: Arc<Mesh>,
    pub draws: Vec<(Color32, (i32, i32))>,
    pub look: Look,
}

impl Canvas {
    pub fn error(&self) -> Option<String> {
        self.gpu.lock().unwrap().as_ref().and_then(|g| g.as_ref().err().cloned())
    }

    /// Перервати малювання, перетягування чи вимір; false — нічого переривати.
    pub fn cancel(&mut self) -> bool {
        self.stop() | self.ruler.take().is_some() | self.nodes.clear()
    }
    /// Те саме, але вимір лишається.
    pub fn stop(&mut self) -> bool {
        self.nodes.preview = None;
        self.draft.clear() | self.drag.take().is_some() | self.blade.take().is_some()
    }
    /// Скасування під час малювання прибирає останню точку, а не попередню правку.
    pub fn back(&mut self) -> bool {
        self.draft.typed.clear();
        self.nodes.preview = None;
        self.drag.take().is_some() | self.draft.points.pop().is_some() | self.blade.take().is_some()
    }

    /// Клавіші недомальованої фігури — раніше за команди програми, бо C і цифри тут означають інше.
    pub fn keys(&mut self, ctx: &egui::Context, o: &mut Opened, tool: Tool) {
        if self.draft.points.is_empty() {
            return;
        }
        let (draft, polyline) = (&mut self.draft, tool == Tool::Polyline);
        let (enter, back, close) = ctx.input_mut(|i| {
            i.events.retain(|e| !matches!(e, egui::Event::Text(t) if t.chars().fold(false, |ours, c| draft.input(c) | ours)));
            let close = polyline && !i.modifiers.command && i.consume_key(Modifiers::NONE, Key::C);
            (i.consume_key(Modifiers::NONE, Key::Enter), i.consume_key(Modifiers::NONE, Key::Backspace), close)
        });
        if back && draft.typed.pop().is_none() && polyline {
            draft.points.pop();
        }
        let shape = match () {
            _ if close && draft.points.len() > 2 => draft.finish(true),
            _ if enter && draft.typed_well(tool) => draft.place(tool, &self.set, self.aim, 0.0),
            _ if enter && polyline && draft.typed.is_empty() => draft.finish(false),
            _ => None,
        };
        if let Some(s) = shape {
            o.create(s);
        }
    }

    /// Точка з прилипанням: спершу до об'єктів, далі до вузлів сітки. rest — без вибраних об'єктів, бо саме їх тягнуть.
    fn snap(&self, o: &Opened, v: &View, tool: Tool, p: Pt, rest: bool) -> (Pt, Option<Snap>) {
        if !self.set.snaps {
            return (p, None);
        }
        let mut gone = o.selected.iter().filter(|_| rest).peekable();
        let ids = (0..o.doc().objects.len()).filter(move |i| gone.next_if_eq(&i).is_none());
        let found = o.scene.snap(o.doc(), &o.visible, ids, p, SNAP / v.zoom);
        // до власної останньої вершини не прилипаємо, інакше короткого відрізка не намалювати
        let own = self.draft.points.iter().rev().skip(1).map(|&q| (q, Snap::End)).filter(|(q, _)| q.dist(p) <= SNAP / v.zoom);
        if let Some((q, kind)) = own.chain(found).chain(self.set.desk.corner(p, SNAP / v.zoom)).min_by(|a, b| a.0.dist(p).total_cmp(&b.0.dist(p))) {
            return (q, Some(kind));
        }
        // вимір не має округлюватися до сітки, якої не видно
        let (step, reach) = if tool == Tool::Ruler { (visible_step(self.set.step, v), REACH * 0.7) } else { (self.set.step, REACH) };
        let along = |c: f64| Some((c / step).round() * step).filter(|n| (n - c).abs() <= reach / v.zoom).unwrap_or(c);
        if let Some((q, kind)) = self.set.desk.edge(p, REACH / v.zoom, along) {
            return (q, Some(kind));
        }
        grid_node(p, step, reach / v.zoom).map_or((p, None), |q| (q, Some(Snap::Grid)))
    }
    /// Те саме з урахуванням Shift.
    fn aim(&self, o: &Opened, v: &View, tool: Tool, p: Pt, shift: bool) -> (Pt, Option<Snap>) {
        let (q, kind) = self.snap(o, v, tool, p, false);
        let c = match (tool, self.ruler) {
            _ if !shift => q,
            (Tool::Ruler, Some((a, None))) => every15(a, q),
            (Tool::Ruler, _) => q,
            (Tool::Knife, _) => self.blade.map_or(q, |a| every15(a, q)),
            _ => self.draft.constrain(tool, q),
        };
        (c, kind.filter(|_| c == q))
    }

    fn place(&mut self, o: &mut Opened, tool: Tool, p: Pt, zoom: f64) {
        if let Some(s) = self.draft.place(tool, &self.set, p, REACH / zoom) {
            o.create(s);
        }
    }

    /// Натиснули й потягли інструментом вузлів.
    fn grab_node(&mut self, o: &Opened, v: &View, r: Rect, at: Pos2, shift: bool) -> Drag {
        let press = to_doc(v, r, at);
        self.nodes.sync(o);
        let Some(i) = self.nodes.hit(r, |p| to_screen(v, r, p), at, REACH as f32) else { return Drag::NodeBox(press) };
        if !self.nodes.ids.contains(&i) {
            self.nodes.pick(i, shift);
        }
        Drag::Node { i, from: self.nodes.list[i].p, press }
    }
    fn click_node(&mut self, o: &mut Opened, v: &View, r: Rect, at: Pos2, shift: bool, again: bool) {
        let p = to_doc(v, r, at);
        let node = self.nodes.hit(r, |p| to_screen(v, r, p), at, REACH as f32);
        let line = o.scene.pick(o.doc(), &o.visible, p, REACH / v.zoom);
        match node {
            Some(i) if !again => self.nodes.pick(i, shift),
            Some(i) if self.nodes.list[i].kind != NodeKind::Mid => {}
            _ if again && line.is_some() && line == self.nodes.object() => self.nodes.insert(o, p),
            _ if line.is_some() && line == self.nodes.object() => drop(self.nodes.clear()),
            _ if shift => {}
            // клік повз спершу знімає вибір вузлів, а вже потім об'єкта
            _ if line.is_some() || !self.nodes.clear() => o.click(line, false, true),
            _ => {}
        }
        self.nodes.sync(o);
    }

    /// За що взялися в точці at: ручка, сам об'єкт, середина вибраного або порожнє місце.
    fn grab(&self, o: &mut Opened, v: &View, r: Rect, at: Pos2, shift: bool, inner: bool) -> Drag {
        let from = to_doc(v, r, at);
        let bounds = |o: &Opened| o.summary.as_ref().and_then(|s| s.bounds);
        if let Some(bounds) = bounds(o)
            && let Some(grip) = grip_at(v, r, &bounds, at)
        {
            return Drag::Edit(Grab { grip, from, bounds });
        }
        let hit = o.scene.pick(o.doc(), &o.visible, from, REACH / v.zoom);
        if hit.is_some_and(|i| o.selected.binary_search(&i).is_err() || inner && o.whole_group(i)) {
            o.click(hit, shift, inner);
        }
        match bounds(o) {
            Some(bounds) if hit.is_some() || !shift && bounds.contains(from, 0.0) => {
                let own = o.scene.snap(o.doc(), &o.visible, o.selected.iter().copied(), from, SNAP / v.zoom).filter(|_| self.set.snaps);
                Drag::Edit(Grab { grip: Grip::Move(own.map(|s| s.0)), from, bounds })
            }
            _ => Drag::Box(from),
        }
    }

    /// Повертає місце курсора на кресленні й саме полотно — для меню.
    fn view(&self, r: Rect, resp: &egui::Response, o: &mut Opened) -> View {
        let (w, h) = (r.width() as f64, r.height() as f64);
        if resp.double_clicked_by(PointerButton::Middle) {
            o.view = None;
        }
        o.focus.take().map(|b| View::fit(b, w, h)).or(o.view).unwrap_or_else(|| View::fit(o.whole(&self.set.desk), w, h))
    }

    /// Полотно без правки: лише рух і масштаб. films — що малювати замість креслення; None — саме креслення.
    pub fn watch(&mut self, ui: &mut egui::Ui, o: &mut Opened, films: Option<Vec<Film>>) -> (egui::Painter, Rect, View) {
        let (r, resp) = ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
        #[cfg(test)]
        (self.area = Some(r));
        let mut v = self.view(r, &resp, o);
        travel(ui, r, &resp, &mut v, resp.dragged_by(PointerButton::Middle) || resp.dragged_by(PointerButton::Primary));
        o.view = Some(v);
        let (p, painter) = (theme::of(ui), ui.painter().with_clip_rect(r));
        painter.rect_filled(r, 0.0, p.canvas);
        table(&painter, &v, r, &self.set.desk, p, true);
        table(&painter, &v, r, &self.set.desk, p, false);
        match films {
            None => self.drawing(&painter, r, &v, o, Overlay::None, None),
            Some(films) => {
                let (sx, sy) = (2.0 * v.zoom / r.width() as f64, 2.0 * v.zoom / r.height() as f64);
                let batch = |f: Film| {
                    let shift = f.mesh.origin - v.center;
                    Batch { place: [sx, sy, shift.x * sx, shift.y * sy].map(|n| n as f32), turn: [1.0, 0.0, 0.0, 1.0], look: f.look, draws: f.draws, mesh: f.mesh }
                };
                self.paint(&painter, r, films.into_iter().map(batch).collect());
            }
        }
        (painter, r, v)
    }

    pub fn show(&mut self, ui: &mut egui::Ui, o: &mut Opened, tool: Tool, overlay: Overlay) -> (Option<Pt>, egui::Response) {
        let (r, resp) = ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
        #[cfg(test)]
        (self.area = Some(r));
        let mut v = self.view(r, &resp, o);

        // пробіл у вписаному розмірі розділяє числа
        let space = self.draft.typed.is_empty() && !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_down(Key::Space));
        let hand = tool == Tool::Hand || space;
        // Ctrl бере один об'єкт усередині групи
        let (shift, inner) = ui.input(|i| (i.modifiers.shift, i.modifiers.command));
        if resp.drag_started_by(PointerButton::Primary)
            && !hand
            && let Some(at) = ui.input(|i| i.pointer.press_origin())
        {
            let p = to_doc(&v, r, at);
            self.drag = Some(match tool {
                Tool::Select => self.grab(o, &v, r, at, shift, inner),
                Tool::Node => self.grab_node(o, &v, r, at, shift),
                Tool::Knife => {
                    self.blade = self.blade.or(Some(self.aim(o, &v, tool, p, false).0));
                    Drag::Blade(at)
                }
                Tool::Trim | Tool::Text => Drag::Draw(None),
                Tool::Ruler => {
                    self.ruler = None;
                    self.ruler = Some((self.aim(o, &v, tool, p, false).0, None));
                    Drag::Ruler
                }
                _ => {
                    let first = self.draft.points.is_empty();
                    if first {
                        self.place(o, tool, self.aim(o, &v, tool, p, false).0, v.zoom);
                    }
                    Drag::Draw(first.then_some(at))
                }
            });
        }
        let panning = resp.dragged_by(PointerButton::Middle) || hand && self.drag.is_none() && resp.dragged_by(PointerButton::Primary);
        travel(ui, r, &resp, &mut v, panning);
        o.view = Some(v);

        let place = resp.interact_pointer_pos().or(resp.hover_pos());
        let pointer = place.map(|p| to_doc(&v, r, p));
        let aimed = pointer.filter(|_| (matches!(tool, Tool::Ruler | Tool::Text | Tool::Knife) || tool.draws()) && !hand).map(|p| self.aim(o, &v, tool, p, shift));
        let (mut change, mut mark) = (None, None);
        if let (Some(Drag::Edit(g)), Some(p)) = (&self.drag, pointer) {
            let node = |d: Pt| if self.set.snaps { grid_node(d, self.set.step, REACH / v.zoom).unwrap_or(d) } else { d };
            let (c, at) = g.change(p, shift, |p| self.snap(o, &v, tool, p, true), node);
            (change, mark) = (Some((c, g.bounds)), at);
        }
        if let (Some(Drag::Node { i, from, press }), Some(p)) = (&self.drag, pointer) {
            let (q, kind) = self.snap(o, &v, tool, *from + (p - *press), true);
            let to = if shift { every15(*from, q) } else { q };
            mark = kind.map(|k| (q, k)).filter(|_| to == q);
            self.nodes.preview = self.nodes.moved(o, *i, to);
        }
        if resp.drag_stopped_by(PointerButton::Primary)
            && let (Some(drag), Some(b)) = (self.drag.take(), pointer)
        {
            match (drag, aimed) {
                (Drag::Box(a), _) => o.select_box(Bounds { min: a, max: a }.with(b), b.x < a.x, shift),
                (Drag::Ruler, Some((b, _))) => self.ruler.iter_mut().for_each(|m| m.1 = Some(b)),
                (Drag::Edit(_), _) => {
                    if let Some((c, _)) = change.take() {
                        o.edit(c.apply(o.doc(), &o.selected));
                    }
                }
                (Drag::Node { .. }, _) => {
                    if let Some(s) = self.nodes.preview.take() {
                        self.nodes.put(o, s);
                    }
                }
                (Drag::NodeBox(a), _) if self.nodes.object().is_some() => self.nodes.pick_box(a, b, shift),
                (Drag::NodeBox(a), _) => o.select_box(Bounds { min: a, max: a }.with(b), b.x < a.x, shift),
                (Drag::Blade(from), Some((b, _))) => {
                    // коротке перетягування — це клік: другу точку вкажуть далі
                    if place.is_some_and(|at| at.distance(from) >= REACH as f32)
                        && let Some(a) = self.blade.take()
                    {
                        slice(o, a, b);
                    }
                }
                (Drag::Draw(_), Some((b, _))) if tool == Tool::Text => self.text_at = Some(b),
                (Drag::Draw(first), Some((b, _))) => {
                    // довге натискання на місці — це клік, а не фігура
                    let still = place.zip(first).is_some_and(|(a, b)| a.distance(b) < REACH as f32);
                    if !still {
                        self.place(o, tool, b, v.zoom);
                    }
                }
                _ => {}
            }
        }
        if resp.clicked()
            && !hand
            && let Some(p) = pointer
        {
            // подвійний клік одразу після попередньої вершини egui вважає потрійним
            let again = resp.double_clicked() || resp.triple_clicked();
            match (tool, &mut self.ruler, aimed) {
                (Tool::Ruler, Some(m @ (_, None)), Some((b, _))) => m.1 = Some(b),
                (Tool::Ruler, m, Some((a, _))) => *m = Some((a, None)),
                (Tool::Select, ..) if place.zip(o.summary.as_ref().and_then(|s| s.bounds)).is_some_and(|(at, b)| grip_at(&v, r, &b, at).is_some()) => {}
                (Tool::Select, ..) => {
                    let hit = o.scene.pick(o.doc(), &o.visible, p, REACH / v.zoom);
                    o.click(hit, shift, inner);
                }
                (Tool::Node, ..) => {
                    if let Some(at) = place {
                        self.nodes.sync(o);
                        self.click_node(o, &v, r, at, shift, again);
                    }
                }
                (Tool::Knife, _, Some((b, _))) => match self.blade.take() {
                    Some(a) => slice(o, a, b),
                    None => self.blade = Some(b),
                },
                (Tool::Text, _, Some((b, _))) => self.text_at = Some(b),
                (Tool::Trim, ..) => {
                    if let Some(i) = o.scene.pick(o.doc(), &o.visible, p, REACH / v.zoom) {
                        cut_off(o, i, p);
                    }
                }
                // другий клік подвійного: фігуру вже закінчив перший
                _ if again && self.draft.points.is_empty() => {}
                (Tool::Polyline, _, Some((b, _))) if again && self.draft.points.last().is_some_and(|q| q.dist(b) * v.zoom < REACH) => {
                    if self.draft.points.len() > 1
                        && let Some(s) = self.draft.finish(false)
                    {
                        o.create(s);
                    }
                }
                (_, _, Some((b, _))) => self.place(o, tool, b, v.zoom),
                _ => {}
            }
        }
        if let Some((a, _)) = aimed {
            self.aim = a;
        }
        // меню стосується того, по чому клікнули
        if resp.secondary_clicked()
            && tool == Tool::Select
            && let Some(hit) = pointer.and_then(|p| o.scene.pick(o.doc(), &o.visible, p, REACH / v.zoom))
            && o.selected.binary_search(&hit).is_err()
        {
            o.click(Some(hit), false, inner);
        }
        let picked = o.summary.as_ref().and_then(|s| s.bounds).filter(|_| tool == Tool::Select);
        if resp.hovered() || resp.dragged() {
            let grip = match (&self.drag, picked, resp.hover_pos()) {
                (Some(Drag::Edit(g)), ..) => Some(g.grip),
                (None, Some(b), Some(at)) => grip_at(&v, r, &b, at),
                _ => None,
            };
            ui.ctx().set_cursor_icon(match grip {
                _ if panning => CursorIcon::Grabbing,
                _ if hand => CursorIcon::Grab,
                _ if tool == Tool::Node => CursorIcon::Default,
                _ if tool != Tool::Select => CursorIcon::Crosshair,
                Some(Grip::Move(_)) => CursorIcon::Move,
                Some(Grip::Turn) => CursorIcon::Alias,
                Some(Grip::Size(0, _)) => CursorIcon::ResizeVertical,
                Some(Grip::Size(_, 0)) => CursorIcon::ResizeHorizontal,
                Some(Grip::Size(x, y)) if x == y => CursorIcon::ResizeNeSw,
                Some(Grip::Size(..)) => CursorIcon::ResizeNwSe,
                None => CursorIcon::Default,
            });
        }

        let p = theme::of(ui);
        let painter = ui.painter_at(r);
        painter.rect_filled(r, 0.0, p.canvas);
        let desk = self.set.desk;
        table(&painter, &v, r, &desk, p, true);
        // поза столом верстата сітка лише заважає
        let area = if desk.show { on_screen(&v, r, &desk).intersect(r) } else { r };
        grid(&painter, &v, r, area, p, self.set.step);
        table(&painter, &v, r, &desk, p, false);
        sheets(&painter, &v, r, o, p);
        self.drawing(&painter, r, &v, o, overlay, change.map(|c| c.0.affine()));
        if overlay == Overlay::Problems
            && let Some(at) = o.check.as_ref().and_then(|c| c.focused.map(|i| c.problems[i].at))
        {
            painter.circle_stroke(to_screen(&v, r, at), 13.0, Stroke::new(2.0, p.accent));
        }
        if overlay == Overlay::Parts && o.split_ready() {
            labels(&painter, &v, r, o, p);
        }
        match (&self.drag, picked) {
            (Some(Drag::Box(a)), _) => {
                if let Some(b) = pointer {
                    frame(&painter, Rect::from_two_pos(to_screen(&v, r, *a), to_screen(&v, r, b)), b.x < a.x, p);
                }
            }
            (None, Some(b)) if !hand => handles(&painter, &v, r, &b, p),
            _ => {}
        }
        if let Some((c, b)) = &change {
            moved(&painter, &v, r, c, b, p);
        }
        if let Some((at, kind)) = mark.or(aimed.and_then(|(q, kind)| kind.map(|k| (q, k)))) {
            snapped(&painter, to_screen(&v, r, at), kind, p);
        }
        if let Some((a, b)) = self.ruler
            && let Some(b) = b.or(aimed.map(|s| s.0))
        {
            measure(&painter, &v, r, a, b, p);
        }
        if tool.draws() {
            self.sketch(&painter, &v, r, tool, p);
        }
        if tool == Tool::Node {
            self.nodes.sync(o);
            self.draw_nodes(&painter, &v, r, p);
            if let (Some(Drag::NodeBox(a)), Some(b)) = (&self.drag, pointer) {
                frame(&painter, Rect::from_two_pos(to_screen(&v, r, *a), to_screen(&v, r, b)), false, p);
            }
        }
        if let (Some(a), Some((b, _))) = (self.blade, aimed) {
            measure(&painter, &v, r, a, b, p);
        }
        (aimed.map(|a| a.0).or(resp.hover_pos().map(|c| to_doc(&v, r, c))), resp)
    }

    fn draw_nodes(&self, painter: &egui::Painter, v: &View, r: Rect, p: &Palette) {
        let to = |q: Pt| to_screen(v, r, q);
        let new = self.nodes.preview.as_ref().map(nodes);
        let list: &[Node] = new.as_deref().unwrap_or(&self.nodes.list);
        if let Some(s) = &self.nodes.preview {
            painter.add(egui::Shape::line(s.flatten(0.2 / v.zoom).into_iter().map(to).collect(), Stroke::new(2.0, p.accent)));
        }
        let shown: Vec<_> = self.nodes.shown(list, r, to).collect();
        // керівна точка з'єднана з сусіднім вузлом, а між двома керівними лінія не потрібна
        let line = Stroke::new(1.0, p.weak);
        for &(i, at, _) in shown.iter().filter(|n| n.2 == NodeKind::Handle) {
            let near = [i.checked_sub(1), Some(i + 1)].into_iter().flatten().filter_map(|j| list.get(j)).filter(|n| n.kind != NodeKind::Handle);
            near.for_each(|n| {
                painter.line_segment([at, to(n.p)], line);
            });
        }
        for (i, at, kind) in shown {
            let on = self.nodes.ids.contains(&i);
            let (fill, line) = (if on { p.accent } else { p.canvas }, Stroke::new(1.5, p.accent));
            match kind {
                NodeKind::End | NodeKind::Vertex | NodeKind::Axis | NodeKind::Radius => {
                    painter.rect(Rect::from_center_size(at, Vec2::splat(8.0)), 0.0, fill, line, StrokeKind::Middle)
                }
                NodeKind::Handle | NodeKind::Center => painter.circle(at, 4.0, fill, line),
                NodeKind::Mid => painter.circle(at, 3.0, fill, Stroke::new(1.0, p.accent.gamma_multiply(0.7))),
            };
        }
    }

    /// Недомальована фігура, її вершини й розміри біля курсора.
    fn sketch(&self, painter: &egui::Painter, v: &View, r: Rect, tool: Tool, p: &Palette) {
        if let Some(s) = self.draft.figure(tool, &self.set, self.aim) {
            let line = s.flatten(0.2 / v.zoom).into_iter().map(|q| to_screen(v, r, q)).collect();
            painter.add(egui::Shape::line(line, Stroke::new(2.0, p.accent)));
        }
        for &q in &self.draft.points {
            painter.circle_filled(to_screen(v, r, q), 3.0, p.accent);
        }
        let size = self.draft.label(tool, &self.set, self.aim);
        let text = match (self.draft.typed.as_str(), size) {
            ("", None) => return,
            ("", Some(s)) => s,
            (typed, s) => format!("{typed}|   {}", s.unwrap_or(tr("так не вийде").into())),
        };
        plate(painter, to_screen(v, r, self.aim) + vec2(24.0, 34.0), Align2::LEFT_CENTER, text, 14.0, p, p.accent);
    }

    fn drawing(&self, painter: &egui::Painter, r: Rect, v: &View, o: &mut Opened, overlay: Overlay, moved: Option<Affine>) {
        let p = theme::palette(painter.ctx().global_style().visuals.dark_mode);
        let size = (r.width() as f64, r.height() as f64);
        let tinted = overlay == Overlay::Parts && o.split_ready();
        let base: Vec<Color32> = if tinted {
            (0..=PARTS).map(|i| if i < PARTS { p.part(i) } else { p.weak.gamma_multiply(0.7) }).collect()
        } else {
            o.doc().layers.iter().zip(&o.visible).map(|(l, on)| if *on { p.layer(l.color) } else { Color32::TRANSPARENT }).collect()
        };
        // виправне — червоне, решта — приглушене
        let dots = vec![p.bad, p.bad, p.bad, p.weak, p.weak];
        // тисячі позначок «до відома» закрили б креслення: покажуться, коли наблизити
        const MAX_NOTES: i32 = 2000;
        // поки тягнуть вузол, стара форма лишається приглушеною
        let marked = if self.nodes.preview.is_some() { p.weak } else { p.accent };
        let looks = [(base, Look::Lines), (vec![marked], Look::Thick), (dots, Look::Dots(9.0))];
        let batch = |(l, (colors, look)): (Option<&crate::scene::Layered>, (Vec<Color32>, Look))| {
            let Some(l) = l else { return Batch { mesh: Arc::default(), place: [0.0; 4], turn: [0.0; 4], draws: vec![], look } };
            // вибране, яке тягнуть, зсуває шейдер: сітка лишається тією самою
            let m = moved.filter(|_| look == Look::Thick).unwrap_or(Affine::IDENTITY);
            let shift = m.apply(l.mesh.origin) - v.center;
            let (sx, sy) = (2.0 * v.zoom / size.0, 2.0 * v.zoom / size.1);
            let mut draws: Vec<_> = colors.into_iter().zip(l.mesh.groups.iter().copied()).filter(|(c, g)| *c != Color32::TRANSPARENT && g.1 > 0).collect();
            if matches!(look, Look::Dots(_)) {
                draws.retain(|(c, g)| *c != p.weak || g.1 <= MAX_NOTES);
                draws.reverse(); // найважливіше — зверху
            }
            // багато вибраного видно й тонкою лінією, а чотири проходи загальмували б стару відеокарту
            let look = if look == Look::Thick && l.mesh.points.len() > 100_000 { Look::Lines } else { look };
            Batch { mesh: l.mesh.clone(), place: [sx, sy, shift.x * sx, shift.y * sy].map(|n| n as f32), turn: [m.a, m.b, m.c, m.d].map(|n| n as f32), draws, look }
        };
        let batches: Vec<Batch> = o.update(v, size, tinted, overlay == Overlay::Problems).into_iter().zip(looks).map(batch).collect();
        self.paint(painter, r, batches);
    }

    fn paint(&self, painter: &egui::Painter, r: Rect, batches: Vec<Batch>) {
        let gpu = self.gpu.clone();
        let paint = move |info: egui::PaintCallbackInfo, p: &eframe::egui_glow::Painter| {
            let gl = p.gl();
            let mut gpu = gpu.lock().unwrap();
            // SAFETY: контекст поточний під час виклику, об'єкти створено в ньому ж
            if let Ok(g) = gpu.get_or_insert_with(|| unsafe { Gpu::new(gl, 3) }) {
                unsafe { g.draw(gl, &batches, info.pixels_per_point) }
            }
        };
        painter.add(egui::PaintCallback { rect: r, callback: Arc::new(eframe::egui_glow::CallbackFn::new(paint)) });
    }
}

/// Рамка вибору: суцільна — лише цілі об'єкти, пунктирна — і зачеплені.
fn frame(painter: &egui::Painter, f: Rect, cross: bool, p: &Palette) {
    painter.rect_filled(f, 0.0, p.accent.gamma_multiply(0.12));
    let line = Stroke::new(1.0, p.accent);
    if cross {
        let corners = [f.left_top(), f.right_top(), f.right_bottom(), f.left_bottom(), f.left_top()];
        painter.extend(egui::Shape::dashed_line(&corners, line, 6.0, 4.0));
    } else {
        painter.rect_stroke(f, 0.0, line, StrokeKind::Middle);
    }
}

/// Напис на підкладці, щоб читався поверх ліній.
pub fn plate(painter: &egui::Painter, at: Pos2, align: Align2, text: String, points: f32, p: &Palette, border: Color32) {
    let g = painter.layout_no_wrap(text, FontId::proportional(points), p.text);
    let r = align.anchor_size(at, g.size() + vec2(12.0, 6.0));
    painter.rect(r, 5.0, p.panel, Stroke::new(1.0, border), StrokeKind::Outside);
    painter.galley(r.min + vec2(6.0, 3.0), g, p.text);
}

fn measure(painter: &egui::Painter, v: &View, r: Rect, a: Pt, b: Pt, p: &Palette) {
    let (s, e) = (to_screen(v, r, a), to_screen(v, r, b));
    painter.line_segment([s, e], Stroke::new(2.0, p.accent));
    painter.circle_filled(s, 3.5, p.accent);
    painter.circle_filled(e, 3.5, p.accent);
    let d = b - a;
    let mid = s + (e - s) * 0.5;
    // напис збоку від лінії, щоб її не закривати
    let side = if (e - s).length() > 1.0 { (e - s).normalized().rot90() } else { vec2(0.0, 1.0) };
    let side = if side.y > 0.0 { -side } else { side };
    plate(painter, mid + side * vec2(110.0, 30.0), Align2::CENTER_CENTER, tf!("{} мм   ΔX {}   ΔY {}", num(d.len()), num(d.x.abs()), num(d.y.abs())), 14.0, p, p.accent);
}

/// Рамки аркушів останньої розкладки.
fn sheets(painter: &egui::Painter, v: &View, r: Rect, o: &Opened, p: &Palette) {
    let Some(l) = &o.laid.layout else { return };
    let see = v.region(r.width() as f64, r.height() as f64, 1.0);
    for (i, (b, s)) in l.sheets.iter().enumerate().filter(|(_, (b, _))| touches(*b, see)) {
        let f = Rect::from_two_pos(to_screen(v, r, b.min), to_screen(v, r, b.max));
        painter.rect_stroke(f, 0.0, Stroke::new(1.5, p.weak), StrokeKind::Outside);
        if f.width() > 90.0 {
            let fill = if o.laid.fresh { format!(": {} %", percent(s.fill)) } else { String::new() };
            painter.text(f.left_top() - vec2(0.0, 5.0), Align2::LEFT_BOTTOM, tf!("Аркуш {}{}", i + 1, fill), FontId::proportional(13.0), p.weak);
        }
    }
}

fn labels(painter: &egui::Painter, v: &View, r: Rect, o: &Opened, p: &Palette) {
    let Some(s) = &o.split else { return };
    let see = v.region(r.width() as f64, r.height() as f64, 1.0);
    let big = |b: &Bounds| (b.width().min(b.height()) * v.zoom) > 26.0 && inside(Bounds { min: b.center(), max: b.center() }, see);
    for (i, part) in s.parts.parts.iter().enumerate().filter(|(_, part)| big(&part.bounds)).take(MAX_LABELS) {
        plate(painter, to_screen(v, r, part.bounds.center()), Align2::CENTER_CENTER, (i + 1).to_string(), 13.0, p, p.part(i));
    }
}

/// Рамка навколо вибраного на екрані.
fn around(v: &View, r: Rect, b: &Bounds) -> Rect {
    Rect::from_two_pos(to_screen(v, r, b.min), to_screen(v, r, b.max)).expand(OUTSET)
}

/// Ручки й місця для них. На короткій стороні середньої ручки немає, щоб не тіснилися.
fn grips(f: Rect) -> impl Iterator<Item = (Grip, Pos2)> {
    let sides = (-1..=1).flat_map(|x| (-1..=1).map(move |y| (x, y))).filter(move |&(x, y)| match (x, y) {
        (0, 0) => false,
        (0, _) => f.width() > 40.0,
        (_, 0) => f.height() > 40.0,
        _ => true,
    });
    let at = move |x: i8, y: i8| f.center() + vec2(f.width() * x as f32, f.height() * -y as f32) * 0.5;
    sides.map(move |(x, y)| (Grip::Size(x, y), at(x, y))).chain([(Grip::Turn, at(0, 1) - vec2(0.0, 24.0))])
}

fn grip_at(v: &View, r: Rect, b: &Bounds, at: Pos2) -> Option<Grip> {
    grips(around(v, r, b)).map(|(g, q)| (g, q.distance(at))).filter(|g| g.1 <= REACH as f32).min_by(|a, b| a.1.total_cmp(&b.1)).map(|g| g.0)
}

fn handles(painter: &egui::Painter, v: &View, r: Rect, b: &Bounds, p: &Palette) {
    let (f, line) = (around(v, r, b), Stroke::new(1.0, p.accent));
    painter.rect_stroke(f, 0.0, Stroke::new(1.0, p.accent.gamma_multiply(0.5)), StrokeKind::Middle);
    painter.line_segment([f.center_top(), f.center_top() - vec2(0.0, 24.0)], line);
    for (g, at) in grips(f) {
        if g == Grip::Turn {
            painter.circle(at, 5.0, p.canvas, Stroke::new(1.5, p.accent));
        } else {
            painter.rect(Rect::from_center_size(at, Vec2::splat(8.0)), 0.0, p.canvas, Stroke::new(1.5, p.accent), StrokeKind::Middle);
        }
    }
}

/// Габарит вибраного на новому місці й числа біля нього.
fn moved(painter: &egui::Painter, v: &View, r: Rect, c: &Change, b: &Bounds, p: &Palette) {
    let m = c.affine();
    let corners = [b.min, pt(b.max.x, b.min.y), b.max, pt(b.min.x, b.max.y), b.min].map(|q| to_screen(v, r, m.apply(q)));
    painter.extend(egui::Shape::dashed_line(&corners, Stroke::new(1.0, p.accent), 6.0, 4.0));
    let low = Rect::from_points(&corners).center_bottom();
    // напис лишається на екрані, навіть коли вибране більше за нього
    let at = r.shrink2(vec2(90.0, 20.0)).clamp(low + vec2(0.0, 22.0));
    plate(painter, at, Align2::CENTER_CENTER, c.label(b), 14.0, p, p.accent);
}

/// Позначка прилипання: квадрат — кінець, трикутник — середина, кружок — центр, ромб — край поля, хрестик — сітка.
fn snapped(painter: &egui::Painter, c: Pos2, kind: Snap, p: &Palette) {
    let line = Stroke::new(2.0, p.accent);
    match kind {
        Snap::End => painter.rect_stroke(Rect::from_center_size(c, Vec2::splat(10.0)), 0.0, line, StrokeKind::Middle),
        Snap::Center => painter.circle_stroke(c, 6.0, line),
        Snap::Edge => painter.add(egui::Shape::closed_line(vec![c + vec2(-6.0, 0.0), c + vec2(0.0, 6.0), c + vec2(6.0, 0.0), c + vec2(0.0, -6.0)], line)),
        Snap::Mid => painter.add(egui::Shape::closed_line(vec![c + vec2(-6.0, 5.0), c + vec2(6.0, 5.0), c + vec2(0.0, -6.0)], line)),
        Snap::Grid => {
            painter.line_segment([c - vec2(5.0, 0.0), c + vec2(5.0, 0.0)], line);
            painter.line_segment([c - vec2(0.0, 5.0), c + vec2(0.0, 5.0)], line)
        }
    };
}

fn on_screen(v: &View, r: Rect, d: &Desk) -> Rect {
    Rect::from_two_pos(to_screen(v, r, d.bounds().min), to_screen(v, r, d.bounds().max))
}

/// Робоче поле: спершу тло поза ним, а над сіткою — рамка й розмір.
fn table(painter: &egui::Painter, v: &View, r: Rect, d: &Desk, p: &Palette, back: bool) {
    if !d.show {
        return;
    }
    let f = on_screen(v, r, d);
    if back {
        painter.rect_filled(r, 0.0, p.outside);
        painter.rect_filled(f.intersect(r), 0.0, p.canvas);
        return;
    }
    painter.rect_stroke(f, 0.0, Stroke::new(1.5, p.weak), StrokeKind::Outside);
    painter.text(f.left_bottom() + vec2(0.0, 5.0), Align2::LEFT_TOP, size(d.width, d.height), FontId::proportional(13.0), p.weak);
}

/// Крок сітки, збільшений у 10, 100… разів, щоб між лініями було щонайменше 12 точок екрана.
fn visible_step(step: f64, v: &View) -> f64 {
    step * 10f64.powf((12.0 / (v.zoom * step)).log10().ceil().max(0.0))
}

/// Сітка в межах area й мірка в куті полотна r.
fn grid(painter: &egui::Painter, v: &View, r: Rect, area: Rect, p: &Palette, step: f64) {
    let step = visible_step(step, v);
    let (a, b) = (to_doc(v, r, area.left_bottom()), to_doc(v, r, area.right_top()));
    let lines = |from: f64, to: f64| ((from / step).ceil() as i64..=(to / step).floor() as i64).map(|n| n as f64);
    // спершу дрібні, щоб не різали великих
    for (level, color) in p.grid.into_iter().enumerate() {
        let mine = |n: &f64| level == if *n == 0.0 { 2 } else { usize::from(n % 10.0 == 0.0) };
        let line = Stroke::new(1.0, color);
        for n in lines(a.x, b.x).filter(mine) {
            painter.vline(to_screen(v, r, pt(n * step, 0.0)).x, area.y_range(), line);
        }
        for n in lines(a.y, b.y).filter(mine) {
            painter.hline(area.x_range(), to_screen(v, r, pt(0.0, n * step)).y, line);
        }
    }
    // мірка: 1, 10, 100… мм завдовжки від 20 до 200 точок екрана
    let mm = 10f64.powf((200.0 / v.zoom).log10().floor());
    let len = (mm * v.zoom) as f32;
    let at = r.left_bottom() + vec2(16.0, -16.0);
    painter.line_segment([at, at + vec2(len, 0.0)], Stroke::new(2.0, p.weak));
    painter.text(at + vec2(0.0, -6.0), Align2::LEFT_BOTTOM, tf!("{} мм", num(mm)), FontId::proportional(13.0), p.weak);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::opened::tests::opened;
    use eframe::egui::{Context, Event, RawInput};

    /// Справжні події миші без вікна й відеокарти. Масштаб: 2 точки на мм, центр — (100, 0) мм.
    struct Mouse {
        ctx: Context,
        canvas: Canvas,
        o: Opened,
        tool: Tool,
        shift: bool,
        time: f64,
    }

    const AREA: Rect = Rect { min: pos2(0.0, 0.0), max: pos2(800.0, 600.0) };

    impl Mouse {
        fn new(tool: Tool) -> Mouse {
            let mut o = opened();
            o.view = Some(View { center: pt(100.0, 0.0), zoom: 2.0 });
            let mut m = Mouse { ctx: Context::default(), canvas: Canvas::default(), o, tool, shift: false, time: 0.0 };
            m.frame(vec![]);
            m
        }
        fn frame(&mut self, events: Vec<Event>) {
            self.time += 0.1;
            let modifiers = Modifiers { shift: self.shift, ..Default::default() };
            let mut events = events;
            events.insert(0, Event::ModifiersChanged(modifiers));
            let input = RawInput { screen_rect: Some(AREA), time: Some(self.time), events, ..Default::default() };
            let (canvas, o, tool) = (&mut self.canvas, &mut self.o, self.tool);
            let mut out = self.ctx.run_ui(input, |ui| {
                canvas.show(ui, o, tool, Overlay::None);
            });
            out.textures_delta.clear();
        }
        fn at(&self, p: Pt) -> Pos2 {
            to_screen(&View { center: pt(100.0, 0.0), zoom: 2.0 }, AREA, p)
        }
        fn button(&mut self, pos: Pos2, button: PointerButton, pressed: bool) {
            let modifiers = Modifiers { shift: self.shift, ..Default::default() };
            self.frame(vec![Event::PointerButton { pos, button, pressed, modifiers }]);
        }
        fn drag(&mut self, a: Pt, b: Pt, button: PointerButton) {
            let (a, b) = (self.at(a), self.at(b));
            self.frame(vec![Event::PointerMoved(a)]);
            self.button(a, button, true);
            self.frame(vec![Event::PointerMoved(a + (b - a) * 0.5)]);
            self.frame(vec![Event::PointerMoved(b)]);
            self.button(b, button, false);
        }
        fn click(&mut self, p: Pt) {
            let p = self.at(p);
            self.frame(vec![Event::PointerMoved(p)]);
            self.button(p, PointerButton::Primary, true);
            self.button(p, PointerButton::Primary, false);
        }
    }

    #[test]
    fn click_and_shift_click() {
        let mut m = Mouse::new(Tool::Select);
        m.click(pt(10.0, 0.0));
        assert_eq!(m.o.selected, [0]);
        m.shift = true;
        m.click(pt(110.0, 0.0));
        assert_eq!(m.o.selected, [0, 1]);
        m.shift = false;
        m.click(pt(50.0, 50.0));
        assert!(m.o.selected.is_empty());
    }

    #[test]
    fn box_direction_decides() {
        let mut m = Mouse::new(Tool::Select);
        let (a, b) = (pt(-20.0, 30.0), pt(105.0, -30.0));
        m.drag(a, b, PointerButton::Primary);
        assert_eq!(m.o.selected, [0], "зліва направо — лише цілі");
        m.drag(b, a, PointerButton::Primary);
        assert_eq!(m.o.selected, [0, 1], "справа наліво — і зачеплені");
        assert_eq!(m.o.view.unwrap().center, pt(100.0, 0.0), "рамка не рухає полотна");
    }

    #[test]
    fn panning() {
        let space = |pressed| Event::Key { key: Key::Space, physical_key: Some(Key::Space), pressed, repeat: false, modifiers: Modifiers::NONE };
        for (tool, button, hold) in [(Tool::Select, PointerButton::Middle, false), (Tool::Hand, PointerButton::Primary, false), (Tool::Select, PointerButton::Primary, true)] {
            let mut m = Mouse::new(tool);
            if hold {
                m.frame(vec![space(true)]);
            }
            m.drag(pt(0.0, 0.0), pt(30.0, -20.0), button);
            let c = m.o.view.unwrap().center;
            assert!(c.dist(pt(70.0, 20.0)) < 1e-3, "{tool:?} {button:?}: {c:?}");
            assert!(m.o.selected.is_empty());
        }
    }

    #[test]
    fn ruler_by_clicks_and_by_drag() {
        let mut m = Mouse::new(Tool::Ruler);
        m.click(pt(1.0, 1.0));
        assert_eq!(m.canvas.ruler, Some((pt(0.0, 0.0), None)), "прилипає до центра");
        m.click(pt(99.0, -1.0));
        assert_eq!(m.canvas.ruler, Some((pt(0.0, 0.0), Some(pt(100.0, 0.0)))));
        m.drag(pt(101.0, 0.0), pt(199.0, 1.0), PointerButton::Primary);
        assert_eq!(m.canvas.ruler, Some((pt(100.0, 0.0), Some(pt(200.0, 0.0)))));
        m.click(pt(23.0, 41.0));
        m.click(pt(76.5, 40.5));
        assert_eq!(m.canvas.ruler, Some((pt(23.0, 41.0), Some(pt(76.5, 40.5)))), "до сітки, якої не видно, вимір не округлюється");
        assert!(m.canvas.cancel() && !m.canvas.cancel() && m.o.selected.is_empty());
    }
}
