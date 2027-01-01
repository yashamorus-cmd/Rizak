//! Читання й запис SVG.
use crate::{Import, Level, Report, Units};
use rizak_core::{Affine, Bounds, Document, Layer, Object, Pt, Shape, Spline, Vertex, pt, tf, tr};
use roxmltree::{Document as Xml, Node, NodeId, ParsingOptions};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::fmt::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use svgtypes::{Align, AspectRatio, Length, LengthUnit, NumberListParser, Paint, PaintFallback, PathParser, PathSegment, Transform, ViewBox};

/// Захист від «бомб»: маленький файл з use в use може розгорнутися в мільярди фігур.
const MAX_ELEMENTS: usize = 3_000_000;
/// Скільки зайвого тексту (понад вісім розмірів файла) можна розібрати через повторні use.
const MAX_REUSED_TEXT: usize = 20 << 20;
const MAX_DEPTH: usize = 100;
/// Скільки пам'яті можуть зайняти підставлені сутності XML.
const MAX_ENTITIES: usize = 100 << 20;
/// Вузлів у розібраному XML: кожен займає десь 80 байтів.
const MAX_NODES: u32 = 20_000_000;
/// Властивостей одного елемента: розбирач порівнює кожну з кожною. У справжніх файлах їх десятки.
const MAX_ATTRIBUTES: usize = 2000;
/// Відрізків одного контуру, поки він розбирається: літера в path може коштувати сотню байтів.
const MAX_SEGMENTS: usize = 5_000_000;
/// Різних записів у звіті. Більше людина не прочитає.
const MAX_ITEMS: usize = 500;
const OTHER: &str = "Інші зауваження: їх забагато, щоб показати кожне";
const TOO_BIG: &str = "Креслення завелике: прочитано лише першу частину, решту пропущено";

const SVG: &str = "http://www.w3.org/2000/svg";
const XLINK: &str = "http://www.w3.org/1999/xlink";
const INKSCAPE: &str = "http://www.inkscape.org/namespaces/inkscape";
/// Де в кресленні лежить нижній лівий кут аркуша: SVG цього не зберігає, а ми пишемо, щоб повернути фігури на місце.
const ORIGIN: &str = "data-rizak-origin";

/// Піксель SVG у міліметрах: 1/96 дюйма.
const PX: f64 = 25.4 / 96.0;
/// Дуги, чиї центри розходяться не більше ніж на стільки мм, — частини однієї дуги. Це похибка запису шести знаків.
const SAME: f64 = 6e-6;

// ---------------------------------------------------------------- читання

pub fn read_svg(bytes: Vec<u8>) -> Result<Import, String> {
    // файл чужий: збій у бібліотеці має стати повідомленням, а не падінням програми
    catch_unwind(AssertUnwindSafe(|| {
        let (text, lossy) = decode(bytes)?;
        check_entities(&text)?;
        // DOCTYPE дозволено, але зовнішніх файлів розбирач не відкриває: entity_resolver порожній
        let options = ParsingOptions { allow_dtd: true, nodes_limit: MAX_NODES, ..Default::default() };
        let xml = Xml::parse_with_options(&text, options).map_err(|e| tf!("Не вдалося прочитати SVG: {}", e))?;
        if xml.root_element().tag_name().name() != "svg" {
            return Err(tr("Це не SVG: у файлі немає елемента svg.").into());
        }
        let css = xml.descendants().filter(|n| n.tag_name().name() == "style").flat_map(|n| n.children().filter_map(|t| t.text())).collect::<Vec<_>>().join("\n");
        let css = strip_comments(&css);
        let mut r = Reader::new(&xml, &css, text.len());
        if lossy {
            r.note(tr("Файл не в кодуванні UTF-8: назви шарів можуть бути зіпсовані"));
        }
        Ok(r.run(xml.root_element(), text.contains("Adobe Illustrator")))
    }))
    .unwrap_or_else(|_| Err(tr("Файл пошкоджено: його не вдалося розібрати.").into()))
}

/// Текст файла; другий результат — чи довелося замінити незрозумілі літери.
fn decode(bytes: Vec<u8>) -> Result<(String, bool), String> {
    let wide = |f: fn([u8; 2]) -> u16| {
        let v: Vec<u16> = bytes[2..].as_chunks().0.iter().map(|&b| f(b)).collect();
        (String::from_utf16_lossy(&v), false)
    };
    Ok(match bytes.as_slice() {
        [0x1f, 0x8b, ..] => return Err(tr("Це стиснений SVG (svgz): спершу розпакуйте його або збережіть як звичайний SVG.").into()),
        [0xff, 0xfe, ..] => wide(u16::from_le_bytes),
        [0xfe, 0xff, ..] => wide(u16::from_be_bytes),
        _ => match String::from_utf8(bytes) {
            Ok(s) => (s, false),
            Err(e) => (String::from_utf8_lossy(e.as_bytes()).into_owned(), true),
        },
    })
}

/// Сутності XML можуть роздути маленький файл до гігабайтів ще під час розбору.
fn check_entities(text: &str) -> Result<(), String> {
    let refs = |s: &str| s.match_indices('&').filter(|(i, _)| s.as_bytes().get(i + 1) != Some(&b'#')).count();
    let (mut longest, mut quote) = (0, 0);
    for (i, _) in text.match_indices("<!ENTITY") {
        // ті самі лапки вже перевірено: шукати їх щоразу до кінця файла — це години на кілька мегабайтів
        if i < quote {
            continue;
        }
        let Some(q) = text[i..].find(['"', '\'']).map(|q| i + q) else { break };
        quote = q;
        let value = text[q + 1..].split(text.as_bytes()[q] as char).next().unwrap_or("");
        if refs(value) > 0 {
            return Err(tr("Файл містить вкладені сутності XML: так роблять шкідливі файли, тому його не відкрито.").into());
        }
        longest = longest.max(value.len());
    }
    if longest > 0 && refs(text).saturating_mul(longest) > MAX_ENTITIES {
        return Err(tr("Сутності XML роздувають файл до завеликого розміру, тому його не відкрито.").into());
    }
    // елемент із власним простором назв копіює всі батьківські: разом це росте квадратично
    let spaces: HashSet<&str> = text.split("xmlns:").skip(1).map(|s| s.split('=').next().unwrap_or("")).collect();
    if spaces.len().saturating_mul(text.matches("xmlns").count()) > MAX_ENTITIES / 2 {
        return Err(tr("Файл містить забагато просторів назв XML, тому його не відкрито.").into());
    }
    if text.split('<').any(|tag| attributes(tag) > MAX_ATTRIBUTES) {
        return Err(tr("Файл містить елемент із тисячами властивостей: так роблять шкідливі файли, тому його не відкрито.").into());
    }
    Ok(())
}

/// Скільки властивостей у тегу, що починається з цього місця. «>» і «=» у лапках — частина значення,
/// а не кінець тега чи нова властивість: інакше `x=">"` ховав би решту від підрахунку.
fn attributes(tag: &str) -> usize {
    // коментарі й CDATA починаються з «<!»: там знаків «=» буває скільки завгодно
    if tag.starts_with('!') {
        return 0;
    }
    let (mut quote, mut count) = (None, 0);
    for c in tag.chars() {
        match (quote, c) {
            (Some(q), _) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '=') => count += 1,
            (None, '>') => break,
            (None, _) => {}
        }
    }
    count
}

fn strip_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(i) = rest.find("/*") {
        out.push_str(&rest[..i]);
        rest = rest[i + 2..].split_once("*/").map_or("", |(_, r)| r);
    }
    out + rest
}

/// Властивості, від яких щось залежить у кресленні.
const PROPS: [&str; 16] = [
    "stroke",
    "fill",
    "color",
    "display",
    "visibility",
    "stroke-dasharray",
    "stroke-width",
    "vector-effect",
    "clip-path",
    "mask",
    "filter",
    "marker",
    "marker-start",
    "marker-mid",
    "marker-end",
    "transform",
];

/// Значення властивостей одного елемента з урахуванням пріоритетів CSS.
struct Cascade<'a>([((u32, usize), Option<&'a str>); PROPS.len()]);

