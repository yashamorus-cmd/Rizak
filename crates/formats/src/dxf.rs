use crate::{Level, Report, Units, units::decimal};
use acadrust::entities::{EntityType, Insert, Spline as DxfSpline};
use acadrust::io::dxf::GroupCodeValueType;
use acadrust::types::{Color, Vector3};
use acadrust::{CadDocument, DxfReader};
use rizak_core::{Affine, Document, Layer, Object, Pt, Shape, Spline, Vertex, color_name, pt, tf, tr};
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;
use std::io::Cursor;
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Захист від «бомб»: маленький файл із блоками в блоках може розгорнутися в мільярди об'єктів.
const MAX_OBJECTS: usize = 3_000_000;
const MAX_DEPTH: usize = 32;
/// Об'єкти, вершини й клітинки масивів разом: порожній блок у масиві не дає об'єктів, але час їсть.
const MAX_WORK: usize = 20_000_000;
/// Об'єкт або клітинка коштує стільки ж, скільки кілька вершин.
const ENTRY: usize = 4;
/// Різних записів у звіті. Більше людина не прочитає, а пошук серед них уповільнює читання.
const MAX_ITEMS: usize = 500;
/// Шарів, які можуть з'явитися через кольори: у справжніх кресленнях кольорів одиниці.
const MAX_COLORS: usize = 64;

/// Прочитане креслення в одиницях файла. Масштаб до міліметрів задає `into_mm`.
#[derive(Debug)]
pub struct Import {
    pub doc: Document,
    pub report: Report,
    /// Одиниці, записані у файлі. None — невідомі, вгадувати не можна.
    pub units: Option<Units>,
}

impl Import {
    /// Чому розмір варто перепитати в людини; None — усе гаразд.
    pub fn doubt(&self) -> Option<String> {
        let Some(units) = self.units else { return Some(tr("У файлі не вказано одиниці виміру.").into()) };
        let b = self.doc.bounds()?;
        let mm = b.width().max(b.height()) * units.to_mm();
        (!(0.5..=20_000.0).contains(&mm)).then(|| tf!("У файлі вказано «{}», але тоді креслення має незвичний розмір: {}.", units.name(), size_text(mm)))
    }
    pub fn into_mm(mut self, units: Units) -> (Document, Report) {
        self.doc.scale(units.to_mm());
        (self.doc, self.report)
    }
}

fn size_text(mm: f64) -> String {
    if mm >= 1000.0 { tf!("{} м", decimal(format!("{:.1}", mm / 1000.0))) } else { tf!("{} мм", decimal(format!("{mm:.4}"))) }
}

pub fn read_dxf(mut bytes: Vec<u8>) -> Result<Import, String> {
    // файл чужий: збій у бібліотеці має стати повідомленням, а не падінням програми
    catch_unwind(AssertUnwindSafe(|| {
        trim(&mut bytes);
        let src = DxfReader::from_reader(Cursor::new(bytes)).and_then(|r| r.read()).map_err(|e| tf!("Не вдалося прочитати DXF: {}", e))?;
        Ok(Reader::new(&src).run())
    }))
    .unwrap_or_else(|_| Err(tr("Файл пошкоджено: його не вдалося розібрати.").into()))
}

const BINARY: &[u8] = b"AutoCAD Binary DXF\r\n\x1a\x00";

/// Пара «код, значення» з позиції at: код, місце значення, початок наступної пари. Межі — точно як у acadrust.
fn pair(b: &[u8], at: usize, binary: bool, short: bool) -> Option<(i32, Range<usize>, usize)> {
    let until = |from: usize, end: u8| b[from..].iter().position(|c| *c == end).map(|n| from + n);
    if !binary {
        let end = until(at, b'\n')?;
        let code = std::str::from_utf8(&b[at..end]).ok()?.trim().parse().ok()?;
        let next = until(end + 1, b'\n').map_or(b.len(), |n| n + 1);
        let value = &b[end + 1..next];
        let value = value.strip_suffix(b"\n").unwrap_or(value);
        return Some((code, end + 1..end + 1 + value.strip_suffix(b"\r").unwrap_or(value).len(), next));
    }
    let word = |at: usize| Some(i16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?]) as i32);
    let (code, from) = match (short, *b.get(at)?) {
        (true, 255) => (word(at + 1)?, at + 3),
        (true, c) => (c as i32, at + 1),
        _ => (word(at)?, at + 2),
    };
    use GroupCodeValueType::*;
    let size = match GroupCodeValueType::from_raw_code(code) {
        Double | Int64 => 8,
        Int32 => 4,
        Int16 | Byte => 2,
        Bool => 1,
        BinaryData => 1 + *b.get(from)? as usize,
        _ => {
            let end = until(from.min(b.len()), 0).unwrap_or(b.len());
            return Some((code, from.min(end)..end, (end + 1).min(b.len())));
        }
    };
    (from + size <= b.len()).then_some((code, from..from + size, from + size))
}

