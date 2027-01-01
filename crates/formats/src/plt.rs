//! PLT (HPGL) — мова плотерів і різаків. Одна одиниця плотера = 0,025 мм.
use crate::{Import, Level, Report, Units};
use rizak_core::{Document, Layer, Object, Pt, Shape, Spline, Vertex, pt, tf, tr};
use std::collections::{BTreeMap, HashMap};
use std::f64::consts::TAU;
use std::panic::{AssertUnwindSafe, catch_unwind};

const UNIT: f64 = 0.025;
const MAX_OBJECTS: usize = 3_000_000;
const MAX_POINTS: usize = 10_000_000;
/// Більших координат у плотерів не буває; це відсіює й NaN.
const LIMIT: f64 = 1e9;
/// Скільки чисел однієї команди тримати в пам'яті: довгі PD обробляються частинами.
const CHUNK: usize = 1 << 20;
/// Найбільший файл, який записуємо: коло в кілометр радіусом — це десятки кілобайтів чисел.
const MAX_OUT: usize = 1 << 29;
const PEN_COLORS: [[u8; 3]; 8] = [[128, 128, 128], [0, 0, 0], [255, 0, 0], [0, 160, 0], [220, 180, 0], [0, 0, 255], [255, 0, 255], [0, 200, 200]];
/// Налаштування пера, тексту й сторінки: на контури не впливають.
const SETTINGS: &[&[u8; 2]] = &[
    b"VS", b"PW", b"PT", b"FT", b"LA", b"LO", b"SI", b"SR", b"DI", b"DR", b"SL", b"CP", b"SS", b"SA", b"SD", b"AD", b"CF", b"TR", b"MC", b"NP", b"PC", b"CR", b"UL", b"WU", b"PG", b"BP", b"PS",
    b"QL", b"MG", b"IW", b"FR", b"AF", b"AH", b"NR", b"IM", b"ES", b"TD", b"TL", b"LM", b"EC", b"FS", b"AS", b"VA", b"VN", b"SM", b"ST", b"SV", b"WD", b"RF", b"CT", b"AC", b"PP", b"RP", b"OE",
    b"OS", b"OI", b"OP", b"OA", b"OC", b"OD", b"OF", b"OH", b"OW", b"ZZ", b"FC",
];

pub fn read_plt(bytes: Vec<u8>) -> Result<Import, String> {
    catch_unwind(AssertUnwindSafe(|| Plt::default().read(&bytes))).unwrap_or_else(|_| Err(tr("Файл пошкоджено: його не вдалося розібрати.").into()))
}

