//! Відкрите креслення: стан, вибір, результати перевірки й поділу. Без малювання.
use crate::desk::Desk;
use crate::nesting::Layout;
use crate::scene::{Layered, Scene, View, around, lines, touches};
use crate::text::{OBJECTS, PROBLEMS, count, file_name, problem_group};
use crate::theme::PARTS;
use rizak_core::{Bounds, Document, Edited, History, Kind, Layer, Object, Parts, Problem, Pt, Shape, group_count, group_parts, move_by, tf, tr, with_groups};
use rizak_formats::{Format, Report, Units};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Властивості вибраного разом.
pub struct Summary {
    pub bounds: Option<Bounds>,
    pub length: f64,
    /// None — об'єкти з різних шарів.
    pub layer: Option<usize>,
    /// Чи є контури, які можна розбити.
    pub paths: bool,
    /// Чи є серед вибраного члени груп.
    pub grouped: bool,
    /// Скільки груп вибрано цілими; 0 — якщо якась вибрана частково.
    pub groups: usize,
    /// Вибрано рівно одну цілу групу й більше нічого.
    pub one_group: bool,
    count: usize,
}

impl Summary {
    pub fn can_group(&self) -> bool {
        self.count > 1 && !self.one_group
    }
}

pub struct Check {
    pub doc: Arc<Document>,
    pub tol: f64,
    pub problems: Vec<Problem>,
    /// Що виправляти.
    pub chosen: Vec<bool>,
    /// Видимі проблеми за номерами з PROBLEMS.
    pub groups: [Vec<usize>; PROBLEMS.len()],
    pub focused: Option<usize>,
    dots: Layered,
}

pub struct Split {
    pub doc: Arc<Document>,
    pub visible: Vec<bool>,
    pub parts: Arc<Parts>,
    /// Скільки копій кожної деталі розкладати.
    pub copies: Vec<usize>,
    pub focused: Option<usize>,
    /// Об'єкти за відтінками; останній — поза деталями.
    tones: Vec<Vec<usize>>,
    tint: Layered,
}

/// Аркуші останньої розкладки; fresh — документ відтоді не змінювали.
#[derive(Clone, Default)]
pub struct Laid {
    pub layout: Option<Arc<Layout>>,
    pub fresh: bool,
}

/// Кольори шарів, звичні для програм лазера.
pub const COLORS: [[u8; 3]; 10] = [CUT, SCORE, ENGRAVE, [255, 0, 0], [0, 0, 255], [255, 255, 0], [160, 0, 200], [0, 170, 200], [230, 0, 160], [130, 90, 40]];
/// Різ, недоріз і гравіювання: у DXF це кольори 250, 114 і 30, як у кресленнях для лазера.
pub const CUT: [u8; 3] = [51, 51, 51];
pub const SCORE: [u8; 3] = [0, 153, 76];
pub const ENGRAVE: [u8; 3] = [255, 127, 0];

pub struct Opened {
    /// None — нове креслення.
    pub path: Option<PathBuf>,
    pub format: Format,
    pub units: Units,
    pub report: Report,
    pub history: History,
    /// Стан, який уже є у файлі.
    pub saved: Arc<Document>,
    /// Файл, який створили ми: у нього Ctrl+S пише без запитань.
    pub saved_to: Option<PathBuf>,
    /// Зауваження до запису, які людина вже бачила.
    pub agreed: Vec<String>,
    /// Чому не вийшла остання правка.
    pub failed: Option<String>,
    /// Шар для нових фігур.
    pub active: usize,
    pub visible: Vec<bool>,
    pub scene: Scene,
    /// None — показати все.
    pub view: Option<View>,
    /// Ділянка, яку треба наблизити в наступному кадрі.
    pub focus: Option<Bounds>,
    /// За зростанням.
    pub selected: Vec<usize>,
    pub summary: Option<Summary>,
    marked: Layered,
    pub check: Option<Check>,
    pub split: Option<Split>,
    /// Поділ сусіднього стану: скасування повертає його разом із кількістю копій.
    spare: Option<Split>,
    /// Скільки груп щойно створено з деталей.
    pub grouped: Option<usize>,
    pub laid: Laid,
    /// Аркуші попередніх і скасованих станів, у ногу з history.
    laid_past: Vec<Laid>,
    laid_future: Vec<Laid>,
    /// Тримати перевірку й поділ свіжими; після збою — вимикаємо, щоб не повторювати його щокадру.
    pub want_check: bool,
    pub want_split: bool,
}