impl<'a> Cascade<'a> {
    fn put(&mut self, prop: usize, rank: u32, order: usize, value: &'a str) {
        let (value, rank) = match value.trim().strip_suffix("important").and_then(|v| v.trim_end().strip_suffix('!')) {
            Some(v) => (v.trim(), rank + 10),
            None => (value.trim(), rank),
        };
        if (rank, order) >= self.0[prop].0 {
            self.0[prop] = ((rank, order), Some(value).filter(|v| *v != "inherit"));
        }
    }
    fn get(&self, prop: &str) -> Option<&'a str> {
        PROPS.iter().position(|p| *p == prop).and_then(|i| self.0[i].1)
    }
}

fn declarations(s: &str) -> impl Iterator<Item = (usize, &str)> {
    s.split(';').filter_map(|d| d.split_once(':')).filter_map(|(k, v)| Some((PROPS.iter().position(|p| p.eq_ignore_ascii_case(k.trim()))?, v)))
}

/// Правила з простими селекторами: «*», «path», «.a», «#b», «path.a», «path#b».
type Css<'a> = HashMap<&'a str, Vec<(usize, usize, &'a str)>>;

/// Другий результат — скільки правил не зрозуміли.
fn parse_css(css: &str) -> (Css<'_>, usize) {
    let (mut rules, mut unknown, mut order, mut rest) = (Css::new(), 0, 0, css);
    fn put<'a>(rule: &mut Vec<(usize, usize, &'a str)>, (p, order, v): (usize, usize, &'a str)) {
        match rule.iter_mut().find(|r| r.0 == p) {
            Some(r) if r.2.contains("!important") && !v.contains("!important") => {}
            Some(r) => *r = (p, order, v),
            None => rule.push((p, order, v)),
        }
    }
    loop {
        let start = rest.trim_start();
        // у «@import …;» дужки немає, тож шукати її щоразу до кінця файла не можна
        let Some(i) = rest.find(if start.starts_with('@') { &['{', ';'][..] } else { &['{'] }) else { break };
        let head = rest[..i].trim_start();
        if head.starts_with('@') {
            unknown += !["@font-face", "@charset", "@namespace"].iter().any(|a| head.starts_with(a)) as usize;
            if rest.as_bytes()[i] == b';' {
                rest = &rest[i + 1..];
                continue;
            }
            let mut depth = 0i64;
            let end = rest.char_indices().find(|&(_, c)| {
                depth += (c == '{') as i64 - (c == '}') as i64;
                c == '}' && depth == 0
            });
            rest = end.map_or("", |(i, _)| &rest[i + 1..]);
            continue;
        }
        let (body, tail) = rest[i + 1..].split_once('}').unwrap_or((&rest[i + 1..], ""));
        let mut own = vec![];
        for (p, v) in declarations(body) {
            order += 1;
            put(&mut own, (p, order, v));
        }
        for sel in head.split(',').map(str::trim) {
            let simple = !sel.is_empty() && sel.matches(['.', '#']).count() <= 1 && sel.chars().all(|c| c.is_alphanumeric() || "-_.#".contains(c));
            if !simple && sel != "*" {
                unknown += 1;
                continue;
            }
            let rule = rules.entry(sel).or_default();
            own.iter().for_each(|d| put(rule, *d));
        }
        rest = tail;
    }
    (rules, unknown)
}

#[derive(Clone, Copy, PartialEq)]
enum Ink {
    None,
    Rgb([u8; 3]),
    /// Градієнт чи візерунок; колір — запасний.
    Pattern([u8; 3]),
}

fn ink(value: Option<&str>, color: [u8; 3], old: Ink) -> Ink {
    let rgb = |c: svgtypes::Color| [c.red, c.green, c.blue];
    match value.map(Paint::from_str) {
        Some(Ok(Paint::None)) => Ink::None,
        Some(Ok(Paint::CurrentColor)) => Ink::Rgb(color),
        Some(Ok(Paint::Color(c))) if c.alpha == 0 => Ink::None,
        Some(Ok(Paint::Color(c))) => Ink::Rgb(rgb(c)),
        Some(Ok(Paint::FuncIRI(_, Some(PaintFallback::Color(c))))) => Ink::Pattern(rgb(c)),
        Some(Ok(Paint::FuncIRI(..))) => Ink::Pattern([0; 3]),
        _ => old,
    }
}

/// Те, що елемент успадковує від батьків.
#[derive(Clone, Copy)]
struct Ctx {
    /// Одиниці елемента → креслення.
    m: Affine,
    /// Розмір вікна перегляду: від нього рахуються відсотки.
    view: (f64, f64),
    stroke: Ink,
    fill: Ink,
    color: [u8; 3],
    visible: bool,
    dashed: bool,
    wide: bool,
    layer: Option<usize>,
    /// Чому все всередині пропускаємо.
    hidden: Option<&'static str>,
    depth: usize,
}

struct Reader<'a, 'i> {
    ids: HashMap<&'a str, Node<'a, 'i>>,
    css: Css<'a>,
    doc: Document,
    seen: usize,
    skipped: usize,
    /// Записи звіту: рахуємо окремо, бо у Report пошук лінійний, а шарів-кольорів бувають тисячі.
    tally: BTreeMap<(Level, String, String), usize>,
    names: HashMap<String, usize>,
    groups: HashMap<NodeId, usize>,
    repeats: HashMap<String, usize>,
    /// Шари, чий колір уже відомий.
    painted: HashSet<usize>,
    /// Елементи use, всередині яких ми зараз: захист від посилання на себе.
    stack: Vec<NodeId>,
    elements: usize,
    text: usize,
    max_text: usize,
}

impl<'a, 'i> Reader<'a, 'i> {
    fn new(xml: &'a Xml<'i>, css: &'a str, len: usize) -> Self {
        let mut ids = HashMap::new();
        for n in xml.descendants() {
            if let Some(id) = n.attribute("id") {
                ids.entry(id).or_insert(n);
            }
        }
        let (css, unknown) = parse_css(css);
        let mut r = Reader {
            ids,
            css,
            doc: Document::default(),
            seen: 0,
            skipped: 0,
            tally: BTreeMap::new(),
            names: HashMap::new(),
            groups: HashMap::new(),
            repeats: HashMap::new(),
            painted: HashSet::new(),
            stack: vec![],
            elements: 0,
            text: 0,
            max_text: len.saturating_mul(8).saturating_add(MAX_REUSED_TEXT),
        };
        if unknown > 0 {
            r.tally.insert((Level::Note, tr("Складні правила CSS не враховано: кольори й видимість можуть відрізнятися").into(), String::new()), unknown);
        }
        r
    }

