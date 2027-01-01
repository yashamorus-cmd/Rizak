use crate::Font;
use crate::glyph::{self, Glyph};
use rizak_core::{Affine, Bounds, Shape, tf, tr};
use rustybuzz::ttf_parser::{GlyphId, Tag};
use rustybuzz::{Direction, Face, Feature, Script, ShapePlan, UnicodeBuffer, script, shape_with_plan};
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use unicode_bidi::BidiInfo;
use unicode_script::UnicodeScript;

/// Близько 25 сторінок: для напису на виробі більше не буває.
const MAX_CHARS: usize = 50_000;
/// Точок у всьому написі — до сотні мегабайтів.
const MAX_POINTS: usize = 3_000_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextOptions {
    /// Кегль (сторона квадрата em) у міліметрах — те саме, що font-size у SVG, а не висота літер: великі літери
    /// зазвичай заввишки 0,7 кегля. Щоб задати саме їх висоту — Font::size_for_cap_height.
    pub size: f64,
    /// Відстань між базовими лініями в частках кегля.
    pub line_spacing: f64,
    /// Додаткова відстань між літерами, мм; може бути від'ємною. Коли не нуль, лігатури вимкнено.
    pub letter_spacing: f64,
    /// Рядки вирівнюються між собою: найширший завжди починається з x = 0.
    pub align: Align,
    pub kerning: bool,
}

impl Default for TextOptions {
    fn default() -> Self {
        TextOptions { size: 10.0, line_spacing: 1.2, letter_spacing: 0.0, align: Align::Left, kerning: true }
    }
}

/// Початок координат — ліворуч на базовій лінії першого рядка, Y угору.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextShapes {
    /// Кожен контур — один замкнений об'єкт: ламана, якщо в ньому самі прямі, інакше сплайн. За порядком рядків і літер.
    pub shapes: Vec<Shape>,
    /// Для кожної фігури — номер рядка й номер літери в ньому, від нуля зліва направо; пробіли теж рахуються.
    /// Літера з наголосом чи крапками — одна, лігатура — теж одна.
    pub glyphs: Vec<(usize, usize)>,
    /// Точний габарит контурів.
    pub bounds: Option<Bounds>,
    /// Набірна ширина кожного рядка, мм: з бічними відступами літер, без пробілів наприкінці.
    pub lines: Vec<f64>,
    /// Символи, яких немає в шрифті або які в ньому зіпсовані чи порожні: у контури вони не потрапили. Без повторів.
    pub missing: Vec<char>,
}

struct Placed {
    glyph: Rc<Glyph>,
    letter: usize,
    x: f64,
    y: f64,
}

/// Табуляція — чотири пробіли; рядки ділять \n, \r\n та \r.
pub fn text_to_shapes(font: &Font, text: &str, o: &TextOptions) -> Result<TextShapes, String> {
    let within = |v: f64, min: f64, max: f64, what: &str| if (min..=max).contains(&v) { Ok(()) } else { Err(tf!("{} — від {} до {}", what, min, max)) };
    within(o.size, 0.01, 10_000.0, tr("Розмір тексту, мм"))?;
    within(o.line_spacing, 0.0, 100.0, tr("Міжрядковий інтервал"))?;
    within(o.letter_spacing, -10_000.0, 10_000.0, tr("Відстань між літерами, мм"))?;
    if text.chars().nth(MAX_CHARS).is_some() {
        return Err(tf!("Текст задовгий: понад {} символів", MAX_CHARS));
    }
    let (text, o) = (text.replace("\r\n", "\n").replace('\r', "\n").replace('\t', "    "), *o);
    font.guarded(move |face, stop| Setter::new(face, &o, stop).set(&text, &o))
}