impl Opened {
    pub fn new(path: Option<PathBuf>, units: Units, doc: Document, report: Report) -> Opened {
        let (scene, visible) = (Scene::new(&doc), doc.layers.iter().map(|l| l.visible).collect());
        // у DXF першим іде порожній шар «0»: з ним нічого робити
        let active = scene.layers.iter().position(|l| !l.is_empty()).unwrap_or(0);
        let history = History::new(doc);
        Opened {
            format: path.as_deref().and_then(Format::for_writing).unwrap_or(Format::Dxf),
            path,
            units,
            report,
            saved: history.doc().clone(),
            history,
            saved_to: None,
            agreed: vec![],
            failed: None,
            active,
            visible,
            scene,
            view: None,
            focus: None,
            selected: vec![],
            summary: None,
            marked: Layered::default(),
            check: None,
            split: None,
            spare: None,
            grouped: None,
            laid: Laid::default(),
            laid_past: vec![],
            laid_future: vec![],
            want_check: true,
            want_split: false,
        }
    }

    /// Порожній аркуш, готовий до малювання.
    pub fn blank() -> Opened {
        let layer = |name: &str, color| Layer { name: name.into(), color, visible: true };
        let doc = Document { layers: vec![layer(tr("Різ"), CUT), layer(tr("Недоріз"), SCORE), layer(tr("Гравіювання"), ENGRAVE)], objects: vec![] };
        Opened::new(None, Units::Mm, doc, Report::default())
    }
    /// Креслення з копії після збою: незбережене, доки людина сама не збереже. saved_to порожній, тож оригінал мовчки не заміниться.
    pub fn recovered(path: Option<PathBuf>, doc: Document, report: Report) -> Opened {
        Opened { saved: Arc::default(), ..Opened::new(path, Units::Mm, doc, report) }
    }

    pub fn doc(&self) -> &Arc<Document> {
        self.history.doc()
    }
    pub fn dirty(&self) -> bool {
        !Arc::ptr_eq(&self.saved, self.doc())
    }
    pub fn title(&self) -> String {
        let name = self.saved_to.as_ref().or(self.path.as_ref()).map_or(tr("Нове креслення").into(), |p| file_name(p));
        format!("{}{name} — Rizak", if self.dirty() { "● " } else { "" })
    }
    /// Куди пропонуємо зберегти: поряд з оригіналом, але під іншою назвою.
    pub fn suggested(&self) -> PathBuf {
        self.saved_to.clone().unwrap_or_else(|| {
            let ext = self.format.extensions()[0];
            let Some(path) = &self.path else { return tf!("Креслення.{}", ext).into() };
            path.with_file_name(format!("{} — Rizak.{ext}", path.file_stem().unwrap_or_default().to_string_lossy()))
        })
    }

    /// Чим збережений файл відрізнятиметься від відкритого, крім зауважень самого запису.
    pub fn differences(&self, format: Format) -> Vec<String> {
        let doc = self.history.doc();
        let mut list = vec![];
        if self.report.skipped > 0 {
            list.push(tf!("Не буде того, що не перенесено під час відкриття: {}. Перелік — у вкладці «Файл».", count(self.report.skipped, OBJECTS)));
        }
        let flat = doc.objects.iter().filter(|o| matches!(&o.shape, Shape::Ellipse { u, v, .. } if too_flat(*u, *v))).count();
        if flat > 0 && format == Format::Dxf {
            list.push(tf!("Дуже сплющені еліпси стануть ламаними: {}.", flat));
        }
        let groups = group_count(doc, &(0..doc.objects.len()).collect::<Vec<_>>());
        if groups > 0 {
            list.push(tf!("Групи у файл поки не записуються: після відкриття об'єкти будуть окремими. Груп: {}.", groups));
        }
        list
    }