    fn run(mut self, root: Node<'a, 'i>, illustrator: bool) -> Import {
        let vb = root.attribute("viewBox").map(|v| v.parse::<ViewBox>().ok());
        if vb == Some(None) {
            self.note(tr("Зіпсований viewBox: масштаб невідомий"));
        }
        let side = |name: &str| root.attribute(name).and_then(|v| v.trim().parse::<Length>().ok()).filter(|l| l.number > 0.0);
        let (w, h) = (side("width"), side("height"));
        let mm = |l: Option<Length>| l.and_then(|l| absolute(l.unit).map(|k| l.number * k));
        let plain = |l: Option<Length>| l.filter(|l| l.unit == LengthUnit::None).map(|l| l.number);
        let (wm, hm, wp, hp) = (mm(w), mm(h), plain(w), plain(h));
        let par = aspect(root);
        // fit: одиниці viewBox → мм або одиниці файла; high — висота аркуша після цього
        let (fit, high, units) = match vb {
            Some(Some(b)) => match (wm, hm, wp, hp) {
                (Some(w), Some(h), ..) => (fit(b, par, w, h), h, Some(Units::Mm)),
                (Some(w), None, _, None) => (fit(b, par, w, b.h * w / b.w), b.h * w / b.w, Some(Units::Mm)),
                (None, Some(h), None, _) => (fit(b, par, b.w * h / b.h, h), h, Some(Units::Mm)),
                (None, None, Some(w), Some(h)) => (fit(b, par, w, h), h, None),
                _ => (fit(b, par, b.w, b.h), b.h, None),
            },
            None if wm.or(hm).is_some() => (Affine::scale(PX, PX), hm.unwrap_or(0.0), Some(Units::Mm)),
            _ => (Affine::IDENTITY, hp.unwrap_or(0.0), None),
        };
        if units.is_none() && (wp.is_some() || hp.is_some()) {
            self.note(tr("Розмір аркуша вказано без одиниць. За правилами SVG це пікселі (1/96 дюйма, 0,2646 мм), але програми часто мають на увазі інше"));
        }
        let px = |l: Option<Length>| l.is_some_and(|l| l.unit == LengthUnit::Px);
        if illustrator && (px(w) || px(h)) {
            self.note(tr("Файл з Adobe Illustrator: там піксель — 1/72 дюйма, а не 1/96, тож справжній розмір може бути в 1,333 раза більший"));
        }
        let view = match vb {
            Some(Some(b)) => (b.w, b.h),
            _ => (wm.map(|v| v / PX).or(wp).unwrap_or(0.0), hm.map(|v| v / PX).or(hp).unwrap_or(0.0)),
        };
        let o = root.attribute(ORIGIN).map(numbers).filter(|(v, ok)| *ok && v.len() == 2).map_or(pt(0.0, 0.0), |(v, _)| pt(v[0], v[1]));
        let up = Ctx {
            // вісь Y у SVG дивиться вниз, у кресленні — вгору; нижній лівий кут аркуша стає початком координат
            m: Affine { a: 1.0, b: 0.0, c: 0.0, d: -1.0, e: o.x, f: o.y + high },
            view,
            stroke: Ink::None,
            fill: Ink::Rgb([0; 3]),
            color: [0; 3],
            visible: true,
            dashed: false,
            wide: false,
            layer: None,
            hidden: None,
            depth: 0,
        };
        if let Some(mut c) = self.open(root, &up) {
            c.m = c.m * fit;
            self.children(root, &c);
        }
        let items = self.tally.into_iter().map(|((level, text, layer), count)| crate::Item { level, text, layer, count }).collect();
        Import { doc: self.doc, report: Report { items, seen: self.seen, imported: self.seen - self.skipped, skipped: self.skipped }, units }
    }

    fn note(&mut self, text: &str) {
        self.add(Level::Note, text, None);
    }
    fn add(&mut self, level: Level, text: impl Into<String>, layer: Option<usize>) {
        let layer = layer.map_or(String::new(), |l| self.doc.layers[l].name.clone());
        let mut key = (level, text.into(), layer);
        if self.tally.len() >= MAX_ITEMS && !self.tally.contains_key(&key) {
            key = (level, tr(OTHER).into(), String::new());
        }
        *self.tally.entry(key).or_default() += 1;
    }
    fn skip(&mut self, text: impl Into<String>, c: &Ctx) {
        self.seen += 1;
        self.skipped += 1;
        self.add(Level::Skipped, text, c.layer);
    }
    fn full(&self) -> bool {
        self.elements >= MAX_ELEMENTS || self.text >= self.max_text
    }