struct Plt {
    doc: Document,
    report: Report,
    /// Усе зберігаємо в одиницях плотера; у міліметри переводимо наприкінці.
    pos: Pt,
    down: bool,
    rel: bool,
    pen: i64,
    /// Лінія, яку зараз веде перо.
    run: Vec<Vertex>,
    in_poly: bool,
    /// Після PM1: наступна точка починає новий контур, а не продовжує старий.
    fresh: bool,
    sub_start: Pt,
    poly: Vec<(Vec<Vertex>, bool)>,
    /// Одиниці користувача → одиниці плотера: x·scale.x + shift.x.
    scale: Pt,
    shift: Pt,
    sc: Option<([f64; 4], bool)>,
    ip: Option<[f64; 4]>,
    unknown_scale: bool,
    text_end: u8,
    points: usize,
    bad: usize,
    /// Скільки відомих команд зустрілося: жодної — це не PLT.
    commands: usize,
    /// Перо → номер шару.
    pens: HashMap<i64, usize>,
    /// Пропущене: (що, шар) → скільки. Окремо, бо у Report пошук лінійний.
    skips: BTreeMap<(&'static str, usize), usize>,
}

impl Default for Plt {
    fn default() -> Plt {
        Plt {
            doc: Document::default(),
            report: Report::default(),
            pos: pt(0.0, 0.0),
            down: false,
            rel: false,
            pen: 1,
            run: vec![],
            in_poly: false,
            fresh: false,
            sub_start: pt(0.0, 0.0),
            poly: vec![],
            scale: pt(1.0, 1.0),
            shift: pt(0.0, 0.0),
            sc: None,
            ip: None,
            unknown_scale: false,
            text_end: 3,
            points: 0,
            bad: 0,
            commands: 0,
            pens: HashMap::new(),
            skips: BTreeMap::new(),
        }
    }
}

impl Plt {
    fn read(mut self, b: &[u8]) -> Result<Import, String> {
        let mut i = 0;
        let mut params: Vec<f64> = vec![];
        while i < b.len() {
            if b[i] == 0x1b {
                i = skip_escape(b, i + 1);
                continue;
            }
            if !(b[i].is_ascii_alphabetic() && b.get(i + 1).is_some_and(u8::is_ascii_alphabetic)) {
                i += 1;
                continue;
            }
            let cmd = [b[i].to_ascii_uppercase(), b[i + 1].to_ascii_uppercase()];
            i += 2;
            let rest = &b[i..];
            match &cmd {
                b"LB" => {
                    i += rest.iter().position(|c| *c == self.text_end).map_or(rest.len(), |n| n + 1);
                    self.skip("Текст (LB)");
                }
                b"CO" => {
                    let open = rest.iter().position(|c| !c.is_ascii_whitespace()).filter(|n| rest[*n] == b'"');
                    i += open.map_or(0, |n| rest[n + 1..].iter().position(|c| *c == b'"').map_or(rest.len(), |m| n + m + 2));
                }
                b"DT" => {
                    self.text_end = rest.first().copied().filter(|c| *c != b';').unwrap_or(3);
                    i += usize::from(self.text_end != 3);
                }
                b"PE" => i += self.encoded(rest),
                _ => {
                    let moves = matches!(&cmd, b"PU" | b"PD" | b"PA" | b"PR");
                    params.clear();
                    loop {
                        while i < b.len() && (b[i] == b',' || b[i].is_ascii_whitespace()) {
                            i += 1;
                        }
                        let start = i;
                        while i < b.len() && (b[i].is_ascii_digit() || b"+-.".contains(&b[i])) {
                            i += 1;
                        }
                        if i == start {
                            break;
                        }
                        params.push(std::str::from_utf8(&b[start..i]).ok().and_then(|s| s.parse().ok()).unwrap_or(f64::NAN));
                        if moves && params.len() == CHUNK {
                            self.command(&cmd, &params);
                            params.clear();
                        }
                    }
                    self.command(&cmd, &params);
                    continue;
                }
            }
            self.commands += 1;
        }
        if self.commands == 0 {
            return Err(tr("Це не схоже на файл PLT (HPGL): у ньому немає жодної команди.").into());
        }
        self.flush(false);
        for ((text, layer), n) in std::mem::take(&mut self.skips) {
            self.report.add_many(Level::Skipped, tr(text), &self.doc.layers[layer].name, n);
        }
        let mut note = |n: usize, level, text: &str| (n > 0).then(|| self.report.add_many(level, tr(text), "", n));
        note(self.bad, Level::Changed, "Команди із зіпсованими числами пропущено");
        note(usize::from(self.points > MAX_POINTS), Level::Changed, "Креслення завелике: частину точок пропущено");
        note(usize::from(self.unknown_scale), Level::Note, "Масштаб у файлі (SC) залежить від плотера: розмір треба вказати самому");
        self.report.items.sort_by_key(|i| i.level);
        if !self.unknown_scale {
            self.doc.scale(UNIT);
        }
        Ok(Import { doc: self.doc, report: self.report, units: (!self.unknown_scale).then_some(Units::Mm) })
    }

    fn at(&self, x: f64, y: f64) -> Pt {
        pt(x * self.scale.x + self.shift.x, y * self.scale.y + self.shift.y)
    }
    /// Точка з пари чисел: у відносному режимі — від поточної позиції.
    fn point(&self, x: f64, y: f64, rel: bool) -> Pt {
        if rel { self.pos + pt(x * self.scale.x, y * self.scale.y) } else { self.at(x, y) }
    }
    fn ok(p: Pt) -> bool {
        p.x.abs() < LIMIT && p.y.abs() < LIMIT
    }

    fn layer(&mut self) -> usize {
        *self.pens.entry(self.pen).or_insert_with(|| {
            self.doc.layers.push(Layer { name: tf!("Перо {}", self.pen), color: PEN_COLORS[(self.pen.rem_euclid(8)) as usize], visible: true });
            self.doc.layers.len() - 1
        })
    }