    /// Документ став іншим: номери об'єктів застаріли, вигляд лишається.
    fn changed(&mut self, old: &Document) {
        self.scene = Scene::new(self.history.doc());
        let new = &self.history.doc().layers;
        if new.len() != old.layers.len() {
            // шар додали чи прибрали: видимість і активний шар тримаються назв
            let was = |l: &Layer| old.layers.iter().position(|o| o.name == l.name);
            self.visible = new.iter().map(|l| was(l).is_none_or(|i| self.visible[i])).collect();
            self.active = new.iter().position(|l| was(l) == Some(self.active)).unwrap_or(0);
        }
        (self.check, self.grouped) = (None, None);
        let split = self.split.take();
        if self.spare.as_ref().is_some_and(|s| Arc::ptr_eq(&s.doc, self.history.doc()) && s.visible == self.visible) {
            self.split = std::mem::replace(&mut self.spare, split);
        } else if split.is_some() {
            self.spare = split;
        }
        self.want_check = true;
        self.select(vec![]);
    }
    pub fn apply(&mut self, doc: Document) {
        let old = self.doc().clone();
        self.history.apply(doc);
        let next = Laid { fresh: false, ..self.laid.clone() };
        self.laid_past.push(std::mem::replace(&mut self.laid, next));
        self.laid_future.clear();
        self.changed(&old);
    }
    /// Крок історії: якщо він змінив лише вибране, воно вибраним і лишається.
    fn stepped(&mut self, old: &Document) {
        let sel = std::mem::take(&mut self.selected);
        let (a, b) = (&old.objects, self.history.doc().clone());
        let same = a.len() == b.objects.len() && (0..a.len()).all(|i| a[i] == b.objects[i] || sel.binary_search(&i).is_ok());
        self.changed(old);
        if same {
            self.select(sel.into_iter().filter(|&i| self.visible[b.objects[i].layer]).collect());
        }
    }
    pub fn undo(&mut self) {
        let old = self.doc().clone();
        if self.history.undo() {
            self.laid_future.push(std::mem::replace(&mut self.laid, self.laid_past.pop().unwrap_or_default()));
            self.stepped(&old);
        }
    }
    pub fn redo(&mut self) {
        let old = self.doc().clone();
        if self.history.redo() {
            self.laid_past.push(std::mem::replace(&mut self.laid, self.laid_future.pop().unwrap_or_default()));
            self.stepped(&old);
        }
    }

    /// Правка вибраного — один крок скасування; без змін кроку немає.
    pub fn edit(&mut self, result: Result<Edited, String>) {
        match result {
            Ok(e) => {
                if e.doc != **self.doc() {
                    self.apply(e.doc);
                }
                let doc = self.history.doc();
                let seen = e.sel.into_iter().filter(|&i| self.visible[doc.objects[i].layer]).collect();
                self.select(seen);
            }
            Err(e) => self.failed = Some(e),
        }
    }
    /// Дописує об'єкти, показує їхні шари й вибирає нове.
    pub fn insert(&mut self, doc: Document, sel: Vec<usize>) {
        self.apply(doc);
        let doc = self.history.doc();
        sel.iter().for_each(|&i| self.visible[doc.objects[i].layer] = true);
        self.select(sel);
    }
    pub fn create(&mut self, shape: Shape) {
        let mut doc = (**self.doc()).clone();
        if doc.layers.is_empty() {
            doc.layers.push(Layer { name: tr("Різ").into(), color: CUT, visible: true });
        }
        doc.objects.push(Object { layer: self.active, shape, groups: vec![] });
        let new = doc.objects.len() - 1;
        self.insert(doc, vec![new]);
    }

