//! Контур літери в одиницях шрифту.
use rizak_core::{Affine, Bounds, Pt, Shape, Spline, Vertex, pt};
use rustybuzz::ttf_parser::{Face, GlyphId, OutlineBuilder, Tag, loca};
use std::sync::atomic::{AtomicBool, Ordering};

/// Точок у літері; у найскладніших справжніх — тисячі.
const MAX_POINTS: usize = 1 << 18;
/// Частин у складеній літері й глибина вкладення: інакше кілька кілобайтів розгортаються в мільярди.
const MAX_PARTS: usize = 2000;
const MAX_DEPTH: usize = 16;

pub(crate) struct Glyph {
    pub shapes: Vec<Shape>,
    pub bounds: Option<Bounds>,
    pub points: usize,
}

/// None — літера зіпсована; порожній список фігур — у ній нічого не намальовано (пробіл).
pub(crate) fn outline(face: &Face, id: GlyphId, stop: &AtomicBool) -> Option<Glyph> {
    let mut pen = Pen { m: Affine::IDENTITY, contours: vec![], points: 0, stop };
    let mut draw = |id, m| {
        pen.m = m;
        let before = pen.contours.len();
        // None буває і в порожньої літери, і посеред зіпсованої
        face.outline_glyph(id, &mut pen).is_some() || pen.contours.len() == before
    };
    let whole = match face.tables().glyf.and_then(|_| table(face, b"glyf")) {
        Some(glyf) => {
            let places = loca::Table::parse(face.tables().maxp.number_of_glyphs, face.tables().head.index_to_location_format, table(face, b"loca")?)?;
            let mut parts = Parts { glyf, places, left: MAX_PARTS, out: vec![] };
            // FreeType і HarfBuzz ставлять лівий край літери туди, куди вказує hmtx, навіть коли координати кажуть інше
            let own = parts.collect(id, Affine::IDENTITY, 0)?;
            let shift = match (face.glyph_hor_side_bearing(own), parts.data(own).and_then(|d| int(d, 2))) {
                (Some(bearing), Some(left)) => f64::from(bearing) - f64::from(left),
                _ => 0.0,
            };
            parts.out.into_iter().all(|(id, m)| draw(id, Affine { e: m.e + shift, ..m }))
        }
        None => draw(id, Affine::IDENTITY),
    };
    let glyph = Glyph {
        bounds: pen.contours.iter().filter_map(Contour::bounds).reduce(Bounds::union),
        points: pen.points,
        shapes: pen.contours.iter().filter_map(Contour::shape).collect(),
    };
    (whole && glyph.shapes.iter().all(Shape::is_finite)).then_some(glyph)
}

fn table<'a>(face: &Face<'a>, tag: &[u8; 4]) -> Option<&'a [u8]> {
    face.raw_face().table(Tag::from_bytes(tag))
}

fn int(d: &[u8], at: usize) -> Option<i16> {
    Some(i16::from_be_bytes(d.get(at..at + 2)?.try_into().ok()?))
}

/// Розбір складених літер (ї = і + крапки) на прості. Свій, бо ttf-parser не обмежує кількості частин.
struct Parts<'a> {
    glyf: &'a [u8],
    places: loca::Table<'a>,
    left: usize,
    out: Vec<(GlyphId, Affine)>,
}

impl<'a> Parts<'a> {
    fn data(&self, id: GlyphId) -> Option<&'a [u8]> {
        self.glyf.get(self.places.glyph_range(id)?)
    }

    /// Повертає літеру, чиїми відступами користуватися.
    fn collect(&mut self, id: GlyphId, m: Affine, depth: usize) -> Option<GlyphId> {
        self.left = self.left.checked_sub(1)?;
        let Some(d) = self.data(id).filter(|d| int(d, 0).is_some_and(|contours| contours < 0)) else {
            self.out.push((id, m));
            return Some(id);
        };
        if depth == MAX_DEPTH {
            return None;
        }
        let (mut own, mut at) = (id, 10);
        loop {
            let (flags, part) = (int(d, at)? as u16, GlyphId(int(d, at + 2)? as u16));
            at += 4;
            let (x, y) = if flags & 1 != 0 { (int(d, at)?, int(d, at + 2)?) } else { (i16::from(*d.get(at)? as i8), i16::from(*d.get(at + 1)? as i8)) };
            at += if flags & 1 != 0 { 4 } else { 2 };
            if flags & 2 == 0 {
                return None; // прив'язка за номерами точок: у справжніх шрифтах не трапляється, а вгадувати місце не можна
            }
            let mut scale = || {
                at += 2;
                Some(f64::from(int(d, at - 2)?) / 16384.0)
            };
            let (a, b, c, dd) = match flags {
                f if f & 0x08 != 0 => scale().map(|k| (k, 0.0, 0.0, k))?,
                f if f & 0x40 != 0 => (scale()?, 0.0, 0.0, scale()?),
                f if f & 0x80 != 0 => (scale()?, scale()?, scale()?, scale()?),
                _ => (1.0, 0.0, 0.0, 1.0),
            };
            // зсув за замовчуванням не масштабується, якщо шрифт не просить іншого
            let (kx, ky) = if flags & 0x1800 == 0x800 { (a.hypot(c), b.hypot(dd)) } else { (1.0, 1.0) };
            let used = self.collect(part, m * Affine { a, b, c, d: dd, e: f64::from(x) * kx, f: f64::from(y) * ky }, depth + 1)?;
            if flags & 0x200 != 0 {
                own = used;
            }
            if flags & 0x20 == 0 {
                return Some(own);
            }
        }
    }
}