    fn skip(&mut self, text: &'static str) {
        self.report.seen += 1;
        self.report.skipped += 1;
        let layer = self.layer();
        *self.skips.entry((text, layer)).or_default() += 1;
    }

    fn emit(&mut self, shape: Shape) {
        if self.doc.objects.len() >= MAX_OBJECTS {
            return self.skip("Креслення завелике: решту пропущено");
        }
        if !shape.is_finite() {
            return self.skip("Об'єкт із зіпсованими розмірами");
        }
        let layer = self.layer();
        if self.pen == 0 {
            self.report.add(Level::Note, tr("Лінії без пера (SP0): плотер їх не малює"), &self.doc.layers[layer].name);
        }
        self.report.seen += 1;
        self.report.imported += 1;
        self.doc.objects.push(Object { layer, shape, groups: vec![] });
    }

    /// Замкнений контур: у режимі багатокутника чекає на команду EP, інакше малюється одразу.
    fn ring(&mut self, v: Vec<Vertex>) {
        if self.in_poly { self.poly.push((v, true)) } else { self.emit(Shape::Path { v, closed: true }) }
    }

    /// Закінчує лінію. end — кінець контуру багатокутника (PM1, PM2): він замикається сам.
    fn flush(&mut self, end: bool) {
        let mut v = std::mem::take(&mut self.run);
        if v.len() < 2 {
            return;
        }
        let met = v.len() > 2 && v[0].p.dist(v[v.len() - 1].p) < 1e-9;
        if met {
            v.pop();
        }
        let closed = met || (end && v.len() > 2 && v[0].p.dist(self.sub_start) < 1e-9);
        if self.in_poly { self.poly.push((v, closed)) } else { self.emit(Shape::Path { v, closed }) }
    }

    /// Рух до точки; bulge — вигин дуги (0 — пряма).
    fn seg(&mut self, to: Pt, bulge: f64) {
        if !Self::ok(to) {
            self.bad += 1;
        } else if self.in_poly && self.fresh {
            (self.fresh, self.pos, self.sub_start) = (false, to, to);
        } else {
            if self.down {
                self.points += 1;
                if self.points <= MAX_POINTS {
                    match self.run.last_mut() {
                        Some(last) => last.bulge = bulge,
                        None => self.run.push(Vertex { p: self.pos, bulge }),
                    }
                    self.run.push(Vertex { p: to, bulge: 0.0 });
                }
            }
            self.pos = to;
        }
    }

    fn moves(&mut self, p: &[f64]) {
        for c in p.chunks(2) {
            match c {
                [x, y] => self.seg(self.point(*x, *y, self.rel), 0.0),
                _ => self.bad += 1,
            }
        }
    }

    /// Дуга від поточної точки навколо центра; кут у градусах, + проти годинникової.
    fn arc(&mut self, c: Pt, degrees: f64) {
        let r = self.pos.dist(c);
        if !(Self::ok(c) && degrees.is_finite() && r > 1e-9 && degrees != 0.0) {
            self.bad += 1;
        } else if degrees.abs() >= 360.0 {
            if self.down {
                self.flush(false);
                self.circle(c, r);
            }
        } else {
            // дугу понад пів кола ділимо навпіл: так bulge лишається в межах ±1
            let n = if degrees.abs() > 180.0 { 2 } else { 1 };
            let a = (degrees / n as f64).to_radians();
            for _ in 0..n {
                let (v, (sin, cos)) = (self.pos - c, a.sin_cos());
                self.seg(c + pt(v.x * cos - v.y * sin, v.x * sin + v.y * cos), (a / 4.0).tan());
            }
        }
    }

    fn circle(&mut self, c: Pt, r: f64) {
        if self.in_poly {
            self.ring(vec![Vertex { p: c - pt(r, 0.0), bulge: 1.0 }, Vertex { p: c + pt(r, 0.0), bulge: 1.0 }]);
        } else {
            self.emit(Shape::Circle { c, r });
        }
    }

    /// Напрям кутів змінюється, якщо масштаб дзеркалить одну з осей.
    fn turn(&self) -> f64 {
        (self.scale.x * self.scale.y).signum()
    }