    /// Зміна шарів; вибране лишається вибраним.
    fn relayer(&mut self, change: impl FnOnce(&mut Document)) {
        let (mut doc, sel) = ((**self.doc()).clone(), self.selected.clone());
        change(&mut doc);
        if doc != **self.doc() {
            self.apply(doc);
            self.select(sel);
        }
    }
    pub fn add_layer(&mut self) {
        let layers = &self.doc().layers;
        let name = (layers.len() + 1..).map(|n| tf!("Шар {}", n)).find(|n| layers.iter().all(|l| l.name != *n)).unwrap_or_default();
        let color = COLORS.into_iter().find(|c| layers.iter().all(|l| l.color != *c)).unwrap_or(COLORS[layers.len() % COLORS.len()]);
        self.relayer(|d| d.layers.push(Layer { name, color, visible: true }));
        self.active = self.doc().layers.len() - 1;
    }
    /// Порожня чи зайнята назва не приймається.
    pub fn rename_layer(&mut self, l: usize, name: &str) {
        let name = name.trim();
        if !name.is_empty() && self.doc().layers.iter().all(|l| l.name != name) {
            self.relayer(|d| d.layers[l].name = name.into());
        }
    }
    pub fn color_layer(&mut self, l: usize, color: [u8; 3]) {
        self.relayer(|d| d.layers[l].color = color);
    }
    /// Лише порожній і не останній.
    pub fn can_remove_layer(&self, l: usize) -> bool {
        self.scene.layers.get(l).is_some_and(Vec::is_empty) && self.scene.layers.len() > 1
    }
    pub fn remove_layer(&mut self, l: usize) {
        if self.can_remove_layer(l) {
            self.relayer(|d| {
                d.layers.remove(l);
                d.objects.iter_mut().filter(|o| o.layer > l).for_each(|o| o.layer -= 1);
            });
        }
    }

    /// Документ для запису: сховане у вікні сховане й у файлі, інакше плотер вирізав би його.
    pub fn to_write(&self) -> Document {
        let mut doc = (**self.doc()).clone();
        doc.layers.iter_mut().zip(&self.visible).for_each(|(l, on)| l.visible = *on);
        doc
    }

    /// Ділянка для «Показати все»: креслення разом із полем, якщо вони перетинаються; без креслення — саме поле.
    pub fn whole(&self, desk: &Desk) -> Bounds {
        let table = desk.bounds();
        let sheets = self.laid.layout.iter().flat_map(|l| l.sheets.iter().map(|s| s.0));
        match self.scene.total.into_iter().chain(sheets).reduce(Bounds::union) {
            Some(b) if desk.show && touches(b, table) => b.union(table),
            b => b.unwrap_or(table),
        }
    }
    /// Видимі об'єкти, що хоч трохи виходять за поле.
    pub fn outside(&self, desk: &Desk) -> Vec<usize> {
        let seen = self.history.doc().objects.iter().zip(&self.scene.bounds).enumerate().filter(|(_, (o, _))| desk.show && self.visible[o.layer]);
        seen.filter(|(_, (_, b))| b.is_some_and(|b| !desk.holds(&b))).map(|(i, _)| i).collect()
    }

    /// На скільки зсунути креслення, щоб видиме стало в лівий нижній кут поля. None — зсув не допоможе.
    pub fn to_desk(&self, desk: &Desk) -> Option<Pt> {
        let seen = self.history.doc().objects.iter().zip(&self.scene.bounds).filter(|(o, _)| self.visible[o.layer]);
        let b = seen.filter_map(|(_, b)| *b).reduce(Bounds::union)?;
        let by = desk.bounds().min - b.min;
        desk.holds(&Bounds { min: b.min + by, max: b.max + by }).then_some(by)
    }
    /// Зсуває все креслення, і сховане теж: шари не повинні роз'їхатися.
    pub fn put_on_desk(&mut self, by: Pt) {
        let (doc, picked) = (self.doc().clone(), self.selected.clone());
        let all: Vec<usize> = (0..doc.objects.len()).collect();
        self.edit(move_by(&doc, &all, by));
        self.select(picked);
        self.view = None; // показати поле цілим
    }

    #[cfg(test)]
    pub fn marked_version(&self) -> u64 {
        self.marked.mesh.version
    }