    fn style(&self, n: Node<'a, 'i>) -> Cascade<'a> {
        let mut out = Cascade([((0, 0), None); PROPS.len()]);
        for a in n.attributes().filter(|a| a.namespace().is_none() && a.name() != "transform") {
            if let Some(p) = PROPS.iter().position(|p| *p == a.name()) {
                out.put(p, 0, 0, a.value());
            }
        }
        if !self.css.is_empty() {
            let mut rule = |key: &str, rank: u32| self.css.get(key).into_iter().flatten().for_each(|&(p, order, v)| out.put(p, rank, order, v));
            let tag = n.tag_name().name();
            rule("*", 1);
            rule(tag, 2);
            for class in n.attribute("class").unwrap_or("").split_ascii_whitespace() {
                rule(&format!(".{class}"), 3);
                rule(&format!("{tag}.{class}"), 4);
            }
            if let Some(id) = n.attribute("id") {
                rule(&format!("#{id}"), 5);
                rule(&format!("{tag}#{id}"), 6);
            }
        }
        for (i, (p, v)) in declarations(n.attribute("style").unwrap_or("")).enumerate() {
            out.put(p, 7, i, v);
        }
        out
    }

    /// Стиль, перетворення й шар елемента. None — далі не йдемо.
    fn open(&mut self, n: Node<'a, 'i>, up: &Ctx) -> Option<Ctx> {
        if self.full() {
            return None;
        }
        self.elements += 1;
        self.text += n.attributes().map(|a| 16 + a.value().len()).sum::<usize>();
        if self.full() {
            self.add(Level::Skipped, tr(TOO_BIG), None);
            return None;
        }
        if up.depth >= MAX_DEPTH {
            self.skip(tf!("Групи вкладено глибше ніж на {} рівнів", MAX_DEPTH), up);
            return None;
        }
        let (mut c, s) = (*up, self.style(n));
        c.depth += 1;
        if let Some(t) = n.attribute("transform") {
            match t.parse::<Transform>() {
                Ok(t) => c.m = c.m * Affine { a: t.a, b: t.b, c: t.c, d: t.d, e: t.e, f: t.f },
                Err(_) => c.hidden = Some("Зіпсоване перетворення (transform): місце фігури невідоме"),
            }
        }
        if let Some(Paint::Color(v)) = s.get("color").and_then(|v| Paint::from_str(v).ok()) {
            c.color = [v.red, v.green, v.blue];
        }
        c.stroke = ink(s.get("stroke"), c.color, c.stroke);
        c.fill = ink(s.get("fill"), c.color, c.fill);
        c.visible = s.get("visibility").map_or(c.visible, |v| v == "visible");
        c.dashed = s.get("stroke-dasharray").map_or(c.dashed, |v| v.contains(|c| ('1'..='9').contains(&c)));
        c.wide = s.get("stroke-width").map_or(c.wide, |_| true) && s.get("vector-effect") != Some("non-scaling-stroke");
        let off = s.get("display") == Some("none");
        if n.attribute((INKSCAPE, "groupmode")) == Some("layer") {
            c.layer = Some(self.group(n, &c, !off));
        } else if off {
            c.hidden = c.hidden.or(Some("Прихований об'єкт (display:none)"));
        }
        if c.hidden.is_none() {
            let set = |p: &str| s.get(p).is_some_and(|v| v != "none");
            for (p, text) in [
                ("clip-path", "Обрізання (clipPath) не враховано: фігури взято цілими"),
                ("mask", "Маску (mask) не враховано: фігури взято цілими"),
                ("filter", "Фільтр (filter) не враховано"),
                ("transform", "Перетворення, записане в CSS, не враховано: фігура може стояти не на місці"),
            ] {
                if set(p) {
                    self.add(Level::Changed, tr(text), c.layer);
                }
            }
            if ["marker", "marker-start", "marker-mid", "marker-end"].into_iter().any(set) {
                self.add(Level::Changed, tr("Стрілки й позначки (marker) не перенесено"), c.layer);
            }
        }
        Some(c)
    }

    fn named(&mut self, name: String) -> usize {
        self.doc.layers.push(Layer { name: name.clone(), color: [0; 3], visible: true });
        self.names.insert(name, self.doc.layers.len() - 1);
        self.doc.layers.len() - 1
    }

    /// Шар Inkscape. Різні шари з однаковою назвою не зливаємо.
    fn group(&mut self, n: Node<'a, 'i>, c: &Ctx, shown: bool) -> usize {
        if let Some(&l) = self.groups.get(&n.id()) {
            return l;
        }
        let base = n.attribute((INKSCAPE, "label")).or(n.attribute("id")).unwrap_or(tr("Шар")).to_owned();
        let mut name = base.clone();
        while self.names.contains_key(&name) {
            let k = self.repeats.entry(base.clone()).or_insert(1);
            *k += 1;
            name = format!("{base} ({k})");
        }
        let l = self.named(name);
        self.doc.layers[l].visible = shown && c.layer.is_none_or(|p| self.doc.layers[p].visible);
        if !self.doc.layers[l].visible {
            self.add(Level::Note, tr("Шар приховано у файлі: він прочитаний, але не показаний"), Some(l));
        }
        if let Ink::Rgb(rgb) = c.stroke {
            self.doc.layers[l].color = rgb;
            self.painted.insert(l);
        }
        self.groups.insert(n.id(), l);
        l
    }

    fn children(&mut self, n: Node<'a, 'i>, c: &Ctx) {
        // у switch показують лише перший придатний варіант
        let switch = n.tag_name().name() == "switch";
        let fits = |k: &Node| k.is_element() && k.tag_name().name() != "foreignObject" && k.attribute("systemLanguage").is_none();
        let chosen = n.children().find(fits).filter(|_| switch);
        for k in n.children() {
            // коментарі й описи фігур не дають, але повторене use обходить їх щоразу
            self.text += 1;
            if self.full() {
                return self.add(Level::Skipped, tr(TOO_BIG), None);
            }
            if !k.is_element() {
                continue;
            }
            let mut c = *c;
            if chosen.is_some_and(|x| x != k) {
                c.hidden = c.hidden.or(Some("Запасний варіант зображення (switch)"));
            }
            self.element(k, &c);
            if self.full() {
                return;
            }
        }
    }

    fn element(&mut self, n: Node<'a, 'i>, up: &Ctx) {
        // чужі простори назв — службові дані редакторів
        if n.tag_name().namespace().is_some_and(|ns| ns != SVG) {
            return;
        }
        let tag = n.tag_name().name();
        match tag {
            "defs" | "symbol" | "clipPath" | "mask" | "marker" | "pattern" | "linearGradient" | "radialGradient" | "meshgradient" | "hatch" | "solidcolor" | "filter" | "style"
            | "metadata" | "title" | "desc" | "view" | "cursor" | "font" | "font-face" | "color-profile" => return,
            "script" => return self.note(tr("Скрипти у файлі не виконуються")),
            "animate" | "animateTransform" | "animateMotion" | "animateColor" | "set" => return self.note(tr("Анімацію не враховано")),
            _ => {}
        }
        let Some(c) = self.open(n, up) else { return };
        match tag {
            "g" | "a" | "switch" => self.children(n, &c),
            "svg" => self.viewport(n, c, (None, None)),
            "use" => self.reuse(n, c),
            "path" | "line" | "rect" | "circle" | "ellipse" | "polyline" | "polygon" => self.leaf(n, tag, &c),
            "text" | "tspan" | "flowRoot" => self.skip(tr("Текст (text): щоб перенести, перетворіть його на криві"), &c),
            "image" => self.skip(tr("Зображення (image)"), &c),
            "foreignObject" | "video" | "audio" | "canvas" | "iframe" => self.skip(tf!("Вбудований вміст ({})", tag), &c),
            _ => self.skip(tf!("Невідомий елемент ({})", tag.chars().take(30).collect::<String>()), &c),
        }
    }

    /// Вкладений svg або symbol: власне вікно перегляду.
    fn viewport(&mut self, n: Node<'a, 'i>, mut c: Ctx, size: (Option<f64>, Option<f64>)) {
        let inner = n.tag_name().name() == "svg";
        let get = |name, base, default| length(n, name, base, default).unwrap_or(default);
        let (x, y) = if inner { (get("x", c.view.0, 0.0), get("y", c.view.1, 0.0)) } else { (0.0, 0.0) };
        let w = size.0.unwrap_or_else(|| get("width", c.view.0, c.view.0));
        let h = size.1.unwrap_or_else(|| get("height", c.view.1, c.view.1));
        c.m = c.m * Affine::translate(pt(x, y));
        match n.attribute("viewBox").map(|v| v.parse::<ViewBox>()) {
            None => c.view = (w, h),
            Some(Ok(b)) if w > 0.0 && h > 0.0 => {
                c.m = c.m * fit(b, aspect(n), w, h);
                c.view = (b.w, b.h);
            }
            Some(_) => c.hidden = c.hidden.or(Some("Вкладене зображення без правильного розміру (viewBox)")),
        }
        self.children(n, &c);
    }

    fn reuse(&mut self, n: Node<'a, 'i>, mut c: Ctx) {
        let Some(href) = n.attribute("href").or(n.attribute((XLINK, "href"))).map(str::trim) else {
            return self.skip(tr("Копія (use) без посилання на оригінал"), &c);
        };
        let Some(id) = href.strip_prefix('#') else {
            return self.skip(tr("Копія (use) з іншого файла: зовнішні файли не відкриваємо"), &c);
        };
        let Some(&target) = self.ids.get(id) else {
            return self.skip(tr("Копія (use) фігури, якої немає у файлі"), &c);
        };
        // чи лежить копія у власному оригіналі: за місцем у файлі, бо предків можуть бути сотні тисяч
        if self.stack.contains(&target.id()) || target.range().contains(&n.range().start) {
            return self.skip(tr("Копія (use), що містить сама себе"), &c);
        }
        let (Some(x), Some(y)) = (length(n, "x", c.view.0, 0.0), length(n, "y", c.view.1, 0.0)) else {
            return self.skip(tr("Копія (use): зіпсовані розміри"), &c);
        };
        c.m = c.m * Affine::translate(pt(x, y));
        self.stack.push(target.id());
        if matches!(target.tag_name().name(), "symbol" | "svg") {
            let size = |name, base| length(n, name, base, f64::NAN).filter(|v| v.is_finite());
            let size = (size("width", c.view.0), size("height", c.view.1));
            if let Some(c) = self.open(target, &c) {
                self.viewport(target, c, size);
            }
        } else {
            self.element(target, &c);
        }
        self.stack.pop();
    }

    fn leaf(&mut self, n: Node<'a, 'i>, tag: &str, c: &Ctx) {
        if let Some(why) = c.hidden {
            return self.skip(tr(why), c);
        }
        if !c.visible {
            return self.skip(tr("Прихований об'єкт (visibility)"), c);
        }
        let color = match (c.stroke, c.fill) {
            (Ink::Rgb(v) | Ink::Pattern(v), _) | (Ink::None, Ink::Rgb(v) | Ink::Pattern(v)) => v,
            (Ink::None, Ink::None) => return self.skip(tr("Невидима фігура: немає ні обведення, ні заливки"), c),
        };
        let k = c.m.det().abs().sqrt();
        if !(k.is_finite() && k > 1e-12) {
            return self.skip(tr("Фігуру стиснуто перетворенням у лінію або точку"), c);
        }
        let (local, flaw) = match geometry(n, tag, c.view, SAME / k) {
            Ok(v) => v,
            Err(why) => return self.skip(format!("{} ({tag})", tr(why)), c),
        };
        let shapes: Vec<Shape> = local.iter().filter(|s| s.is_finite()).flat_map(|s| s.transform(&c.m)).map(round_ellipse).collect();
        if shapes.is_empty() || !local.iter().all(Shape::is_finite) || !shapes.iter().all(Shape::is_finite) {
            return self.skip(tf!("Зіпсовані координати ({})", tag), c);
        }
        let layer = c.layer.unwrap_or_else(|| {
            let name = hex(color);
            self.names.get(&name).copied().unwrap_or_else(|| self.named(name))
        });
        if self.painted.insert(layer) {
            self.doc.layers[layer].color = color;
        } else if self.doc.layers[layer].color != color {
            self.add(Level::Note, tr("Власний колір об'єктів не збережено: показано колір шару"), Some(layer));
        }
        for (yes, level, text) in [
            (flaw.is_some(), Level::Changed, flaw.unwrap_or_default()),
            (c.stroke == Ink::None, Level::Changed, "Заливка без обведення: взято її контур"),
            (c.stroke != Ink::None && c.fill != Ink::None && tag != "line", Level::Changed, "Заливку не перенесено: лишився контур"),
            (matches!(c.stroke, Ink::Pattern(_)) || matches!(c.fill, Ink::Pattern(_)), Level::Changed, "Градієнт або візерунок не перенесено"),
            (c.dashed && c.stroke != Ink::None, Level::Changed, "Пунктир (stroke-dasharray) став суцільною лінією"),
            (c.wide && c.stroke != Ink::None, Level::Note, "Товщину ліній не враховано: взято середину лінії"),
        ] {
            if yes {
                self.add(level, tr(text), Some(layer));
            }
        }
        self.seen += 1;
        self.doc.objects.extend(shapes.into_iter().map(|shape| Object { layer, shape, groups: vec![] }));
    }
}

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Скільки міліметрів в одиниці; None — без одиниць або відносна.
fn absolute(unit: LengthUnit) -> Option<f64> {
    Some(match unit {
        LengthUnit::Mm => 1.0,
        LengthUnit::Cm => 10.0,
        LengthUnit::In => 25.4,
        LengthUnit::Pt => 25.4 / 72.0,
        LengthUnit::Pc => 25.4 / 6.0,
        LengthUnit::Px => PX,
        _ => return None,
    })
}