    fn command(&mut self, cmd: &[u8; 2], p: &[f64]) {
        let first = p.first().copied();
        self.commands += 1;
        let uneven = (self.scale.x.abs() - self.scale.y.abs()).abs() > 1e-9 * self.scale.x.abs();
        let rel = matches!(cmd, b"AR" | b"RT" | b"ER" | b"RR" | b"BR");
        match cmd {
            b"IN" | b"DF" => {
                self.flush(false);
                (self.in_poly, self.fresh, self.rel, self.down, self.text_end) = (false, false, false, false, 3);
                (self.scale, self.shift, self.sc, self.ip) = (pt(1.0, 1.0), pt(0.0, 0.0), None, None);
                if cmd == b"IN" {
                    self.pos = pt(0.0, 0.0);
                }
            }
            b"SP" => {
                self.flush(false);
                self.pen = first.unwrap_or(0.0).clamp(0.0, 255.0) as i64;
            }
            b"PU" | b"PD" | b"PA" | b"PR" => {
                match cmd {
                    b"PU" => {
                        self.down = false;
                        self.flush(false);
                    }
                    b"PD" => self.down = true,
                    _ => self.rel = cmd == b"PR",
                }
                self.moves(p);
            }
            b"AA" | b"AR" if p.len() >= 3 => {
                if uneven {
                    self.report.add(Level::Changed, tr("Різний масштаб по осях: дуги можуть бути неточні"), "");
                }
                self.arc(self.point(p[0], p[1], rel), p[2] * self.turn());
            }
            b"AT" | b"RT" if p.len() >= 4 => {
                let (a, b, c) = (self.pos, self.point(p[0], p[1], rel), self.point(p[2], p[3], rel));
                match Shape::circle3(a, b, c) {
                    Some(Shape::Circle { c: o, .. }) if Self::ok(o) => {
                        let ccw = |q: Pt| ((q - o).angle() - (a - o).angle()).rem_euclid(TAU);
                        let sweep = if a.dist(c) < 1e-9 { TAU } else if ccw(b) <= ccw(c) { ccw(c) } else { ccw(c) - TAU };
                        self.arc(o, sweep.to_degrees());
                    }
                    // три точки на одній прямій — це відрізок
                    _ => self.seg(c, 0.0),
                }
            }
            b"CI" if first.is_some_and(|r| r.is_finite() && r != 0.0) => {
                self.flush(false);
                self.circle(self.pos, (p[0] * self.scale.x).abs());
            }
            b"EA" | b"ER" | b"RA" | b"RR" if p.len() >= 2 => {
                let (a, c) = (self.pos, self.point(p[0], p[1], rel));
                self.flush(false);
                if Self::ok(c) {
                    self.ring([a, pt(c.x, a.y), c, pt(a.x, c.y)].map(|p| Vertex { p, bulge: 0.0 }).to_vec());
                    if cmd[0] == b'R' {
                        self.report.add(Level::Changed, tr("Залитий прямокутник замінено контуром"), "");
                    }
                } else {
                    self.bad += 1;
                }
            }
            b"PM" => match first.unwrap_or(0.0) as i64 {
                0 => {
                    self.flush(false);
                    self.poly.clear();
                    (self.in_poly, self.fresh, self.sub_start) = (true, false, self.pos);
                }
                1 | 2 if self.in_poly => {
                    self.flush(true);
                    (self.in_poly, self.fresh) = (first == Some(1.0), true);
                }
                _ => {}
            },
            b"EP" | b"FP" => {
                // після FP команда EP для того самого багатокутника вже нічого не додасть
                let filled = cmd == b"FP" && !self.poly.is_empty();
                for (v, closed) in std::mem::take(&mut self.poly) {
                    self.emit(Shape::Path { v, closed });
                }
                if filled {
                    self.report.add(Level::Changed, tr("Залитий багатокутник замінено контуром"), "");
                }
            }
            b"BZ" | b"BR" => {
                for c in p.chunks(6) {
                    let [x1, y1, x2, y2, x3, y3] = *c else {
                        self.bad += 1;
                        break;
                    };
                    let ctrl = vec![self.pos, self.point(x1, y1, rel), self.point(x2, y2, rel), self.point(x3, y3, rel)];
                    if !ctrl.iter().all(|p| Self::ok(*p)) {
                        self.bad += 1;
                        break;
                    }
                    let end = ctrl[3];
                    if self.down {
                        self.flush(false);
                        match Spline::new(3, vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0], ctrl, vec![]) {
                            Some(s) => self.emit(Shape::Spline(s)),
                            None => self.bad += 1,
                        }
                    }
                    self.pos = end;
                }
            }
            b"SC" => {
                self.sc = (p.len() >= 4 && p.get(4) != Some(&2.0)).then(|| ([p[0], p[1], p[2], p[3]], p.get(4) == Some(&1.0)));
                if p.len() >= 5 && p[4] == 2.0 {
                    // одразу задано, скільки одиниць плотера в одній одиниці користувача
                    self.mapping(pt(p[1], p[3]), pt(-p[0] * p[1], -p[2] * p[3]));
                } else {
                    self.remap();
                }
            }
            b"IP" => {
                self.ip = (p.len() >= 4).then(|| [p[0], p[1], p[2], p[3]]);
                self.remap();
            }
            b"IR" => {
                self.ip = None;
                self.remap();
            }
            b"RO" if first.is_some_and(|a| a != 0.0) => self.report.add(Level::Changed, tr("Поворот аркуша (RO) не враховано"), ""),
            b"LT" if first.is_some() => self.report.add(Level::Changed, tr("Пунктирні лінії стали суцільними"), ""),
            b"EW" | b"WG" => self.skip("Сектор (EW, WG)"),
            b"AA" | b"AR" | b"AT" | b"RT" | b"CI" | b"EA" | b"ER" | b"RA" | b"RR" => self.bad += 1,
            b"RO" | b"LT" => {}
            _ if SETTINGS.contains(&cmd) => {}
            _ => {
                self.commands -= 1;
                self.report.add(Level::Note, tf!("Невідома команда «{}»", String::from_utf8_lossy(cmd)), "");
            }
        }
    }