    pub fn select(&mut self, mut ids: Vec<usize>) {
        ids.sort_unstable();
        ids.dedup();
        self.selected = ids;
        self.marked.clear();
        let doc = self.history.doc();
        self.summary = self.selected.first().map(|&first| {
            let layer = doc.objects[first].layer;
            let grouped = self.selected.iter().any(|&i| !doc.objects[i].groups.is_empty());
            let groups = if grouped && self.with_groups(&self.selected).len() == self.selected.len() { group_count(doc, &self.selected) } else { 0 };
            Summary {
                bounds: self.selected.iter().filter_map(|&i| self.scene.bounds[i]).reduce(Bounds::union),
                length: self.selected.iter().map(|&i| doc.objects[i].shape.length()).sum(),
                layer: self.selected.iter().all(|&i| doc.objects[i].layer == layer).then_some(layer),
                grouped,
                groups,
                one_group: groups == 1 && self.selected.iter().all(|&i| !doc.objects[i].groups.is_empty()),
                count: self.selected.len(),
                paths: self.selected.iter().any(|&i| matches!(doc.objects[i].shape, Shape::Path { .. })),
            }
        });
    }
    /// Разом із рештою їхніх груп, крім схованого.
    fn with_groups(&self, ids: &[usize]) -> Vec<usize> {
        let doc = self.doc();
        with_groups(doc, ids).into_iter().filter(|&i| self.visible[doc.objects[i].layer]).collect()
    }
    /// Об'єкт належить групі, вибраній цілою.
    pub fn whole_group(&self, i: usize) -> bool {
        let all = self.with_groups(&[i]);
        all.len() > 1 && all.iter().all(|i| self.selected.binary_search(i).is_ok())
    }
    /// add — з натиснутим Shift: додає, а вже вибране — знімає. inner — лише сам об'єкт, без його групи.
    pub fn click(&mut self, hit: Option<usize>, add: bool, inner: bool) {
        let mut ids = if add { std::mem::take(&mut self.selected) } else { vec![] };
        if let Some(i) = hit {
            let unit = if inner { vec![i] } else { self.with_groups(&[i]) };
            if unit.iter().all(|i| ids.binary_search(i).is_ok()) {
                ids.retain(|i| unit.binary_search(i).is_err());
            } else {
                ids.extend(unit);
            }
        }
        self.select(ids);
    }
    pub fn select_box(&mut self, frame: Bounds, cross: bool, add: bool) {
        let mut ids = self.with_groups(&self.scene.in_box(self.history.doc(), &self.visible, frame, cross));
        if add {
            ids.extend(&self.selected);
        }
        self.select(ids);
    }
    pub fn select_all(&mut self) {
        let ids = self.scene.layers.iter().zip(&self.visible).filter(|(_, v)| **v).flat_map(|(l, _)| l.iter().copied()).collect();
        self.select(ids);
    }

    pub fn show_layers(&mut self, change: impl Fn(usize, bool) -> bool) {
        self.visible.iter_mut().enumerate().for_each(|(i, v)| *v = change(i, *v));
        let doc = self.history.doc();
        let left = self.selected.iter().copied().filter(|&i| self.visible[doc.objects[i].layer]).collect();
        self.select(left);
        if let Some(c) = &mut self.check {
            c.group(&self.visible);
        }
    }

    pub fn needs_check(&self, tol: f64) -> bool {
        self.want_check && !self.check.as_ref().is_some_and(|c| Arc::ptr_eq(&c.doc, self.doc()) && c.tol == tol)
    }
    pub fn set_check(&mut self, doc: Arc<Document>, tol: f64, problems: Vec<Problem>) {
        if Arc::ptr_eq(&doc, self.doc()) {
            let chosen = problems.iter().map(Problem::fixable).collect();
            let mut c = Check { doc, tol, problems, chosen, groups: Default::default(), focused: None, dots: Layered::default() };
            c.group(&self.visible);
            self.check = Some(c);
        }
    }
    /// Проблеми, які людина бачить і позначила.
    pub fn chosen(&self) -> Vec<Problem> {
        let Some(c) = &self.check else { return vec![] };
        c.groups.iter().flatten().filter(|&&i| c.chosen[i]).map(|&i| c.problems[i].clone()).collect()
    }
    pub fn focus_problem(&mut self, i: usize) {
        let Some(c) = &mut self.check else { return };
        c.focused = Some(i);
        let p = &c.problems[i];
        let near = |half: f64| around(p.at, half, half);
        self.focus = Some(match p.kind {
            Kind::Gap { dist } => near((dist * 6.0).max(0.5)),
            Kind::Overlap { length } => near((length * 0.8).max(1.0)),
            _ => p.objects.iter().filter_map(|&i| self.scene.bounds[i]).fold(near(0.5), Bounds::union),
        });
        let ids = p.objects.clone();
        self.select(ids);
    }