struct Setter<'a, 'f> {
    face: &'a Face<'f>,
    stop: &'a AtomicBool,
    features: Vec<Feature>,
    /// Відстань між літерами в одиницях шрифту.
    spacing: f64,
    plans: HashMap<(bool, Script), ShapePlan>,
    glyphs: HashMap<GlyphId, Option<Rc<Glyph>>>,
    buffer: Option<UnicodeBuffer>,
    points: usize,
    missing: Vec<char>,
    seen: HashSet<char>,
}

impl<'a, 'f> Setter<'a, 'f> {
    fn new(face: &'a Face<'f>, o: &TextOptions, stop: &'a AtomicBool) -> Self {
        let off = |tag: &[u8; 4]| Feature::new(Tag::from_bytes(tag), 0, ..);
        let mut features = vec![];
        if !o.kerning {
            features.push(off(b"kern"));
        }
        if o.letter_spacing != 0.0 {
            features.extend([off(b"liga"), off(b"clig")]);
        }
        let spacing = o.letter_spacing / o.size * f64::from(face.units_per_em());
        Setter { face, stop, features, spacing, plans: HashMap::new(), glyphs: HashMap::new(), buffer: None, points: 0, missing: vec![], seen: HashSet::new() }
    }

    fn set(mut self, text: &str, o: &TextOptions) -> Result<TextShapes, String> {
        let k = o.size / f64::from(self.face.units_per_em());
        let lines = text.split('\n').map(|l| self.line(l.trim_end())).collect::<Result<Vec<_>, _>>()?;
        let widest = lines.iter().map(|l| l.1).fold(0.0, f64::max);
        let mut out = TextShapes { lines: lines.iter().map(|l| l.1 * k).collect(), missing: self.missing, ..Default::default() };
        for (i, (glyphs, width)) in lines.iter().enumerate() {
            let left = match o.align {
                Align::Left => 0.0,
                Align::Center => (widest - width) / 2.0,
                Align::Right => widest - width,
            };
            for g in glyphs {
                let m = Affine { a: k, d: k, e: (left + g.x) * k, f: g.y * k - i as f64 * o.size * o.line_spacing, ..Affine::IDENTITY };
                out.shapes.extend(g.glyph.shapes.iter().flat_map(|s| s.transform(&m)));
                out.glyphs.resize(out.shapes.len(), (i, g.letter));
                let own = g.glyph.bounds.map(|b| Bounds { min: m.apply(b.min), max: m.apply(b.max) });
                out.bounds = [out.bounds, own].into_iter().flatten().reduce(Bounds::union);
            }
        }
        if out.shapes.iter().all(Shape::is_finite) { Ok(out) } else { Err(tr("Шрифт зіпсований: у літер неможливі розміри").into()) }
    }

    /// Літери рядка та його ширина в одиницях шрифту.
    fn line(&mut self, line: &str) -> Result<(Vec<Placed>, f64), String> {
        let (mut out, mut x, mut spaced, mut letter) = (vec![], 0.0, false, 0);
        for (range, rtl, script) in runs(line) {
            let text = &line[range];
            let shaped = self.shape(text, rtl, script);
            let glyphs: Vec<_> = shaped.glyph_infos().iter().zip(shaped.glyph_positions()).collect();
            let mut starts: Vec<_> = glyphs.iter().map(|g| g.0.cluster as usize).collect();
            starts.sort_unstable();
            starts.dedup();
            for cluster in glyphs.chunk_by(|a, b| a.0.cluster == b.0.cluster) {
                let (from, mut lost, mut drawn) = (x, false, false);
                for (info, at) in cluster {
                    let id = GlyphId(info.glyph_id as u16);
                    let Some(glyph) = Some(id).filter(|id| id.0 != 0).and_then(|id| self.glyph(id)) else {
                        lost = true;
                        continue;
                    };
                    if !glyph.shapes.is_empty() {
                        drawn = true;
                        self.points += glyph.points;
                        out.push(Placed { glyph, letter, x: x + f64::from(at.x_offset), y: f64::from(at.y_offset) });
                    }
                    x += f64::from(at.x_advance);
                }
                if self.points > MAX_POINTS {
                    return Err(tr("Напис завеликий: забагато точок у контурах літер").into());
                }
                if self.stop.load(Ordering::Relaxed) {
                    return Err(String::new()); // відповіді вже ніхто не чекає
                }
                if lost || !drawn {
                    let start = cluster[0].0.cluster as usize;
                    let end = starts.get(starts.partition_point(|s| *s <= start)).copied().unwrap_or(text.len());
                    self.report(&text[start..end], lost, drawn);
                }
                letter += 1;
                if x != from {
                    x += self.spacing;
                    spaced = true;
                }
            }
            self.buffer = Some(shaped.clear());
        }
        Ok((out, if spaced { x - self.spacing } else { x }))
    }