enum Seg {
    Line(Pt),
    Quad(Pt, Pt),
    Cubic(Pt, Pt, Pt),
}

impl Seg {
    fn end(&self) -> Pt {
        match *self {
            Seg::Line(p) | Seg::Quad(_, p) | Seg::Cubic(_, _, p) => p,
        }
    }
    /// Керівні точки того самого відрізка як кубічної кривої.
    fn cubic(&self, from: Pt) -> [Pt; 3] {
        match *self {
            Seg::Line(p) => [from + (p - from) * (1.0 / 3.0), from + (p - from) * (2.0 / 3.0), p],
            Seg::Quad(q, p) => [from + (q - from) * (2.0 / 3.0), p + (q - p) * (2.0 / 3.0), p],
            Seg::Cubic(a, b, p) => [a, b, p],
        }
    }
}

struct Contour {
    from: Pt,
    segs: Vec<Seg>,
}

impl Contour {
    fn end(&self) -> Pt {
        self.segs.last().map_or(self.from, Seg::end)
    }
    fn starts(&self) -> impl Iterator<Item = (Pt, &Seg)> {
        std::iter::once(self.from).chain(self.segs.iter().map(Seg::end)).zip(&self.segs)
    }

    /// Один контур — один замкнений об'єкт: із самих прямих — ламана, інакше — сплайн, де прямі ділянки точно прямі.
    /// Ланцюг кривих Безьє — це B-сплайн, де кожен вузол повторено стільки разів, який степінь.
    fn shape(&self) -> Option<Shape> {
        if self.segs.iter().all(|s| matches!(s, Seg::Line(_))) {
            // з двох точок — це лінія туди й назад, без площі
            return (self.segs.len() > 2).then(|| Shape::Path { v: self.starts().map(|(p, _)| Vertex { p, bulge: 0.0 }).collect(), closed: true });
        }
        let degree = if self.segs.iter().any(|s| matches!(s, Seg::Cubic(..))) { 3 } else { 2 };
        let (mut ctrl, mut knots) = (vec![self.from], vec![0.0; degree + 1]);
        for (i, (from, seg)) in self.starts().enumerate() {
            match *seg {
                _ if degree == 3 => ctrl.extend(seg.cubic(from)),
                Seg::Quad(q, to) => ctrl.extend([q, to]),
                _ => ctrl.extend([(from + seg.end()) * 0.5, seg.end()]),
            }
            knots.extend(std::iter::repeat_n((i + 1) as f64, degree));
        }
        knots.push(self.segs.len() as f64);
        Spline::new(degree, knots, ctrl, vec![]).map(Shape::Spline)
    }

    /// Точний габарит за нулями похідної (Shape::bounds міряє криві ламаною з допуском 0,001).
    fn bounds(&self) -> Option<Bounds> {
        let turns = |a: f64, b: f64, c: f64, d: f64| {
            let (k2, k1, k0) = (d - a + (b - c) * 3.0, (a - b * 2.0 + c) * 2.0, b - a);
            let q = -0.5 * (k1 + (k1 * k1 - 4.0 * k2 * k0).max(0.0).sqrt().copysign(k1));
            [q / k2, k0 / q]
        };
        Bounds::of(self.starts().flat_map(|(a, seg)| {
            let [b, c, d] = seg.cubic(a);
            let at = move |t: f64| {
                let s = 1.0 - t;
                a * (s * s * s) + b * (3.0 * s * s * t) + c * (3.0 * s * t * t) + d * (t * t * t)
            };
            let inner = [turns(a.x, b.x, c.x, d.x), turns(a.y, b.y, c.y, d.y)].concat();
            [a, d].into_iter().chain(inner.into_iter().filter(|t| *t > 0.0 && *t < 1.0).map(at))
        }))
    }
}

struct Pen<'a> {
    m: Affine,
    contours: Vec<Contour>,
    points: usize,
    stop: &'a AtomicBool,
}

impl Pen<'_> {
    fn at(&mut self, x: f32, y: f32) -> Pt {
        self.points += 1;
        if self.points > MAX_POINTS || self.stop.load(Ordering::Relaxed) {
            // інакше розбір літери не перервати; ловить Font::guarded, без повідомлення про паніку
            std::panic::resume_unwind(Box::new(()));
        }
        self.m.apply(pt(f64::from(x), f64::from(y)))
    }
    fn add(&mut self, seg: Seg) {
        if let Some(c) = self.contours.last_mut() {
            let p = c.end();
            let still = match seg {
                Seg::Line(to) => to == p,
                Seg::Quad(q, to) => q == p && to == p,
                Seg::Cubic(a, b, to) => a == p && b == p && to == p,
            };
            if !still {
                c.segs.push(seg);
            }
        }
    }
}

impl OutlineBuilder for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close();
        let from = self.at(x, y);
        self.contours.push(Contour { from, segs: vec![] });
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let to = self.at(x, y);
        self.add(Seg::Line(to));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (q, to) = (self.at(x1, y1), self.at(x, y));
        self.add(Seg::Quad(q, to));
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, to) = (self.at(x1, y1), self.at(x2, y2), self.at(x, y));
        self.add(Seg::Cubic(a, b, to));
    }
    /// Контури шрифту завжди замкнені, навіть якщо остання пряма не записана.
    fn close(&mut self) {
        if let Some(from) = self.contours.last().map(|c| c.from) {
            self.add(Seg::Line(from));
        }
    }
}