    fn mapping(&mut self, scale: Pt, shift: Pt) {
        let fine = |v: f64| v.is_finite() && v.abs() > 1e-9 && v.abs() < 1e9;
        if fine(scale.x) && fine(scale.y) && Self::ok(shift) {
            (self.scale, self.shift) = (scale, shift);
        } else {
            (self.scale, self.shift, self.unknown_scale) = (pt(1.0, 1.0), pt(0.0, 0.0), true);
        }
    }

    /// Масштаб SC відносно точок P1 і P2 (команда IP). Без IP точки залежать від плотера.
    fn remap(&mut self) {
        match (self.sc, self.ip) {
            (None, _) => (self.scale, self.shift) = (pt(1.0, 1.0), pt(0.0, 0.0)),
            (Some(_), None) => self.mapping(pt(f64::NAN, f64::NAN), pt(0.0, 0.0)),
            (Some(([x0, x1, y0, y1], even)), Some([px, py, qx, qy])) => {
                let mut k = pt((qx - px) / (x1 - x0), (qy - py) / (y1 - y0));
                if even {
                    let m = k.x.abs().min(k.y.abs());
                    k = pt(m * k.x.signum(), m * k.y.signum());
                }
                self.mapping(k, pt(px - x0 * k.x, py - y0 * k.y));
            }
        }
    }

    /// PE: лінії, стиснені в літери. Повертає, скільки байтів прочитано.
    fn encoded(&mut self, b: &[u8]) -> usize {
        enum Want {
            Coord,
            Pen,
            Bits,
        }
        let (mut seven, mut bits, mut abs, mut up, mut want) = (false, 0i32, false, false, Want::Coord);
        let (mut acc, mut mult, mut x) = (0u64, 1u64, None);
        for (i, &c) in b.iter().enumerate() {
            let (low, end, base) = if seven { (63..=94, 95..=126, 32) } else { (63..=126, 191..=254, 64) };
            match c {
                b';' => return i + 1,
                b'7' => seven = true,
                b':' => want = Want::Pen,
                b'>' => want = Want::Bits,
                b'<' => up = true,
                b'=' => abs = true,
                _ if low.contains(&c) => {
                    acc = acc.saturating_add(u64::from(c - low.start()).saturating_mul(mult));
                    mult = mult.saturating_mul(base);
                }
                _ if end.contains(&c) => {
                    let raw = acc.saturating_add(u64::from(c - end.start()).saturating_mul(mult));
                    (acc, mult) = (0, 1);
                    let v = if raw & 1 == 0 { (raw / 2) as f64 } else { -((raw / 2) as f64) };
                    match want {
                        Want::Pen => {
                            self.flush(false);
                            self.pen = v.clamp(0.0, 255.0) as i64;
                        }
                        Want::Bits => bits = v.clamp(-26.0, 26.0) as i32,
                        Want::Coord => match x.take() {
                            None => {
                                x = Some(v / 2f64.powi(bits));
                                continue;
                            }
                            Some(x) => {
                                let to = self.point(x, v / 2f64.powi(bits), !abs);
                                self.down = !up;
                                if up {
                                    self.flush(false);
                                }
                                self.seg(to, 0.0);
                                (abs, up) = (false, false);
                            }
                        },
                    }
                    want = Want::Coord;
                }
                _ => {}
            }
        }
        b.len()
    }
}