/// Прибирає з файла те, чого ми однаково не показуємо: словники, таблиці, вміст штрихувань. acadrust виділяє пам'ять за
/// лічильниками з файла, і в цих місцях 300 байтів могли замовити 120 ГБ — це аварійна зупинка, якої catch_unwind не ловить.
fn trim(b: &mut Vec<u8>) {
    let binary = b.starts_with(&BINARY[..18]);
    let short = binary && b.get(22) == Some(&0) && b.get(23).is_some_and(|c| (0x20..0x7f).contains(c));
    let mut at = if binary { BINARY.len().min(b.len()) } else { 0 };
    let mut out = at;
    let (mut section, mut whole) = (false, true);
    while at < b.len() {
        let Some((code, value, mut next)) = pair(b, at, binary, short) else {
            // далі файл зіпсовано: лишаємо саме це місце, щоб читач сказав про помилку
            let end = b.len().min(at + 256);
            b.copy_within(at..end, out);
            out += end - at;
            break;
        };
        let mut keep = section && (whole || matches!(code, 5 | 8 | 60 | 62 | 67 | 102 | 330 | 360 | 420));
        if code == 0 {
            (keep, whole) = (section, true);
            match &b[value] {
                b"SECTION" => {
                    let name = pair(b, next, binary, short).filter(|n| n.0 == 2);
                    section = name.as_ref().is_some_and(|n| matches!(&b[n.1.clone()], b"HEADER" | b"TABLES" | b"BLOCKS" | b"ENTITIES"));
                    keep = section;
                    next = name.filter(|_| section).map_or(next, |n| n.2);
                }
                b"ENDSEC" => section = false,
                b"EOF" => keep = true,
                b"TABLE" | b"ENDTAB" | b"BLOCK" | b"ENDBLK" | b"INSERT" | b"SEQEND" | b"LINE" | b"CIRCLE" | b"ARC" | b"ELLIPSE" | b"LWPOLYLINE" | b"POLYLINE" | b"VERTEX" | b"SPLINE" => {}
                // записи таблиць
                b"LAYER" | b"LTYPE" | b"STYLE" | b"DIMSTYLE" | b"BLOCK_RECORD" | b"APPID" | b"UCS" | b"VIEW" | b"VPORT" => {}
                _ => whole = false,
            }
        }
        if keep {
            b.copy_within(at..next, out);
            out += next - at;
        }
        at = next;
    }
    b.truncate(out);
}

/// Літери, записані як \U+0407 (так роблять старі версії DXF).
fn decode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("\\U+") {
        out.push_str(&rest[..i]);
        match rest.get(i + 3..i + 7).and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32) {
            Some(c) => {
                out.push(c);
                rest = &rest[i + 7..];
            }
            None => {
                out.push_str("\\U+");
                rest = &rest[i + 3..];
            }
        }
    }
    // переноси рядків у назві шару чи блока зіпсували б і вікно, і збережений файл
    (out + rest).replace(char::is_control, " ")
}

/// Скільки роботи й пам'яті коштує об'єкт.
fn weight(e: &EntityType) -> usize {
    let own = match e {
        EntityType::LwPolyline(p) => p.vertices.len(),
        EntityType::Polyline2D(p) => p.vertices.len(),
        EntityType::Polyline(p) => p.vertices.len(),
        EntityType::Polyline3D(p) => p.vertices.len(),
        EntityType::Spline(s) => s.control_points.len() + s.knots.len() + 3 * s.fit_points.len(),
        EntityType::Insert(i) => i.attributes.len() + i.block_name.len() / 4,
        _ => 0,
    };
    ENTRY + own + e.common().layer.len() / 4
}

fn xy(v: &Vector3) -> Pt {
    pt(v.x, v.y)
}