/// Розмір у власних одиницях елемента; None — зіпсований.
fn length(n: Node, name: &str, base: f64, default: f64) -> Option<f64> {
    let Some(v) = n.attribute(name).map(str::trim).filter(|v| *v != "auto") else { return Some(default) };
    let l = v.parse::<Length>().ok()?;
    match l.unit {
        LengthUnit::None => Some(l.number),
        LengthUnit::Percent => Some(l.number / 100.0 * base),
        u => absolute(u).map(|k| l.number * (k / PX)),
    }
}

/// Числа зі списку; другий результат — чи список цілий.
fn numbers(s: &str) -> (Vec<f64>, bool) {
    let mut out = vec![];
    for v in NumberListParser::from(s) {
        match v {
            Ok(v) => out.push(v),
            Err(_) => return (out, false),
        }
    }
    (out, true)
}

fn aspect(n: Node) -> AspectRatio {
    n.attribute("preserveAspectRatio").and_then(|v| v.parse().ok()).unwrap_or_default()
}

/// viewBox → прямокутник w × h за правилом preserveAspectRatio.
fn fit(b: ViewBox, par: AspectRatio, w: f64, h: f64) -> Affine {
    let (sx, sy) = (w / b.w, h / b.h);
    let (kx, ky) = match par.align {
        Align::None => return Affine::scale(sx, sy) * Affine::translate(pt(-b.x, -b.y)),
        Align::XMinYMin => (0.0, 0.0),
        Align::XMidYMin => (0.5, 0.0),
        Align::XMaxYMin => (1.0, 0.0),
        Align::XMinYMid => (0.0, 0.5),
        Align::XMidYMid => (0.5, 0.5),
        Align::XMaxYMid => (1.0, 0.5),
        Align::XMinYMax => (0.0, 1.0),
        Align::XMidYMax => (0.5, 1.0),
        Align::XMaxYMax => (1.0, 1.0),
    };
    let s = if par.slice { sx.max(sy) } else { sx.min(sy) };
    Affine::translate(pt((w - b.w * s) * kx, (h - b.h * s) * ky)) * Affine::scale(s, s) * Affine::translate(pt(-b.x, -b.y))
}

