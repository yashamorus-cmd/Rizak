//! Правка вузлів вибраного об'єкта, ніж і обрізка.
use crate::opened::Opened;
use eframe::egui::{Pos2, Rect};
use rizak_core::{
    Document, Edited, Node, NodeKind, Pt, Shape, break_node, chamfer, close_path, delete_node, fillet, insert_node, knife, move_node, move_nodes, nearest, nodes, replace,
    set_start, tf, tr, trim,
};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum NodeAct {
    Delete,
    Break,
    /// Звідси верстат почне різати замкнений контур.
    Start,
    Close,
    Fillet,
    Chamfer,
}

/// Вузли єдиного вибраного об'єкта й ті з них, що вибрані.
#[derive(Default)]
pub struct NodeEdit {
    doc: Option<Arc<Document>>,
    object: Option<usize>,
    pub list: Vec<Node>,
    pub ids: Vec<usize>,
    /// Фігура, якою вона стане, коли відпустять мишку.
    pub preview: Option<Shape>,
}

/// Коротший на екрані відрізок не показує вузла посередині.
const SHORT: f32 = 26.0;
/// Більше вузлів на екрані лише зіллються.
const MANY: usize = 4000;

impl NodeEdit {
    /// Наздоганяє креслення й вибір; якщо вони змінилися без нас — вузли більше не вибрані.
    pub fn sync(&mut self, o: &Opened) {
        let object = if let [i] = o.selected[..] { Some(i) } else { None };
        if object != self.object || !self.doc.as_ref().is_some_and(|d| Arc::ptr_eq(d, o.doc())) {
            self.ids.clear();
            self.load(o, object);
        }
    }
    fn load(&mut self, o: &Opened, object: Option<usize>) {
        self.list = object.map(|i| nodes(&o.doc().objects[i].shape)).unwrap_or_default();
        (self.doc, self.object, self.preview) = (Some(o.doc().clone()), object, None);
        let n = self.list.len();
        self.ids.retain(|&i| i < n);
    }
    fn shape<'a>(&self, o: &'a Opened) -> Option<&'a Shape> {
        self.object.and_then(|i| o.doc().objects.get(i)).map(|o| &o.shape)
    }
    pub fn object(&self) -> Option<usize> {
        self.object
    }
    pub fn clear(&mut self) -> bool {
        self.preview = None;
        !std::mem::take(&mut self.ids).is_empty()
    }

    /// Вузли, які видно на екрані.
    pub fn shown<'a>(&self, list: &'a [Node], area: Rect, to: impl Fn(Pt) -> Pos2 + 'a) -> impl Iterator<Item = (usize, Pos2, NodeKind)> + 'a {
        let mids = list.iter().position(|n| n.kind == NodeKind::Mid).unwrap_or(list.len());
        let area = area.expand(8.0);
        let seen = move |(i, n): (usize, &Node)| {
            let at = to(n.p);
            let wide = || to(list[i - mids].p).distance(to(list[(i - mids + 1) % mids].p)) >= SHORT;
            (area.contains(at) && (n.kind != NodeKind::Mid || wide())).then_some((i, at, n.kind))
        };
        list.iter().enumerate().filter_map(seen).take(MANY)
    }
    /// Вузол під курсором; вершина важливіша за середину поруч.
    pub fn hit(&self, area: Rect, to: impl Fn(Pt) -> Pos2, at: Pos2, reach: f32) -> Option<usize> {
        let far = |(i, q, kind): (usize, Pos2, NodeKind)| (i, q.distance(at), kind);
        let near = self.shown(&self.list, area, to).map(far).filter(|n| n.1 <= reach);
        near.min_by(|a, b| (a.2 == NodeKind::Mid, a.1).partial_cmp(&(b.2 == NodeKind::Mid, b.1)).unwrap_or(std::cmp::Ordering::Equal)).map(|n| n.0)
    }
    /// Можна вибрати кілька й рухати разом.
    fn joins(&self, i: usize) -> bool {
        self.list.get(i).is_some_and(|n| matches!(n.kind, NodeKind::End | NodeKind::Vertex | NodeKind::Handle))
    }
    pub fn pick(&mut self, i: usize, add: bool) {
        if !add || !self.joins(i) {
            self.ids = vec![i];
        } else if let Some(k) = self.ids.iter().position(|&j| j == i) {
            self.ids.remove(k);
        } else {
            self.ids.push(i);
            self.ids = self.ids.iter().copied().filter(|&i| self.joins(i)).collect();
        }
    }
    /// Вершини в рамці.
    pub fn pick_box(&mut self, a: Pt, b: Pt, add: bool) {
        let within = |p: Pt| p.x >= a.x.min(b.x) && p.x <= a.x.max(b.x) && p.y >= a.y.min(b.y) && p.y <= a.y.max(b.y);
        if !add {
            self.ids.clear();
        }
        let new: Vec<usize> = (0..self.list.len()).filter(|&i| matches!(self.list[i].kind, NodeKind::End | NodeKind::Vertex) && within(self.list[i].p)).collect();
        self.ids.extend(new);
        self.ids.sort_unstable();
        self.ids.dedup();
    }

    /// Фігура, у якої вузол i (і вибрані разом із ним) переїхав у точку to.
    pub fn moved(&self, o: &Opened, i: usize, to: Pt) -> Option<Shape> {
        let s = self.shape(o)?;
        if self.ids.len() > 1 { move_nodes(s, &self.ids, to - self.list.get(i)?.p) } else { move_node(s, i, to) }
    }
    /// Записує нову фігуру; вибрані вузли лишаються вибраними.
    pub fn put(&mut self, o: &mut Opened, s: Shape) {
        self.replace(o, vec![s]);
        self.load(o, self.object);
    }
    fn replace(&self, o: &mut Opened, s: Vec<Shape>) {
        if let Some(i) = self.object {
            o.edit(replace(o.doc(), i, s));
        }
    }
    pub fn nudge(&mut self, o: &mut Opened, by: Pt) {
        let Some(&i) = self.ids.first() else { return };
        if let Some(s) = self.moved(o, i, self.list[i].p + by) {
            self.put(o, s);
        }
    }

    /// Новий вузол там, де лінія найближча до p.
    pub fn insert(&mut self, o: &mut Opened, p: Pt) {
        let Some(s) = self.shape(o) else { return };
        let Some(hit) = nearest(s, p) else {
            o.failed = Some(tr("На еліпсах і складних кривих вузлів додати не можна.").into());
            return;
        };
        if let Some(s) = insert_node(s, hit.seg, hit.t) {
            self.ids.clear();
            self.put(o, s);
            let far = |i: &usize| self.list[*i].p.dist(hit.p);
            self.ids = (0..self.list.len()).filter(|&i| self.joins(i)).min_by(|a, b| far(a).total_cmp(&far(b))).into_iter().collect();
        }
    }

    pub fn act(&mut self, o: &mut Opened, act: NodeAct, size: f64) {
        let Some(s) = self.shape(o) else { return };
        match self.result(s, act, size) {
            Ok((shapes, warning)) => {
                self.replace(o, shapes);
                if warning.is_some() {
                    o.failed = warning;
                }
            }
            Err(e) => o.failed = Some(e),
        }
        self.sync(o);
    }
    fn result(&self, s: &Shape, act: NodeAct, size: f64) -> Result<(Vec<Shape>, Option<String>), String> {
        let mut ids: Vec<usize> = self.ids.iter().copied().filter(|&i| matches!(self.list[i].kind, NodeKind::End | NodeKind::Vertex)).collect();
        ids.sort_unstable();
        let one = || if let [i] = ids[..] { Ok(i) } else { Err(tr("Виберіть одну вершину контуру.").to_owned()) };
        let whole = |s: Option<Shape>, why: &str| s.map(|s| (vec![s], None)).ok_or(why.to_owned());
        match act {
            NodeAct::Close => whole(close_path(s), tr("Замкнути не можна: контур уже замкнений або це відрізок.")),
            NodeAct::Start => whole(set_start(s, one()?), tr("Початок різу можна вибрати лише на замкненому контурі.")),
            NodeAct::Break => break_node(s, one()?).map(|v| (v, None)).ok_or(tr("Тут розірвати не можна: це кінець лінії або крива.").into()),
            _ if ids.is_empty() => Err(tr("Виберіть вершини контуру.").into()),
            NodeAct::Delete => {
                let mut s = s.clone();
                // з кінця, щоб номери решти не зсувалися
                for &i in ids.iter().rev() {
                    match delete_node(&s, i).ok_or(tr("Цей вузол прибрати не можна."))?.pop() {
                        Some(left) => s = left,
                        None => return Ok((vec![], None)),
                    }
                }
                Ok((vec![s], None))
            }
            NodeAct::Fillet | NodeAct::Chamfer => {
                let cut = if act == NodeAct::Fillet { fillet } else { chamfer };
                let (mut s, mut done) = (s.clone(), 0);
                for &i in &ids {
                    // після кожного кута номери вершин інші, а місця решти кутів — ті самі
                    let at = nodes(&s).iter().position(|n| n.kind != NodeKind::Mid && n.p.dist(self.list[i].p) < 1e-9);
                    if let Some(new) = at.and_then(|at| cut(&s, at, size)) {
                        (s, done) = (new, done + 1);
                    }
                }
                const WHY: &str = "Кут має бути між двома прямими, а сторони — достатньо довгі.";
                match done {
                    0 => Err(tr(WHY).into()),
                    n if n < ids.len() => Ok((vec![s], Some(tf!("Зроблено кутів: {} із {}. {}", n, ids.len(), tr(WHY))))),
                    _ => Ok((vec![s], None)),
                }
            }
        }
    }
}

/// Лінія розрізу: ріже вибране, а якщо нічого не вибрано — усе видиме.
pub fn slice(o: &mut Opened, a: Pt, b: Pt) {
    let all = o.selected.is_empty();
    let sel = if all { (0..o.doc().objects.len()).filter(|&i| o.visible[o.doc().objects[i].layer]).collect() } else { o.selected.clone() };
    o.edit(knife(o.doc(), &sel, a, b));
    if all {
        // наступний розріз теж має стосуватися всього
        o.select(vec![]);
    }
}

/// Прибирає шматок об'єкта i біля точки p до найближчих перетинів із видимим.
pub fn cut_off(o: &mut Opened, i: usize, p: Pt) {
    let mut doc = (**o.doc()).clone();
    doc.layers.iter_mut().zip(&o.visible).for_each(|(l, on)| l.visible = *on);
    let layers = o.doc().layers.clone();
    o.edit(trim(&doc, i, p).map(|e| Edited { doc: Document { layers, ..e.doc }, sel: vec![] }));
}