/// Площина об'єкта (OCS) → креслення, за правилом «довільної осі» DXF. Другий результат — чи площина нахилена.
fn plane(normal: &Vector3, z: f64) -> (Affine, bool) {
    let len = (normal.x * normal.x + normal.y * normal.y + normal.z * normal.z).sqrt();
    if !(len.is_finite() && len > 1e-12) {
        return (Affine::IDENTITY, false);
    }
    let n = [normal.x / len, normal.y / len, normal.z / len];
    let near_z = n[0].abs() < 1.0 / 64.0 && n[1].abs() < 1.0 / 64.0;
    let ax = if near_z { [n[2], 0.0, -n[0]] } else { [-n[1], n[0], 0.0] };
    let k = (ax[0] * ax[0] + ax[1] * ax[1] + ax[2] * ax[2]).sqrt();
    let ax = ax.map(|v| v / k);
    let ay = [n[1] * ax[2] - n[2] * ax[1], n[2] * ax[0] - n[0] * ax[2]];
    (Affine { a: ax[0], b: ax[1], c: ay[0], d: ay[1], e: n[0] * z, f: n[1] * z }, n[0].abs() > 1e-6 || n[1].abs() > 1e-6)
}

/// Напис у звіті для того, чого не вміємо переносити.
fn name(kind: &str) -> String {
    let ua = match kind {
        "TEXT" | "MTEXT" | "ATTRIB" | "ATTDEF" => "Текст",
        "HATCH" => "Штрихування",
        "DIMENSION" | "LEADER" | "MULTILEADER" | "TOLERANCE" => "Розміри й виноски",
        "POINT" => "Точка",
        "SOLID" | "TRACE" => "Залита фігура",
        "IMAGE" | "WIPEOUT" | "OLE2FRAME" => "Зображення",
        "VIEWPORT" => "Вікно аркуша",
        "RAY" | "XLINE" => "Нескінченна лінія",
        "3DFACE" | "3DSOLID" | "BODY" | "REGION" | "SURFACE" | "MESH" | "POLYFACE_MESH" | "POLYGON_MESH" => "Тривимірний об'єкт",
        _ => return kind.to_owned(),
    };
    format!("{} ({kind})", tr(ua))
}

struct Reader<'a> {
    src: &'a CadDocument,
    doc: Document,
    report: Report,
    /// Блоки, всередині яких ми зараз: захист від блока, що містить сам себе.
    stack: Vec<String>,
    /// DXF не розрізняє великі й малі літери в назвах шарів: «cut» і «Cut» — один шар.
    names: HashMap<String, String>,
    /// Номери шарів документа.
    ids: HashMap<String, usize>,
    /// Власний колір кожного об'єкта документа; None — колір шару.
    colors: Vec<Option<[u8; 3]>>,
    work: usize,
}

impl<'a> Reader<'a> {
    fn new(src: &'a CadDocument) -> Self {
        Reader { src, doc: Document::default(), report: Report::default(), stack: vec![], names: HashMap::new(), ids: HashMap::new(), colors: vec![], work: 0 }
    }

    fn run(mut self) -> Import {
        for l in self.src.layers.iter() {
            let color = l.color.rgb().map_or([255; 3], |(r, g, b)| [r, g, b]);
            let name = decode(&l.name);
            if self.canon(name.clone()) == name {
                self.doc.layers.push(Layer { name, color, visible: !(l.flags.off || l.flags.frozen) });
            }
        }
        self.entities(self.src.model_space_entities(), &Affine::IDENTITY, None);
        let paper = self.src.block_records.iter().filter(|b| b.name.to_ascii_lowercase().starts_with("*paper_space"));
        for e in paper.flat_map(|b| self.src.entities_in_block(&b.name)).filter(|e| !matches!(e, EntityType::Viewport(_) | EntityType::Block(_) | EntityType::BlockEnd(_))) {
            let layer = self.canon(decode(&e.common().layer));
            self.skip(tr("Об'єкт з аркуша друку, а не з моделі"), &layer);
        }
        for n in self.src.notifications.iter() {
            self.note(Level::Note, tf!("Зауваження читача DXF: {}", n.message), "");
        }
        self.split_colors();
        self.report.items.sort_by_key(|i| i.level);
        Import { doc: self.doc, report: self.report, units: Units::from_insunits(self.src.header.insertion_units) }
    }