    /// Поділ відповідає теперішньому документу й видимості шарів.
    pub fn split_ready(&self) -> bool {
        self.split.as_ref().is_some_and(|s| Arc::ptr_eq(&s.doc, self.doc()) && s.visible == self.visible)
    }
    pub fn set_split(&mut self, doc: Arc<Document>, visible: Vec<bool>, parts: Parts) {
        if !Arc::ptr_eq(&doc, self.doc()) || visible != self.visible {
            return;
        }
        let mut tones = vec![vec![]; PARTS + 1];
        for (i, p) in parts.parts.iter().enumerate() {
            tones[i % PARTS].extend(members(p));
        }
        tones[PARTS] = parts.loose.clone();
        let copies = vec![1; parts.parts.len()];
        self.split = Some(Split { doc, visible, parts: Arc::new(parts), copies, focused: None, tones, tint: Layered::default() });
    }
    /// None — те, що поза деталями.
    pub fn focus_part(&mut self, i: Option<usize>) {
        let Some(s) = &mut self.split else { return };
        s.focused = i;
        let ids = i.map_or_else(|| s.parts.loose.clone(), |i| members(&s.parts.parts[i]).collect());
        self.select(ids);
        self.focus = self.summary.as_ref().and_then(|s| s.bounds);
    }
    /// Кожна деталь з отворами — одна група.
    pub fn group_parts(&mut self) {
        let Some(s) = self.split.as_ref().filter(|_| self.split_ready()) else { return };
        let (doc, made) = group_parts(self.doc(), &s.parts);
        if made > 0 {
            self.apply(doc);
        }
        self.grouped = Some(made);
    }

    /// Сітки для малювання: основа (шари чи деталі), вибране, місця проблем.
    pub fn update(&mut self, view: &View, size: (f64, f64), tinted: bool, dotted: bool) -> [Option<&Layered>; 3] {
        let doc = self.history.doc();
        let (total, bounds) = (self.scene.total, &self.scene.bounds);
        let ready = tinted && self.split.as_ref().is_some_and(|s| Arc::ptr_eq(&s.doc, doc) && s.visible == self.visible);
        self.marked.update(view, size, total, 1, |_, area, out| lines(doc, bounds, &self.selected, area, out));
        let split = self.split.as_mut().filter(|_| ready).map(|s| {
            s.tint.update(view, size, total, s.tones.len(), |g, area, out| lines(doc, bounds, &s.tones[g], area, out));
            &s.tint
        });
        let dots = self.check.as_mut().filter(|_| dotted).map(|c| {
            c.dots.update(view, size, total, c.groups.len(), |g, area, out| {
                out.extend(c.groups[g].iter().map(|&i| c.problems[i].at).filter(|p| area.region.contains(*p, 0.0)).map(|p| area.near(p)));
            });
            &c.dots
        });
        let base = match split {
            Some(s) => s,
            None => {
                self.scene.update(doc, view, size);
                &self.scene.base
            }
        };
        [Some(base), (!self.selected.is_empty()).then_some(&self.marked), dots]
    }
}

pub fn members(p: &rizak_core::Part) -> impl Iterator<Item = usize> + '_ {
    p.outline.iter().chain(p.holes.iter().flatten()).chain(&p.inner).copied()
}

impl Check {
    /// Проблеми лише на схованих шарах не показуємо й не виправляємо.
    fn group(&mut self, visible: &[bool]) {
        self.groups = Default::default();
        for (i, p) in self.problems.iter().enumerate() {
            if p.objects.iter().any(|&o| visible[self.doc.objects[o].layer]) {
                self.groups[problem_group(&p.kind)].push(i);
            }
        }
        self.dots.clear();
    }
}

/// Еліпс, вужчий за дозволений у DXF (відношення осей 1e-6, як у записі rizak-formats).
fn too_flat(u: Pt, v: Pt) -> bool {
    let (sum, area) = (u.dot(u) + v.dot(v), (u.x * v.y - u.y * v.x).abs());
    let long2 = 0.5 * (sum + (sum * sum - 4.0 * area * area).max(0.0).sqrt());
    area < 1e-6 * long2
}