    fn shape(&mut self, text: &str, rtl: bool, script: Script) -> rustybuzz::GlyphBuffer {
        let direction = if rtl { Direction::RightToLeft } else { Direction::LeftToRight };
        let mut buffer = self.buffer.take().unwrap_or_default();
        buffer.push_str(text);
        buffer.set_direction(direction);
        buffer.set_script(script);
        let plan = self.plans.entry((rtl, script)).or_insert_with(|| ShapePlan::new(self.face, direction, Some(script), None, &self.features));
        shape_with_plan(self.face, plan, buffer)
    }

    fn glyph(&mut self, id: GlyphId) -> Option<Rc<Glyph>> {
        match self.glyphs.entry(id) {
            Entry::Occupied(e) => e.get().clone(),
            Entry::Vacant(e) => e.insert(glyph::outline(self.face, id, self.stop).map(Rc::new)).clone(),
        }
    }

    /// Записує, які символи не потрапили в контури.
    fn report(&mut self, text: &str, lost: bool, drawn: bool) {
        let absent = |c: &char| self.face.glyph_index(*c).is_none_or(|id| id.0 == 0);
        // літера могла намалюватися, а наголос над нею — ні
        let some = lost && drawn && text.chars().any(|c| absent(&c));
        for c in text.chars().filter(|c| !invisible(*c) && (!c.is_whitespace() || lost) && (!some || absent(c))) {
            if self.seen.insert(c) {
                self.missing.push(c);
            }
        }
    }
}

/// Символи, які й мають бути невидимими: з'єднувачі, напрямки, вибір варіанта.
fn invisible(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}'..='\u{1160}' | '\u{17b4}'..='\u{17b5}' | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
        | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ffa0}' | '\u{e0000}'..='\u{e0fff}')
}

/// Ділить рядок на шматки одного письма й напрямку, зліва направо: кернінг у шрифтах записано окремо для кожного письма.
fn runs(line: &str) -> Vec<(Range<usize>, bool, Script)> {
    let bidi = BidiInfo::new(line, None);
    let mut out: Vec<(Range<usize>, bool, Option<Script>)> = vec![];
    for p in &bidi.paragraphs {
        let (levels, visual) = bidi.visual_runs(p, p.range.clone());
        for run in visual {
            let (rtl, first) = (levels[run.start].is_rtl(), out.len());
            for (i, c) in line[run.clone()].char_indices() {
                use unicode_script::Script::{Common, Inherited, Unknown};
                let at = run.start + i;
                // цифри й розділові знаки належать до сусіднього письма
                let own = Some(c.script())
                    .filter(|s| !matches!(s, Common | Inherited | Unknown))
                    .and_then(|s| Script::from_iso15924_tag(Tag::from_bytes_lossy(s.short_name().as_bytes())));
                match out[first..].last_mut() {
                    Some((r, _, s)) if own.is_none() || *s == own || s.is_none() => (r.end, *s) = (at + c.len_utf8(), s.or(own)),
                    _ => out.push((at..at + c.len_utf8(), rtl, own)),
                }
            }
            if rtl {
                out[first..].reverse();
            }
        }
    }
    out.into_iter().map(|(r, rtl, s)| (r, rtl, s.unwrap_or(script::COMMON))).collect()
}