    /// Назва шару так, як її вперше записано у файлі.
    fn canon(&mut self, name: String) -> String {
        self.names.entry(name.to_lowercase()).or_insert(name).clone()
    }

    fn skip(&mut self, text: impl Into<String>, layer: &str) {
        self.report.seen += 1;
        self.report.skipped += 1;
        self.note(Level::Skipped, text, layer);
    }

    fn note(&mut self, level: Level, text: impl Into<String>, layer: &str) {
        if self.report.items.len() < MAX_ITEMS {
            self.report.add(level, text, layer);
        } else {
            self.report.add(level, tr("Інші зауваження: їх забагато, щоб показати кожне"), "");
        }
    }

    fn layer(&mut self, name: &str) -> usize {
        if let Some(&i) = self.ids.get(name) {
            return i;
        }
        if self.ids.is_empty() {
            self.ids = self.doc.layers.iter().enumerate().rev().map(|(i, l)| (l.name.clone(), i)).collect();
        }
        let next = self.doc.layers.len();
        let i = *self.ids.entry(name.to_owned()).or_insert(next);
        if i == next {
            self.doc.layers.push(Layer { name: name.to_owned(), color: [255; 3], visible: true });
        }
        i
    }

    /// Кожному кольору — свій шар: за кольором верстат розрізняє, що різати, а що гравіювати.
    fn split_colors(&mut self) {
        let own: Vec<[u8; 3]> = self.doc.objects.iter().zip(&self.colors).map(|(o, c)| c.unwrap_or(self.doc.layers[o.layer].color)).collect();
        // кольори кожного шару в порядку появи
        let mut place: HashMap<(usize, [u8; 3]), usize> = HashMap::new();
        let mut found: Vec<Vec<[u8; 3]>> = vec![vec![]; self.doc.layers.len()];
        for (o, c) in self.doc.objects.iter().zip(&own) {
            place.entry((o.layer, *c)).or_insert_with(|| {
                found[o.layer].push(*c);
                o.layer
            });
        }
        let mut names: HashSet<String> = self.doc.layers.iter().map(|l| l.name.to_lowercase()).collect();
        let mut added = 0;
        for (l, colors) in found.into_iter().enumerate() {
            let base = self.doc.layers[l].clone();
            // без об'єктів кольору самого шару його місце займає перший колір
            let keeps = colors.contains(&base.color);
            if let ([c, ..], false) = (&colors[..], keeps) {
                self.doc.layers[l].color = *c;
            }
            if colors.len() < 2 {
                continue;
            }
            for (i, c) in colors.into_iter().enumerate().filter(|(_, c)| !keeps || *c != base.color) {
                if added == MAX_COLORS {
                    self.note(Level::Note, tr("Кольорів забагато: решту показано кольором шару"), &base.name);
                    break;
                }
                let title = format!("{} — {}", base.name, tr(color_name(c)));
                let name = (1..).map(|n| if n == 1 { title.clone() } else { format!("{title} {n}") }).find(|n| !names.contains(&n.to_lowercase())).unwrap_or_default();
                names.insert(name.to_lowercase());
                if i == 0 && !keeps {
                    self.doc.layers[l].name = name;
                    continue;
                }
                added += 1;
                place.insert((l, c), self.doc.layers.len());
                self.doc.layers.push(Layer { name, color: c, visible: base.visible });
            }
            self.note(Level::Note, tr("Лінії різних кольорів розкладено по окремих шарах"), &base.name);
        }
        for (o, c) in self.doc.objects.iter_mut().zip(own) {
            o.layer = place[&(o.layer, c)];
        }
    }

    fn full(&self) -> bool {
        self.report.seen >= MAX_OBJECTS || self.work >= MAX_WORK
    }