/// Чи це той самий файл на диску (з урахуванням посилань і відносних шляхів).
pub fn same_file(a: &Path, b: &Path) -> bool {
    a == b || a.canonicalize().is_ok_and(|a| b.canonicalize().is_ok_and(|b| a == b))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use rizak_core::pt;

    /// Три кола на шарах A, B, B: центри 0, 100 і 200, радіус 10.
    pub fn opened() -> Opened {
        let mut d = Document::default();
        let (a, b) = (d.layer("A"), d.layer("B"));
        d.objects = [a, b, b].into_iter().enumerate().map(|(i, layer)| Object { layer, shape: Shape::Circle { c: pt(100.0 * i as f64, 0.0), r: 10.0 }, groups: vec![] }).collect();
        Opened::new(Some("/тека/рамка.dxf".into()), Units::Mm, d, Report::default())
    }

    #[test]
    fn selection() {
        let mut o = opened();
        o.click(Some(2), false, false);
        o.click(Some(0), true, false);
        assert_eq!(o.selected, [0, 2]);
        let s = o.summary.as_ref().unwrap();
        assert!(s.layer.is_none() && s.bounds.unwrap().width() == 220.0 && (s.length - 40.0 * std::f64::consts::PI).abs() < 1e-9);
        o.click(Some(0), true, false);
        assert_eq!(o.selected, [2], "Shift по вибраному знімає вибір");
        o.select_all();
        o.show_layers(|i, _| i == 0);
        assert_eq!(o.selected, [0], "сховане не лишається вибраним");
        o.select_all();
        assert_eq!(o.selected, [0]);
        o.click(None, true, false);
        assert_eq!(o.selected, [0]);
        o.click(None, false, false);
        assert!(o.summary.is_none());
    }

    #[test]
    fn dirty_until_saved_state_and_view_kept() {
        let mut o = opened();
        assert_eq!((o.title(), o.suggested()), ("рамка.dxf — Rizak".into(), "/тека/рамка — Rizak.dxf".into()));
        let view = View { center: pt(5.0, 5.0), zoom: 3.0 };
        o.view = Some(view);
        let mut d = (**o.doc()).clone();
        d.objects.pop();
        o.select_all();
        o.apply(d);
        assert!(o.dirty() && o.title().starts_with('●') && o.view == Some(view) && o.selected.is_empty() && o.scene.bounds.len() == 2);
        o.undo();
        assert!(!o.dirty() && o.doc().objects.len() == 3, "повернулися до збереженого");
        o.redo();
        assert!(o.dirty());
    }

    #[test]
    fn differences_before_saving() {
        let mut o = opened();
        assert!(o.differences(Format::Dxf).is_empty());
        let mut d = (**o.doc()).clone();
        let ellipse = |v| Object { layer: 1, shape: Shape::Ellipse { c: pt(0.0, 0.0), u: pt(10.0, 0.0), v, start: 0.0, sweep: 6.0 }, groups: vec![] };
        d.objects.extend([ellipse(pt(3.0, 1e-7)), ellipse(pt(0.0, 1.0))]);
        o.apply(d);
        o.report.skipped = 3;
        let list = o.differences(Format::Dxf);
        assert!(list.len() == 2 && list[0].contains("3 об'єкти") && list[1].ends_with(": 1."), "{list:?}");
        assert_eq!(o.differences(Format::Svg).len(), 1, "еліпси ламають лише DXF");
    }

    #[test]
    fn stale_results_are_dropped() {
        let mut o = opened();
        let old = o.doc().clone();
        let p = |kind, i| Problem { kind, at: pt(0.0, 0.0), objects: vec![i] };
        o.set_check(old.clone(), 0.1, vec![p(Kind::Open, 0), p(Kind::Tiny, 1), p(Kind::Tiny, 0)]);
        assert!(!o.needs_check(0.1) && o.needs_check(0.2) && o.chosen().len() == 2);
        o.show_layers(|i, _| i == 1);
        assert_eq!(o.chosen(), [p(Kind::Tiny, 1)], "сховані шари не виправляємо");
        o.set_split(old.clone(), vec![true, true], Parts::default());
        assert!(!o.split_ready());
        o.set_split(old.clone(), vec![false, true], Parts::default());
        assert!(o.split_ready());
        o.show_layers(|_, _| true);
        assert!(!o.split_ready());
        o.apply((*old).clone());
        o.set_check(old, 0.1, vec![]);
        assert!(o.check.is_none() && o.needs_check(0.1));
    }
}