/// Фігури елемента у його власних координатах і зауваження, якщо файл трохи зіпсовано.
fn geometry(n: Node, tag: &str, view: (f64, f64), tol: f64) -> Result<(Vec<Shape>, Option<&'static str>), &'static str> {
    const BAD: &str = "Зіпсовані розміри";
    const EMPTY: &str = "Порожня фігура";
    let diagonal = view.0.hypot(view.1) / std::f64::consts::SQRT_2;
    let x = |name, default| length(n, name, view.0, default).ok_or(BAD);
    let y = |name, default| length(n, name, view.1, default).ok_or(BAD);
    let shapes = match tag {
        "line" => vec![Shape::Line { a: pt(x("x1", 0.0)?, y("y1", 0.0)?), b: pt(x("x2", 0.0)?, y("y2", 0.0)?) }],
        "circle" => {
            let r = length(n, "r", diagonal, 0.0).ok_or(BAD)?;
            if r <= 0.0 {
                return Err(EMPTY);
            }
            vec![Shape::Circle { c: pt(x("cx", 0.0)?, y("cy", 0.0)?), r }]
        }
        "ellipse" => {
            let (rx, ry) = (x("rx", f64::NAN)?, y("ry", f64::NAN)?);
            let (rx, ry) = (if rx.is_nan() { ry } else { rx }, if ry.is_nan() { rx } else { ry });
            if !(rx > 0.0 && ry > 0.0) {
                return Err(EMPTY);
            }
            vec![Shape::Ellipse { c: pt(x("cx", 0.0)?, y("cy", 0.0)?), u: pt(rx, 0.0), v: pt(0.0, ry), start: 0.0, sweep: TAU }]
        }
        "rect" => {
            let (x0, y0, w, h) = (x("x", 0.0)?, y("y", 0.0)?, x("width", 0.0)?, y("height", 0.0)?);
            let (rx, ry) = (x("rx", f64::NAN)?, y("ry", f64::NAN)?);
            let (rx, ry) = (if rx.is_nan() { ry } else { rx }, if ry.is_nan() { rx } else { ry });
            if !(w > 0.0 && h > 0.0) {
                return Err(EMPTY);
            }
            let (rx, ry) = (if rx > 0.0 { rx.min(w / 2.0) } else { 0.0 }, if ry > 0.0 { ry.min(h / 2.0) } else { 0.0 });
            let (rx, ry) = if rx > 0.0 && ry > 0.0 { (rx, ry) } else { (0.0, 0.0) };
            let (x1, y1) = (x0 + w, y0 + h);
            let mut o = Contour::new(pt(x0 + rx, y0));
            for (line, arc) in [(pt(x1 - rx, y0), pt(x1, y0 + ry)), (pt(x1, y1 - ry), pt(x1 - rx, y1)), (pt(x0 + rx, y1), pt(x0, y1 - ry)), (pt(x0, y0 + ry), pt(x0 + rx, y0))] {
                o.line(line);
                o.arc(rx, ry, 0.0, false, true, arc, tol);
            }
            o.closed = true;
            o.shapes(tol)
        }
        "polyline" | "polygon" => {
            let (v, ok) = numbers(n.attribute("points").unwrap_or(""));
            if v.len() < 4 {
                return Err(EMPTY);
            }
            let mut o = Contour::new(pt(v[0], v[1]));
            v[2..].as_chunks().0.iter().for_each(|&[x, y]| o.line(pt(x, y)));
            o.closed = tag == "polygon";
            let flaw = (!ok || v.len() % 2 == 1).then_some("Список точок зіпсовано: взято частину до помилки");
            return Ok((o.shapes(tol), flaw)).and_then(|r| if r.0.is_empty() { Err(EMPTY) } else { Ok(r) });
        }
        _ => {
            let (contours, flaw) = path(n.attribute("d").unwrap_or(""), tol);
            let shapes: Vec<_> = contours.into_iter().flat_map(|c| c.shapes(tol)).collect();
            if shapes.is_empty() {
                return Err(if flaw.is_none() { EMPTY } else { "Зіпсований контур" });
            }
            return Ok((shapes, flaw));
        }
    };
    Ok((shapes, None))
}

/// Дуга p(t) = c + u·cos t + v·sin t; для кола u і v — радіуси вздовж осей.
#[derive(Clone, Copy)]
struct Arc {
    c: Pt,
    u: Pt,
    v: Pt,
    start: f64,
    sweep: f64,
    round: bool,
}

impl Arc {
    /// Від кінців до центра (додаток B.2.4 стандарту SVG). None — це пряма.
    fn new(a: Pt, b: Pt, rx: f64, ry: f64, turn: f64, large: bool, positive: bool) -> Option<Arc> {
        let (mut rx, mut ry) = (rx.abs(), ry.abs());
        if !(rx > 0.0 && ry > 0.0) {
            return None;
        }
        let round = (rx - ry).abs() <= 1e-12 * rx;
        let m = if round { Affine::IDENTITY } else { Affine::rotate(turn.to_radians()) };
        let back = Affine { b: m.c, c: m.b, ..m };
        // рахуємо там, де еліпс — одиничне коло
        let half = back.apply_vec((a - b) * 0.5);
        let mut p = pt(half.x / rx, half.y / ry);
        let l = p.len();
        if l > 1.0 {
            (rx, ry, p) = (rx * l, ry * l, p * (1.0 / l));
        }
        let (sin, cos) = (l.min(1.0), (1.0 - l.min(1.0).powi(2)).sqrt());
        let k = cos / sin * if large == positive { -1.0 } else { 1.0 };
        let c = pt(p.y, -p.x) * k;
        let short = 2.0 * sin.atan2(cos);
        let sweep = if large { TAU - short } else { short };
        Some(Arc {
            c: (a + b) * 0.5 + m.apply_vec(pt(c.x * rx, c.y * ry)),
            u: m.apply_vec(pt(rx, 0.0)),
            v: m.apply_vec(pt(0.0, ry)),
            start: (p - c).angle(),
            sweep: if positive { sweep } else { -sweep },
            round,
        })
    }

    /// Дві послідовні частини тієї самої дуги → одна.
    fn join(&self, n: &Arc, tol: f64) -> Option<Arc> {
        let (long, short) = (self.u.len().max(self.v.len()), self.u.len().min(self.v.len()));
        // що пласкіший еліпс, то сильніше похибка запису зсуває його центр
        let tol = tol * long / short;
        let same = self.round == n.round && self.c.dist(n.c) <= tol && self.u.dist(n.u) <= tol && self.v.dist(n.v) <= tol;
        let sweep = self.sweep + n.sweep;
        let ok = same && self.sweep * n.sweep > 0.0 && sweep.abs() <= TAU + 1e-6;
        let mix = |a: Pt, b: Pt| a + (b - a) * (n.sweep / sweep);
        ok.then(|| Arc { c: mix(self.c, n.c), u: mix(self.u, n.u), v: mix(self.v, n.v), sweep, ..*self })
    }

    /// Уточнює кути так, щоб дуга проходила через свої кінці.
    fn through(mut self, a: Pt, b: Pt) -> Arc {
        let angle = |p: Pt| ((p - self.c).dot(self.v) / self.v.dot(self.v)).atan2((p - self.c).dot(self.u) / self.u.dot(self.u));
        let (start, end) = (angle(a), angle(b));
        let slip = (end - start - self.sweep + PI).rem_euclid(TAU) - PI;
        (self.start, self.sweep) = (start, self.sweep + slip);
        self
    }
    fn at(&self, t: f64) -> Pt {
        self.c + self.u * t.cos() + self.v * t.sin()
    }
}

#[derive(Clone, Copy)]
enum Seg {
    Line,
    Arc(Arc),
    Quad(Pt),
    Cubic(Pt, Pt),
}

/// Неперервна лінія з path: початок і відрізки з кінцевими точками.
struct Contour {
    from: Pt,
    segs: Vec<(Seg, Pt)>,
    closed: bool,
}

impl Contour {
    fn new(from: Pt) -> Self {
        Contour { from, segs: vec![], closed: false }
    }
    fn end(&self) -> Pt {
        self.segs.last().map_or(self.from, |s| s.1)
    }
    fn line(&mut self, to: Pt) {
        if to != self.end() {
            self.segs.push((Seg::Line, to));
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn arc(&mut self, rx: f64, ry: f64, turn: f64, large: bool, positive: bool, to: Pt, tol: f64) {
        let from = self.end();
        if from == to {
            return;
        }
        let Some(arc) = Arc::new(from, to, rx, ry, turn, large, positive) else { return self.line(to) };
        if let Some((Seg::Arc(last), end)) = self.segs.last_mut()
            && let Some(whole) = last.join(&arc, tol)
        {
            (*last, *end) = (whole, to);
            return;
        }
        self.segs.push((Seg::Arc(arc), to));
    }
    fn curve(&mut self, seg: Seg, to: Pt) {
        let p = self.end();
        let still = match seg {
            Seg::Quad(a) => a == p,
            Seg::Cubic(a, b) => a == p && b == p,
            _ => true,
        };
        if !still || to != p {
            self.segs.push((seg, to));
        }
    }

    /// Прямі й дуги кола → ламана з дугами, еліптичні дуги → еліпси, криві Безьє → сплайни.
    fn shapes(mut self, tol: f64) -> Vec<Shape> {
        if self.segs.is_empty() {
            return vec![];
        }
        if self.closed && self.end().dist(self.from) <= tol {
            self.segs.last_mut().unwrap().1 = self.from;
        } else if self.closed {
            self.line(self.from);
        }
        // замкнений контур може починатися посеред дуги
        if let (true, [(Seg::Arc(first), end), .., (Seg::Arc(last), _)]) = (self.closed, &self.segs[..])
            && let Some(whole) = last.join(first, tol).filter(|a| a.sweep.abs() < 1.75 * PI)
        {
            self.from = *end;
            self.segs.remove(0);
            *self.segs.last_mut().unwrap() = (Seg::Arc(whole), self.from);
        }
        let kind = |s: &Seg| match s {
            Seg::Line => 0,
            Seg::Arc(a) if a.round => 0,
            Seg::Arc(_) => 1,
            _ => 2,
        };
        let whole = self.segs.iter().all(|s| kind(&s.0) == 0);
        let (mut out, mut from) = (vec![], self.from);
        for run in self.segs.chunk_by(|a, b| kind(&a.0) == kind(&b.0) && kind(&a.0) != 1) {
            let to = run[run.len() - 1].1;
            match (kind(&run[0].0), run[0].0) {
                (1, Seg::Arc(a)) => {
                    let full = a.sweep.abs() > PI && from.dist(to) <= tol;
                    let a = if full { Arc { sweep: TAU.copysign(a.sweep), ..a } } else { a.through(from, to) };
                    out.push(Shape::Ellipse { c: a.c, u: a.u, v: a.v, start: a.start, sweep: a.sweep });
                }
                (0, _) => out.push(polyline(from, run, self.closed && whole, tol)),
                _ => out.extend(spline(from, run)),
            }
            from = to;
        }
        out
    }
}

fn polyline(from: Pt, run: &[(Seg, Pt)], closed: bool, tol: f64) -> Shape {
    match run {
        [(Seg::Line, b)] if !closed => return Shape::Line { a: from, b: *b },
        [(Seg::Arc(a), b)] => {
            if a.sweep.abs() > PI && from.dist(*b) <= tol {
                return Shape::Circle { c: a.c, r: a.u.x };
            }
            let a = a.through(from, *b);
            return Shape::Arc { c: a.c, r: a.u.x, start: a.start, sweep: a.sweep };
        }
        _ => {}
    }
    let (mut v, mut p) = (vec![], from);
    for &(seg, to) in run {
        match seg {
            // майже повне коло bulge передає неточно, а повне — ніяк: ділимо навпіл
            Seg::Arc(a) if a.sweep.abs() > 1.75 * PI => {
                let bulge = (a.sweep / 8.0).tan();
                v.extend([Vertex { p, bulge }, Vertex { p: a.at(a.start + a.sweep / 2.0), bulge }]);
            }
            Seg::Arc(a) => v.push(Vertex { p, bulge: (a.through(p, to).sweep / 4.0).tan() }),
            _ => v.push(Vertex { p, bulge: 0.0 }),
        }
        p = to;
    }
    if !closed {
        v.push(Vertex { p, bulge: 0.0 });
    }
    Shape::Path { v, closed }
}

/// Ланцюг кривих Безьє — це точно B-сплайн, де кожен вузол повторено стільки разів, який степінь.
fn spline(from: Pt, run: &[(Seg, Pt)]) -> Option<Shape> {
    let degree = if run.iter().all(|s| matches!(s.0, Seg::Quad(_))) { 2 } else { 3 };
    let (mut ctrl, mut knots, mut p) = (vec![from], vec![0.0; degree + 1], from);
    for (i, &(seg, to)) in run.iter().enumerate() {
        match seg {
            Seg::Quad(q) if degree == 2 => ctrl.extend([q, to]),
            Seg::Quad(q) => ctrl.extend([p + (q - p) * (2.0 / 3.0), to + (q - to) * (2.0 / 3.0), to]),
            Seg::Cubic(a, b) => ctrl.extend([a, b, to]),
            _ => {}
        }
        knots.extend(std::iter::repeat_n((i + 1) as f64, degree));
        p = to;
    }
    knots.push(run.len() as f64);
    Spline::new(degree, knots, ctrl, vec![]).map(Shape::Spline)
}

/// Контури з атрибута d; другий результат — чому прочитано не все.
fn path(d: &str, tol: f64) -> (Vec<Contour>, Option<&'static str>) {
    let (mut out, mut flaw) = (vec![], None);
    let mut o = Contour::new(pt(0.0, 0.0));
    // керівна точка попередньої кривої: для S — кубічної, для T — квадратичної
    let (mut cubic, mut quad) = (None, None);
    for (n, seg) in PathParser::from(d).enumerate() {
        let Ok(seg) = seg else {
            flaw = Some("Контур зіпсовано: взято частину до помилки");
            break;
        };
        if n >= MAX_SEGMENTS {
            flaw = Some("Контур завеликий: взято лише його початок");
            break;
        }
        if o.closed {
            let next = Contour::new(o.from);
            out.push(std::mem::replace(&mut o, next));
        }
        let p = o.end();
        let to = |abs: bool, x: f64, y: f64| if abs { pt(x, y) } else { p + pt(x, y) };
        let (old_cubic, old_quad) = (cubic.take(), quad.take());
        match seg {
            PathSegment::MoveTo { abs, x, y } => {
                let next = Contour::new(to(abs, x, y));
                out.push(std::mem::replace(&mut o, next));
            }
            PathSegment::LineTo { abs, x, y } => o.line(to(abs, x, y)),
            PathSegment::HorizontalLineTo { abs, x } => o.line(pt(if abs { x } else { p.x + x }, p.y)),
            PathSegment::VerticalLineTo { abs, y } => o.line(pt(p.x, if abs { y } else { p.y + y })),
            PathSegment::CurveTo { abs, x1, y1, x2, y2, x, y } => {
                let b = to(abs, x2, y2);
                cubic = Some(b);
                o.curve(Seg::Cubic(to(abs, x1, y1), b), to(abs, x, y));
            }
            PathSegment::SmoothCurveTo { abs, x2, y2, x, y } => {
                let b = to(abs, x2, y2);
                cubic = Some(b);
                o.curve(Seg::Cubic(old_cubic.map_or(p, |c| p * 2.0 - c), b), to(abs, x, y));
            }
            PathSegment::Quadratic { abs, x1, y1, x, y } => {
                let q = to(abs, x1, y1);
                quad = Some(q);
                o.curve(Seg::Quad(q), to(abs, x, y));
            }
            PathSegment::SmoothQuadratic { abs, x, y } => {
                let q = old_quad.map_or(p, |c| p * 2.0 - c);
                quad = Some(q);
                o.curve(Seg::Quad(q), to(abs, x, y));
            }
            PathSegment::EllipticalArc { abs, rx, ry, x_axis_rotation, large_arc, sweep, x, y } => o.arc(rx, ry, x_axis_rotation, large_arc, sweep, to(abs, x, y), tol),
            PathSegment::ClosePath { .. } => o.closed = true,
        }
    }
    out.push(o);
    (out, flaw)
}

/// Еліпс, що після перетворення став колом, — знову коло або дуга.
fn round_ellipse(s: Shape) -> Shape {
    match s {
        Shape::Ellipse { c, u, v, start, sweep } if (u.len() - v.len()).abs() <= 1e-9 * u.len() && u.dot(v).abs() <= 1e-9 * u.dot(u) => {
            if sweep.abs() >= TAU - 1e-9 {
                return Shape::Circle { c, r: u.len() };
            }
            let turn = if u.x * v.y - u.y * v.x < 0.0 { -1.0 } else { 1.0 };
            Shape::Arc { c, r: u.len(), start: (u * start.cos() + v * start.sin()).angle(), sweep: sweep * turn }
        }
        s => s,
    }
}

// ---------------------------------------------------------------- запис

/// Документ (мм) → SVG у міліметрах із шарами Inkscape. Що довелося змінити, записано коментарем на початку файла.
pub fn write_svg(doc: &Document) -> Result<Vec<u8>, String> {
    write_svg_report(doc).map(|r| r.0)
}

/// Те саме, але зі звітом для людини.
pub fn write_svg_report(doc: &Document) -> Result<(Vec<u8>, Report), String> {
    let mut groups = vec![String::new(); doc.layers.len()];
    for (i, o) in doc.objects.iter().enumerate() {
        let layer = doc.layers.get(o.layer).ok_or_else(|| tf!("Об'єкт {} належить до шару, якого немає в документі.", i + 1))?;
        if !o.shape.is_finite() {
            return Err(tf!("Об'єкт {} на шарі «{}»: зіпсовані координати або розміри, зберегти його неможливо.", i + 1, layer.name));
        }
    }
    let b = doc.bounds().unwrap_or(Bounds { min: pt(0.0, 0.0), max: pt(0.0, 0.0) });
    // кути аркуша — рівно на сітці шести знаків, щоб зсув не додавав похибки
    let grid = |v: f64| (v * 1e6).round() / 1e6;
    let origin = pt(grid(b.min.x), grid(b.min.y));
    let size = |v: f64| if grid(v) > 0.0 { grid(v) } else { 1.0 };
    let (w, h) = (size(b.max.x - origin.x), size(b.max.y - origin.y));
    let mut report = Report::default();
    let pen = Pen { left: origin.x, top: origin.y + h };
    for o in &doc.objects {
        let layer = &doc.layers[o.layer].name;
        report.seen += 1;
        match pen.shape(&mut groups[o.layer], &o.shape) {
            Ok(None) => {}
            Ok(Some(why)) if report.items.len() < MAX_ITEMS => report.add(Level::Changed, tr(why), layer),
            Ok(Some(why)) => report.add(Level::Changed, tr(why), ""),
            Err(why) => {
                report.skipped += 1;
                report.add(Level::Skipped, tr(why), if report.items.len() < MAX_ITEMS { layer } else { "" });
                continue;
            }
        }
        report.imported += 1;
    }
    let mut body = String::new();
    for (i, (l, g)) in doc.layers.iter().zip(&groups).enumerate() {
        let mut color = l.color;
        if color == [255; 3] {
            color = [0; 3];
            if report.items.len() < MAX_ITEMS {
                report.add(Level::Note, tr("Білий колір шару записано чорним: на білому аркуші білих ліній не видно"), &l.name);
            } else {
                report.add(Level::Note, tr(OTHER), "");
            }
        }
        let style = if l.visible { "" } else { r#" style="display:none""# };
        let _ = writeln!(
            body,
            r#"<g inkscape:groupmode="layer" id="layer{}" inkscape:label="{}"{style} fill="none" stroke="{}" stroke-width="0.5">
{g}</g>"#,
            i + 1,
            escape(&l.name),
            hex(color)
        );
    }
    report.items.sort_by_key(|i| i.level);
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    if !report.items.is_empty() {
        out.push_str("<!-- Rizak:\n");
        for i in &report.items {
            // подвійний дефіс у коментарі XML заборонено
            let _ = writeln!(out, "{}", escape(&tf!("{} (шар «{}», {} шт.)", i.text, i.layer, i.count)).replace('-', "\u{2011}"));
        }
        out.push_str("-->\n");
    }
    let (w, h) = (num(w), num(h));
    let _ = write!(out, r#"<svg xmlns="{SVG}" xmlns:inkscape="{INKSCAPE}" width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}" {ORIGIN}="{} {}">"#, num(origin.x), num(origin.y));
    out.push('\n');
    out.push_str(&body);
    out.push_str("</svg>\n");
    Ok((out.into_bytes(), report))
}

/// Текст для атрибута; знаки, яких XML не допускає, замінюємо.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => {
                let _ = write!(out, "&#{};", c as u32);
            }
            c if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') => out.push('_'),
            c => out.push(c),
        }
    }
    out
}

/// Щонайбільше шість знаків після крапки, без зайвих нулів.
fn num(v: f64) -> String {
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// Переводить точки креслення на аркуш: вісь Y донизу, початок у лівому верхньому куті.
struct Pen {
    left: f64,
    top: f64,
}

impl Pen {
    fn at(&self, p: Pt) -> (String, String) {
        (num(p.x - self.left), num(self.top - p.y))
    }
    fn put(&self, d: &mut String, cmd: &str, points: &[Pt]) {
        d.push_str(cmd);
        for (i, p) in points.iter().enumerate() {
            let (x, y) = self.at(*p);
            let _ = write!(d, "{}{x} {y}", if i > 0 { " " } else { "" });
        }
    }

    /// Дуга еліпса частинами щонайбільше по чверті: коротка частина передає центр точно, а дуга майже в пів кола чи в повне — ні.
    fn arc(&self, d: &mut String, e: &Axes, start: f64, sweep: f64, end: Pt) {
        let n = (sweep.abs() / FRAC_PI_2 - 1e-9).ceil().max(1.0) as usize;
        // додатний напрямок у кресленні на аркуші з віссю Y донизу стає від'ємним
        let flag = (sweep * e.hand < 0.0) as u8;
        for i in 1..=n {
            let p = if i == n { end } else { e.c + e.u * (start + sweep * i as f64 / n as f64).cos() + e.v * (start + sweep * i as f64 / n as f64).sin() };
            let (x, y) = self.at(p);
            let _ = write!(d, "A{} {} {} 0 {flag} {x} {y}", num(e.rx), num(e.ry), num(e.turn));
        }
    }

    /// Ok(Some) — записано зі зміною, Err — не записано.
    fn shape(&self, out: &mut String, s: &Shape) -> Result<Option<&'static str>, &'static str> {
        const THIN: &str = "vector-effect=\"non-scaling-stroke\"";
        const TINY: &str = "Фігура менша за 0,000001 мм";
        const ROUGH: &str = "Криву такого виду SVG не має: записано ламаною з точністю 0,001 мм";
        let mut d = String::new();
        let mut note = None;
        match s {
            Shape::Line { a, b } => {
                let ((x1, y1), (x2, y2)) = (self.at(*a), self.at(*b));
                let _ = writeln!(out, r#"<line x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" {THIN}/>"#);
                return Ok(None);
            }
            Shape::Circle { c, r } => return self.circle(out, *c, *r, THIN).ok_or(TINY).map(|_| None),
            Shape::Arc { c, r, sweep, .. } if sweep.abs() >= TAU - 1e-9 => return self.circle(out, *c, *r, THIN).ok_or(TINY).map(|_| None),
            Shape::Arc { c, r, start, sweep } => {
                self.put(&mut d, "M", &[*c + Pt::polar(*start) * *r]);
                self.arc(&mut d, &Axes::circle(*c, *r), *start, *sweep, *c + Pt::polar(start + sweep) * *r);
            }
            Shape::Ellipse { c, u, v, start, sweep } => {
                let e = Axes::new(*c, *u, *v);
                let full = sweep.abs() >= TAU - 1e-9;
                if num(e.rx) == "0" {
                    return Err(TINY);
                }
                if num(e.ry) == "0" || (!full && e.ry < e.rx * 2e-3) {
                    // дуже пласку дугу за шістьма знаками вже не відновити
                    self.put(&mut d, "M", &s.flatten(1e-3));
                    note = Some(ROUGH);
                } else if full {
                    let (x, y) = self.at(*c);
                    let turn = if num(e.turn) == "0" { String::new() } else { format!(r#" transform="rotate({} {x} {y})""#, num(e.turn)) };
                    let _ = writeln!(out, r#"<ellipse cx="{x}" cy="{y}" rx="{}" ry="{}"{turn} {THIN}/>"#, num(e.rx), num(e.ry));
                    return Ok(None);
                } else {
                    let at = |t: f64| *c + *u * t.cos() + *v * t.sin();
                    self.put(&mut d, "M", &[at(*start)]);
                    self.arc(&mut d, &Axes { u: *u, v: *v, ..e }, *start, *sweep, at(start + sweep));
                }
            }
            Shape::Path { v, closed } => {
                self.put(&mut d, "M", &[v[0].p]);
                for i in 0..if *closed { v.len() } else { v.len() - 1 } {
                    let (a, b, bulge) = (v[i].p, v[(i + 1) % v.len()].p, v[i].bulge);
                    // прогин, менший за точність запису, — це пряма
                    if (bulge * a.dist(b)).abs() < 1e-6 {
                        if i + 1 < v.len() {
                            self.put(&mut d, "L", &[b]);
                        }
                        continue;
                    }
                    let k = (1.0 - bulge * bulge) / (4.0 * bulge);
                    let c = (a + b) * 0.5 + pt(a.y - b.y, b.x - a.x) * k;
                    self.arc(&mut d, &Axes::circle(c, a.dist(c)), (a - c).angle(), 4.0 * bulge.atan(), b);
                }
                if *closed {
                    d.push('Z');
                }
            }
            Shape::Spline(s) if s.degree() <= 3 && s.weights().windows(2).all(|w| w[0] == w[1]) => {
                let cmd = ["", "L", "Q", "C"][s.degree()];
                let mut last = None;
                let mut first = None;
                for b in beziers(s) {
                    let (from, to) = (self.at(b[0]), self.at(b[s.degree()]));
                    if last.as_ref() != Some(&from) {
                        self.put(&mut d, "M", &b[..1]);
                        first = Some(from);
                    }
                    self.put(&mut d, cmd, &b[1..=s.degree()]);
                    last = Some(to);
                }
                if first == last && d.matches('M').count() == 1 {
                    d.push('Z');
                }
            }
            Shape::Spline(s) => {
                self.put(&mut d, "M", &s.flatten(1e-3));
                note = Some(ROUGH);
            }
        }
        let _ = writeln!(out, r#"<path d="{d}" {THIN}/>"#);
        Ok(note)
    }

    fn circle(&self, out: &mut String, c: Pt, r: f64, thin: &str) -> Option<()> {
        let ((x, y), r) = (self.at(c), num(r));
        (r != "0").then(|| {
            let _ = writeln!(out, r#"<circle cx="{x}" cy="{y}" r="{r}" {thin}/>"#);
        })
    }
}

/// Еліпс, як його описує SVG: півосі й поворот у градусах на аркуші.
struct Axes {
    c: Pt,
    u: Pt,
    v: Pt,
    rx: f64,
    ry: f64,
    turn: f64,
    /// Чи йде параметр проти годинникової (+1) у кресленні.
    hand: f64,
}

impl Axes {
    fn circle(c: Pt, r: f64) -> Axes {
        Axes { c, u: pt(r, 0.0), v: pt(0.0, r), rx: r, ry: r, turn: 0.0, hand: 1.0 }
    }
    /// Головні осі зі спряжених півосей.
    fn new(c: Pt, u: Pt, v: Pt) -> Axes {
        let t = 0.5 * (2.0 * u.dot(v)).atan2(u.dot(u) - v.dot(v));
        let (a, b) = (u * t.cos() + v * t.sin(), v * t.cos() - u * t.sin());
        Axes { c, u, v, rx: a.len(), ry: b.len(), turn: -a.angle().to_degrees(), hand: if u.x * v.y - u.y * v.x < 0.0 { -1.0 } else { 1.0 } }
    }
}

/// Криві Безьє, з яких складається нераціональний сплайн степеня до 3: по одній на проміжок між вузлами.
fn beziers(s: &Spline) -> impl Iterator<Item = [Pt; 4]> + '_ {
    let (p, k, c) = (s.degree(), s.knots(), s.ctrl());
    (p..c.len()).filter(move |&i| k[i] < k[i + 1]).map(move |span| {
        let mut out = [pt(0.0, 0.0); 4];
        for (n, out) in out.iter_mut().enumerate().take(p + 1) {
            // полярна форма: n аргументів — кінець проміжку, решта — початок
            let mut d = [pt(0.0, 0.0); 4];
            d[..=p].copy_from_slice(&c[span - p..=span]);
            for r in 1..=p {
                let t = if r <= n { k[span + 1] } else { k[span] };
                for j in (r..=p).rev() {
                    let i = span - p + j;
                    let a = (t - k[i]) / (k[i + p + 1 - r] - k[i]);
                    d[j] = d[j - 1] * (1.0 - a) + d[j] * a;
                }
            }
            *out = d[p];
        }
        out
    })
}