/// Службові послідовності принтера (ESC…) перед HPGL і після нього. Повертає місце після них.
fn skip_escape(b: &[u8], mut i: usize) -> usize {
    let until = |i: usize, stop: &dyn Fn(u8) -> bool| b[i..].iter().take(64).position(|c| stop(*c)).map_or(b.len().min(i + 64), |n| i + n + 1);
    match b.get(i) {
        Some(b'%') => until(i + 1, &|c| c.is_ascii_alphabetic()),
        Some(b'.') => {
            i += 2;
            if b.get(i - 1).is_some_and(|c| b"@HIMNPT".contains(c)) { until(i, &|c| c == b':') } else { i.min(b.len()) }
        }
        Some(b'&' | b'*' | b'(' | b')') => until(i + 1, &|c| c.is_ascii_uppercase()),
        Some(_) => i + 1,
        None => i,
    }
}

/// Документ (мм) → PLT. Дуги й криві стають ламаними з відхиленням не більше tol мм: дуг багато різаків не розуміє.
/// Сховані шари не записуються: плотер вирізав би їх. Кожен шар — своє перо, за порядком.
pub fn write_plt(doc: &Document, tol: f64) -> Result<Vec<u8>, String> {
    if !(tol.is_finite() && tol > 0.0) {
        return Err(tr("Допуск має бути більший за нуль.").into());
    }
    let mut out = String::from("IN;");
    let mut pen = 0;
    let mut own: Vec<Vec<&Object>> = vec![vec![]; doc.layers.len()];
    doc.objects.iter().for_each(|o| own.get_mut(o.layer).into_iter().for_each(|v| v.push(o)));
    for (n, _) in doc.layers.iter().enumerate().filter(|(_, l)| l.visible) {
        let mut first = true;
        for o in &own[n] {
            if !o.shape.is_finite() {
                return Err(tf!("Об'єкт на шарі «{}» має зіпсовані розміри, зберегти його неможливо.", doc.layers[n].name));
            }
            let mut points: Vec<(i64, i64)> = vec![];
            for p in o.shape.flatten(tol) {
                let q = ((p.x / UNIT).round(), (p.y / UNIT).round());
                if q.0.abs().max(q.1.abs()) >= (1u64 << 30) as f64 {
                    return Err(tr("Креслення завелике для PLT: найбільший розмір — близько 26 кілометрів.").into());
                }
                if points.last() != Some(&(q.0 as i64, q.1 as i64)) {
                    points.push((q.0 as i64, q.1 as i64));
                }
            }
            let Some((start, rest)) = points.split_first() else { continue };
            if std::mem::take(&mut first) {
                pen += 1;
                out += &format!("SP{pen};");
            }
            // об'єкт, менший за одну одиницю плотера, стає точкою
            let line: Vec<String> = if rest.is_empty() { vec![format!("{},{}", start.0, start.1)] } else { rest.iter().map(|p| format!("{},{}", p.0, p.1)).collect() };
            out += &format!("PU{},{};PD{};", start.0, start.1, line.join(","));
            if out.len() > MAX_OUT {
                return Err(tr("Креслення завелике для PLT: файл був би більший за 500 МБ.").into());
            }
        }
    }
    out += "PU;SP0;";
    Ok(out.into_bytes())
}