    fn entities<'e>(&mut self, list: impl Iterator<Item = &'e EntityType>, m: &Affine, parent: Option<&str>) {
        for e in list {
            if self.full() {
                self.report.add(Level::Skipped, tr("Креслення завелике: прочитано лише його початок, решту пропущено"), "");
                return;
            }
            self.work += weight(e);
            // об'єкти блока на шарі «0» беруть шар вставки
            let own = self.canon(decode(&e.common().layer));
            let layer = match parent {
                Some(p) if own == "0" => p.to_owned(),
                _ => own,
            };
            match e {
                EntityType::Insert(i) => self.insert(i, m, &layer),
                EntityType::Block(_) | EntityType::BlockEnd(_) | EntityType::Seqend(_) => {}
                _ if e.common().invisible => self.skip(tr("Прихований об'єкт"), &layer),
                _ => self.leaf(e, m, &layer),
            }
        }
    }

    fn insert(&mut self, i: &Insert, m: &Affine, layer: &str) {
        for _ in &i.attributes {
            self.skip(name("ATTRIB"), layer);
        }
        let title = decode(&i.block_name);
        let Some(block) = self.src.block_records.get(&i.block_name) else {
            return self.skip(tf!("Блок «{}» не знайдено у файлі", title), layer);
        };
        if block.flags.is_xref || block.flags.is_external || !block.xref_path.is_empty() {
            return self.skip(tf!("Блок «{}» лежить в іншому файлі", title), layer);
        }
        if self.stack.contains(&block.name) || self.stack.len() >= MAX_DEPTH {
            return self.skip(tf!("Блок «{}» містить сам себе", title), layer);
        }
        let (ocs, tilted) = plane(&i.normal, i.insert_point.z);
        if tilted {
            self.note(Level::Changed, tf!("Блок «{}» нахилено в просторі: показано вигляд згори", title), layer);
        }
        let (cols, rows) = (i.column_count.max(1), i.row_count.max(1));
        let place = *m * ocs * Affine::translate(xy(&i.insert_point)) * Affine::rotate(i.rotation);
        let base = Affine::scale(i.x_scale(), i.y_scale()) * Affine::translate(xy(&block.base_point) * -1.0);
        self.stack.push(block.name.clone());
        for row in 0..rows {
            for col in 0..cols {
                self.work += ENTRY + block.name.len() / 4;
                let cell = Affine::translate(pt(col as f64 * i.column_spacing, row as f64 * i.row_spacing));
                self.entities(self.src.entities_in_block(&block.name), &(place * cell * base), Some(layer));
                if self.full() {
                    self.report.add(Level::Skipped, tr("Креслення завелике: прочитано лише його початок, решту пропущено"), "");
                    self.stack.pop();
                    return;
                }
            }
        }
        self.stack.pop();
    }

    fn leaf(&mut self, e: &EntityType, m: &Affine, layer: &str) {
        let flat = (Affine::IDENTITY, false);
        let (shape, (ocs, tilted), z) = match e {
            EntityType::Line(l) => (Some(Shape::Line { a: xy(&l.start), b: xy(&l.end) }), flat, l.start.z != l.end.z),
            EntityType::Circle(c) => (Some(Shape::Circle { c: xy(&c.center), r: c.radius }), plane(&c.normal, c.center.z), false),
            EntityType::Arc(a) => {
                let sweep = (a.end_angle - a.start_angle).rem_euclid(TAU);
                let sweep = if sweep < 1e-12 { TAU } else { sweep };
                (Some(Shape::Arc { c: xy(&a.center), r: a.radius, start: a.start_angle, sweep }), plane(&a.normal, a.center.z), false)
            }
            EntityType::Ellipse(l) => {
                let (u, n, k) = (&l.major_axis, &l.normal, l.minor_axis_ratio);
                // мала вісь = нормаль × велика вісь
                let v = pt((n.y * u.z - n.z * u.y) * k, (n.z * u.x - n.x * u.z) * k);
                let sweep = (l.end_parameter - l.start_parameter).rem_euclid(TAU);
                let sweep = if sweep < 1e-9 { TAU } else { sweep };
                let tilted = n.x.abs() > 1e-6 || n.y.abs() > 1e-6;
                (Some(Shape::Ellipse { c: xy(&l.center), u: xy(u), v, start: l.start_parameter, sweep }), (Affine::IDENTITY, tilted), false)
            }
            EntityType::LwPolyline(p) => {
                let v: Vec<_> = p.vertices.iter().map(|v| Vertex { p: pt(v.location.x, v.location.y), bulge: v.bulge }).collect();
                if p.constant_width != 0.0 || p.vertices.iter().any(|v| v.start_width != 0.0 || v.end_width != 0.0) {
                    self.note(Level::Changed, tr("Товсту ламану замінено на її середню лінію"), layer);
                }
                (Some(Shape::Path { v, closed: p.is_closed }), plane(&p.normal, p.elevation), false)
            }
            EntityType::Polyline2D(p) => {
                // керівні точки згладженої ламаної — не частина контуру
                let v: Vec<_> = p.vertices.iter().filter(|v| v.flags.bits() & 16 == 0).map(|v| Vertex { p: xy(&v.location), bulge: v.bulge }).collect();
                if p.start_width != 0.0 || p.end_width != 0.0 || p.vertices.iter().any(|v| v.start_width != 0.0 || v.end_width != 0.0) {
                    self.note(Level::Changed, tr("Товсту ламану замінено на її середню лінію"), layer);
                }
                (Some(Shape::Path { v, closed: p.flags.is_closed() }), plane(&p.normal, p.elevation), false)
            }
            EntityType::Polyline(p) if p.flags.bits() & (16 | 64) == 0 => {
                let z = p.vertices.windows(2).any(|w| w[0].location.z != w[1].location.z);
                let v = p.vertices.iter().filter(|v| v.flags.bits() & 16 == 0).map(|v| Vertex { p: xy(&v.location), bulge: 0.0 }).collect();
                (Some(Shape::Path { v, closed: p.flags.is_closed() }), flat, z)
            }
            EntityType::Polyline3D(p) if !p.flags.is_3d_mesh && !p.flags.is_polyface_mesh => {
                let z = p.vertices.windows(2).any(|w| w[0].position.z != w[1].position.z);
                let v = p.vertices.iter().filter(|v| v.flags & 16 == 0).map(|v| Vertex { p: xy(&v.position), bulge: 0.0 }).collect();
                (Some(Shape::Path { v, closed: p.flags.closed }), flat, z)
            }
            EntityType::Spline(s) => {
                let all = || s.control_points.iter().chain(&s.fit_points);
                let z = all().zip(all().skip(1)).any(|(a, b)| a.z != b.z);
                (self.spline(s, layer), flat, z)
            }
            _ => return self.skip(name(e.as_entity().entity_type()), layer),
        };
        let m = *m * ocs;
        let shapes = shape.filter(Shape::is_finite).map(|s| s.transform(&m)).unwrap_or_default();
        if shapes.is_empty() || !shapes.iter().all(Shape::is_finite) {
            return self.skip(tf!("{}: зіпсовані координати", e.as_entity().entity_type()), layer);
        }
        if tilted || z {
            self.note(Level::Changed, tr("Об'єкт нахилено в просторі: показано вигляд згори"), layer);
        }
        self.report.seen += 1;
        self.report.imported += 1;
        let color = Some(e.common().color).filter(|c| !matches!(c, Color::ByLayer | Color::ByBlock | Color::None)).and_then(|c| c.rgb());
        self.colors.resize(self.doc.objects.len() + shapes.len(), color.map(|(r, g, b)| [r, g, b]));
        let layer = self.layer(layer);
        self.doc.objects.extend(shapes.into_iter().map(|shape| Object { layer, shape, groups: vec![] }));
    }

    fn spline(&mut self, s: &DxfSpline, layer: &str) -> Option<Shape> {
        let points = |v: &[Vector3]| v.iter().map(xy).collect::<Vec<_>>();
        if s.control_points.is_empty() {
            self.note(Level::Changed, tr("Криву записано лише точками: форму між ними відновлено"), layer);
            return Spline::through(&points(&s.fit_points), Some(xy(&s.begin_tangent)), Some(xy(&s.end_tangent))).map(Shape::Spline);
        }
        let same = s.weights.windows(2).all(|w| w[0] == w[1]);
        let weights = if same { vec![] } else { s.weights.clone() };
        Spline::new(usize::try_from(s.degree).ok()?, s.knots.clone(), points(&s.control_points), weights).map(Shape::Spline)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_escaped_letters() {
        assert_eq!(decode("\\U+0420\\U+0456\\U+0437_1"), "Різ_1");
        assert_eq!(decode("a\\U+ZZ\\U+04"), "a\\U+ZZ\\U+04");
        assert_eq!(decode("\\U+12їж"), "\\U+12їж");
    }

    #[test]
    fn broken_files_are_errors_not_crashes() {
        for bytes in [&b""[..], b"hello", b"0\nSECTION\n2\nENTITIES\n0\nLINE\n10\nabc\n", &[0xff; 300], b"AutoCAD Binary DXF\r\n\x1a\x00\x01\x02"] {
            if let Ok(i) = read_dxf(bytes.to_vec()) {
                assert!(i.doc.objects.is_empty(), "{bytes:?}");
            }
        }
    }
}
