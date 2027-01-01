//! Читання .rd: байти → команди → шари й рухи.
use crate::codec::*;
use rizak_core::{Pt, pt, tf, tr};
use std::fmt;

/// Найбільший файл, байтів: гравіювання фото на весь стіл менше, а пам'ять під рухи більша за файл у кілька разів.
pub(crate) const MAX_FILE: usize = 64 << 20;
/// Щонайменше така частка (1/4) команд має бути відома, інакше це не .rd або ключ чужий.
/// У найменшому зразку відомі понад 60 %; у випадкових байтах — майже жодної.
const KNOWN_SHARE: usize = 4;
const LASERS: usize = 4;
/// Другий байт команди потужності [мін, макс] для лазерів 1–4: у тілі шару і в заголовку. Підтверджено percent-1-32.rd.
const BODY_POWER: [[u8; 2]; LASERS] = [[0x01, 0x02], [0x21, 0x22], [0x05, 0x06], [0x07, 0x08]];
const HEAD_POWER: [[u8; 2]; LASERS] = [[0x31, 0x32], [0x41, 0x42], [0x35, 0x36], [0x37, 0x38]];

/// Куди рухатися, мкм.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    To { x: i64, y: i64 },
    By { dx: i32, dy: i32 },
    ByX(i32),
    ByY(i32),
}

/// Одна команда. Числа — як у файлі (мкм, мкм/с, 14-бітова потужність), тому запис дає ті самі байти.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command<'a> {
    /// D8 10–12: від чого відлічувати координати. У зразках лише 12; за MeerK40t це «поточне положення».
    Origin(u8),
    /// 88–8B холостий, A8–AB різ. Холості 8A і 8B зразком не підтверджено.
    Motion { cut: bool, step: Step },
    /// C9 04
    LayerSpeed { layer: u8, um_s: i64 },
    /// C9 02
    Speed(i64),
    /// C6 31…; лазер від 0.
    LayerPower { layer: u8, laser: usize, max: bool, raw: u16 },
    /// C6 01…
    Power { laser: usize, max: bool, raw: u16 },
    /// CA 06: колір 0xBBGGRR.
    LayerColor { layer: u8, bgr: i64 },
    /// CA 41. У зразках лише 0 (різ); інших режимів зразком не підтверджено.
    LayerMode { layer: u8, mode: u8 },
    /// CA 22: номер останнього шару.
    LastLayer(u8),
    /// CA 02: далі йде тіло цього шару.
    BeginLayer(u8),
    /// CA 01: 13 — обдув увімкнено, 12 — вимкнено (за MeerK40t; у зразках є лише 13). Решта — 00, 10, 30.
    Flag(u8),
    /// C6 12 (увімкнення) і C6 13 (вимкнення). У зразках нуль, тож одиницю, мкс, зразком не підтверджено.
    Delay { off: bool, us: i64 },
    /// E7 52, 53, 61, 62: кути меж шару.
    LayerCorner { code: u8, layer: u8, x: i64, y: i64 },
    /// E7 03, 07, 50, 51, 13, 17 і F2 03, 04: кути меж роботи.
    Corner { code: [u8; 2], x: i64, y: i64 },
    /// F2 05 і E7 08: повторення деталі. MeerK40t читає тут сім 14-бітових чисел, але у зразках два останні
    /// п'ятибайтові збігаються з розміром роботи, один зі знаком мінус.
    Array { code: [u8; 2], columns: u16, rows: u16, x: i64, y: i64 },
    /// E5 05: сума байтів файла. Зразком не підтверджено, у зразках її немає.
    FileSum(i64),
    /// D7
    End,
    /// Невідома команда, або відома з незвичною довжиною.
    Raw(&'a [u8]),
}

fn find_power(table: &[[u8; 2]; LASERS], code: u8) -> Option<(usize, bool)> {
    table.iter().enumerate().find_map(|(laser, pair)| pair.iter().position(|c| *c == code).map(|i| (laser, i == 1)))
}

fn corner_name(code: [u8; 2]) -> Option<&'static str> {
    Some(match code {
        [0xE7, 0x03] => "Робота: початок",
        [0xE7, 0x07] => "Робота: кінець",
        [0xE7, 0x50] => "Документ: початок",
        [0xE7, 0x51] => "Документ: кінець",
        [0xE7, 0x13] => "Масив: початок",
        [0xE7, 0x17] => "Масив: кінець",
        [0xF2, 0x03] => "Елемент: початок",
        [0xF2, 0x04] => "Елемент: кінець",
        _ => return None,
    })
}

impl<'a> Command<'a> {
    /// Команда з її розплутаних байтів. Що не розпізнано — `Raw`.
    pub fn decode(bytes: &'a [u8]) -> Self {
        let cut = bytes.first().is_some_and(|b| *b >= 0xA0);
        match *bytes {
            [0xD7] => Self::End,
            [0xD8, mode @ 0x10..=0x12] => Self::Origin(mode),
            [0x88 | 0xA8, a, b, c, d, e, f, g, h, i, j] => Self::Motion { cut, step: Step::To { x: decode_i35([a, b, c, d, e]), y: decode_i35([f, g, h, i, j]) } },
            [0x89 | 0xA9, a, b, c, d] => Self::Motion { cut, step: Step::By { dx: decode_i14([a, b]), dy: decode_i14([c, d]) } },
            [0x8A | 0xAA, a, b] => Self::Motion { cut, step: Step::ByX(decode_i14([a, b])) },
            [0x8B | 0xAB, a, b] => Self::Motion { cut, step: Step::ByY(decode_i14([a, b])) },
            [0xC9, 0x02, a, b, c, d, e] => Self::Speed(decode_i35([a, b, c, d, e])),
            [0xC9, 0x04, layer, a, b, c, d, e] => Self::LayerSpeed { layer, um_s: decode_i35([a, b, c, d, e]) },
            [0xC6, code @ (0x12 | 0x13), a, b, c, d, e] => Self::Delay { off: code == 0x13, us: decode_i35([a, b, c, d, e]) },
            [0xC6, code, a, b] => match find_power(&BODY_POWER, code) {
                Some((laser, max)) => Self::Power { laser, max, raw: decode_u14([a, b]) },
                None => Self::Raw(bytes),
            },
            [0xC6, code, layer, a, b] => match find_power(&HEAD_POWER, code) {
                Some((laser, max)) => Self::LayerPower { layer, laser, max, raw: decode_u14([a, b]) },
                None => Self::Raw(bytes),
            },
            [0xCA, 0x01, v] => Self::Flag(v),
            [0xCA, 0x02, layer] => Self::BeginLayer(layer),
            [0xCA, 0x06, layer, a, b, c, d, e] => Self::LayerColor { layer, bgr: decode_i35([a, b, c, d, e]) },
            [0xCA, 0x22, layer] => Self::LastLayer(layer),
            [0xCA, 0x41, layer, mode] => Self::LayerMode { layer, mode },
            [0xE5, 0x05, a, b, c, d, e] => Self::FileSum(decode_i35([a, b, c, d, e])),
            [0xE7, code @ (0x52 | 0x53 | 0x61 | 0x62), layer, a, b, c, d, e, f, g, h, i, j] => {
                Self::LayerCorner { code, layer, x: decode_i35([a, b, c, d, e]), y: decode_i35([f, g, h, i, j]) }
            }
            [g0, g1, a, b, c, d, e, f, g, h, i, j] if corner_name([g0, g1]).is_some() => {
                Self::Corner { code: [g0, g1], x: decode_i35([a, b, c, d, e]), y: decode_i35([f, g, h, i, j]) }
            }
            [g0 @ 0xF2, g1 @ 0x05, c0, c1, r0, r1, a, b, c, d, e, f, g, h, i, j] | [g0 @ 0xE7, g1 @ 0x08, c0, c1, r0, r1, a, b, c, d, e, f, g, h, i, j] => {
                let (x, y) = (decode_i35([a, b, c, d, e]), decode_i35([f, g, h, i, j]));
                Self::Array { code: [g0, g1], columns: decode_u14([c0, c1]), rows: decode_u14([r0, r1]), x, y }
            }
            _ => Self::Raw(bytes),
        }
    }

    /// Дописує нерозмішані байти команди. Число, що не вміщується, — помилка, і `out` лишається яким був.
    pub fn encode(&self, out: &mut Vec<u8>) -> Result<(), String> {
        let start = out.len();
        let done = self.put(out).and_then(|()| match &out[start..] {
            [first, rest @ ..] if *first >= 0x80 && rest.iter().all(|b| *b < 0x80) => Ok(()),
            _ => Err(tf!("Команда {} має неправильні байти", format!("{self:?}"))),
        });
        if done.is_err() {
            out.truncate(start);
        }
        done
    }

    fn put(&self, out: &mut Vec<u8>) -> Result<(), String> {
        let (head, numbers): (&[u8], &[i64]) = match *self {
            Self::Origin(mode) => (&[0xD8, mode], &[]),
            Self::Motion { cut, step } => {
                let op = if cut { 0xA8 } else { 0x88 };
                match step {
                    Step::To { x, y } => (&[op], &[x, y]),
                    Step::By { dx, dy } => {
                        let (x, y) = (encode_i14(dx)?, encode_i14(dy)?);
                        (&[op + 1, x[0], x[1], y[0], y[1]], &[])
                    }
                    Step::ByX(d) | Step::ByY(d) => {
                        let v = encode_i14(d)?;
                        (&[op + if matches!(step, Step::ByX(_)) { 2 } else { 3 }, v[0], v[1]], &[])
                    }
                }
            }
            Self::LayerSpeed { layer, um_s } => (&[0xC9, 0x04, layer], &[um_s]),
            Self::Speed(um_s) => (&[0xC9, 0x02], &[um_s]),
            Self::LayerPower { layer, laser, max, raw } => {
                let v = encode_u14(raw)?;
                (&[0xC6, power_code(&HEAD_POWER, laser, max)?, layer, v[0], v[1]], &[])
            }
            Self::Power { laser, max, raw } => {
                let v = encode_u14(raw)?;
                (&[0xC6, power_code(&BODY_POWER, laser, max)?, v[0], v[1]], &[])
            }
            Self::LayerColor { layer, bgr } => (&[0xCA, 0x06, layer], &[bgr]),
            Self::LayerMode { layer, mode } => (&[0xCA, 0x41, layer, mode], &[]),
            Self::LastLayer(layer) => (&[0xCA, 0x22, layer], &[]),
            Self::BeginLayer(layer) => (&[0xCA, 0x02, layer], &[]),
            Self::Flag(v) => (&[0xCA, 0x01, v], &[]),
            Self::Delay { off, us } => (&[0xC6, if off { 0x13 } else { 0x12 }], &[us]),
            Self::LayerCorner { code, layer, x, y } => (&[0xE7, code, layer], &[x, y]),
            Self::Corner { code, x, y } => (&[code[0], code[1]], &[x, y]),
            Self::Array { code, columns, rows, x, y } => {
                let (c, r) = (encode_u14(columns)?, encode_u14(rows)?);
                (&[code[0], code[1], c[0], c[1], r[0], r[1]], &[x, y])
            }
            Self::FileSum(v) => (&[0xE5, 0x05], &[v]),
            Self::End => (&[0xD7], &[]),
            Self::Raw(bytes) => (bytes, &[]),
        };
        out.extend_from_slice(head);
        for v in numbers {
            out.extend(encode_i35(*v)?);
        }
        Ok(())
    }

    /// Сирі байти, що починаються як потрібна для роботи команда: файл пошкоджено, мовчки пропускати не можна.
    fn damaged(&self) -> bool {
        let Self::Raw(bytes) = self else { return false };
        match **bytes {
            [0x88..=0x8B | 0xA8..=0xAB, ..] | [0xC6 | 0xC9 | 0xCA] => true,
            [0xC6, code, ..] => find_power(&BODY_POWER, code).or(find_power(&HEAD_POWER, code)).is_some(),
            [0xC9, 0x02 | 0x04, ..] | [0xCA, 0x01 | 0x02 | 0x06 | 0x22 | 0x41, ..] | [0xE7, 0x52 | 0x53, ..] => true,
            _ => false,
        }
    }
}

fn power_code(table: &[[u8; 2]; LASERS], laser: usize, max: bool) -> Result<u8, String> {
    table.get(laser).map(|pair| pair[usize::from(max)]).ok_or_else(|| tf!("Немає лазера {}", laser + 1))
}

impl fmt::Display for Command<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let mm = mm_from_um;
        let short = |d: i32| mm(i64::from(d));
        let edge = |max| if max { tr("макс") } else { tr("мін") };
        match *self {
            Self::Origin(mode) => f.write_str(&tf!("Початок координат: режим {}", format!("{mode:02X}"))),
            Self::Motion { cut, step } => {
                let kind = tr(if cut { "Різ" } else { "Перехід" });
                f.write_str(&match step {
                    Step::To { x, y } => tf!("{} до ({}; {}) мм", kind, mm(x), mm(y)),
                    Step::By { dx, dy } => tf!("{} на ({}; {}) мм", kind, short(dx), short(dy)),
                    Step::ByX(d) => tf!("{} на {} мм по X", kind, short(d)),
                    Step::ByY(d) => tf!("{} на {} мм по Y", kind, short(d)),
                })
            }
            Self::LayerSpeed { layer, um_s } => f.write_str(&tf!("Шар {}: швидкість {} мм/с", layer, mm(um_s))),
            Self::Speed(um_s) => f.write_str(&tf!("Швидкість {} мм/с", mm(um_s))),
            Self::LayerPower { layer, laser, max, raw } => {
                f.write_str(&tf!("Шар {}: лазер {}, {} {} %", layer, laser + 1, edge(max), format!("{:.2}", power_to_percent(raw))))
            }
            Self::Power { laser, max, raw } => f.write_str(&tf!("Лазер {}, {} {} %", laser + 1, edge(max), format!("{:.2}", power_to_percent(raw)))),
            Self::LayerColor { layer, bgr } => {
                let [r, g, b] = rgb(bgr);
                f.write_str(&tf!("Шар {}: колір {}", layer, format!("#{r:02X}{g:02X}{b:02X}")))
            }
            Self::LayerMode { layer, mode } => f.write_str(&tf!("Шар {}: режим {}", layer, mode)),
            Self::LastLayer(layer) => f.write_str(&tf!("Останній шар {}", layer)),
            Self::BeginLayer(layer) => f.write_str(&tf!("Початок шару {}", layer)),
            Self::Flag(0x12) => f.write_str(tr("Обдув вимкнено")),
            Self::Flag(0x13) => f.write_str(tr("Обдув увімкнено")),
            Self::Flag(v) => f.write_str(&tf!("Ознака CA 01 {}", format!("{v:02X}"))),
            Self::Delay { off, us } => f.write_str(&if off { tf!("Затримка вимкнення: {} мкс", us) } else { tf!("Затримка увімкнення: {} мкс", us) }),
            Self::LayerCorner { code, layer, x, y } => f.write_str(&tf!("Шар {}: межа E7 {} ({}; {}) мм", layer, format!("{code:02X}"), mm(x), mm(y))),
            Self::Corner { code, x, y } => f.write_str(&tf!("{} ({}; {}) мм", tr(corner_name(code).unwrap_or("Межа")), mm(x), mm(y))),
            Self::Array { columns, rows, x, y, .. } => f.write_str(&tf!("Масив {}×{}, ({}; {}) мм", columns, rows, mm(x), mm(y))),
            Self::FileSum(v) => f.write_str(&tf!("Сума файла {}", v)),
            Self::End => f.write_str(tr("Кінець файла")),
            Self::Raw(_) => f.write_str(tr("Невідома команда")),
        }
    }
}

fn rgb(bgr: i64) -> [u8; 3] {
    [bgr as u8, (bgr >> 8) as u8, (bgr >> 16) as u8]
}

/// Команди по черзі, без копіювання байтів.
#[derive(Clone, Debug)]
pub struct Commands<'a>(&'a [u8]);

impl<'a> Commands<'a> {
    /// Байти наступної команди: від байта зі старшим бітом до наступного такого.
    pub(crate) fn next_bytes(&mut self) -> Option<&'a [u8]> {
        let rest = self.0.get(1..)?;
        let len = 1 + rest.iter().position(|b| *b >= 0x80).unwrap_or(rest.len());
        let (first, tail) = self.0.split_at(len);
        self.0 = tail;
        Some(first)
    }
}

impl<'a> Iterator for Commands<'a> {
    type Item = Command<'a>;

    fn next(&mut self) -> Option<Command<'a>> {
        self.next_bytes().map(Command::decode)
    }
}

/// Файл .rd: ключ і розплутані байти.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RdFile {
    magic: u8,
    plain: Vec<u8>,
}

impl RdFile {
    /// Ключ визначається за вмістом.
    pub fn parse(data: &[u8]) -> Result<Self, String> {
        check_size(data)?;
        let magic = guess_magic(data).ok_or(tr("Це не файл .rd: не видно його початку або кінця. Можливо, файл обрізано"))?;
        Self::parse_with(data, magic)
    }

    pub fn parse_with(data: &[u8], magic: u8) -> Result<Self, String> {
        check_size(data)?;
        let file = Self { magic, plain: data.iter().map(|b| unscramble(*b, magic)).collect() };
        let mut commands = file.commands();
        if !matches!(commands.next(), Some(Command::Origin(_))) {
            return Err(tf!("Це не файл .rd з ключем {}: немає початку", format!("{magic:#04X}")));
        }
        let (mut total, mut known, mut last) = (1, 1, None);
        for c in commands {
            if last == Some(Command::End) {
                return Err(tr("Файл .rd пошкоджено: після кінця є ще дані").into());
            }
            total += 1;
            known += usize::from(!matches!(c, Command::Raw(_)));
            last = Some(c);
        }
        if last != Some(Command::End) {
            return Err(tr("Файл .rd обрізано: немає кінця").into());
        }
        if known * KNOWN_SHARE < total {
            return Err(tf!("Це не файл .rd або ключ {} неправильний: команди невідомі", format!("{magic:#04X}")));
        }
        Ok(file)
    }

    pub fn magic(&self) -> u8 {
        self.magic
    }

    pub fn commands(&self) -> Commands<'_> {
        Commands(&self.plain)
    }

    /// Шари й рухи. Невідомі команди сюди не потрапляють — вони є в `commands`.
    pub fn job(&self) -> Result<Job, String> {
        let mut job = Job::default();
        let mut layer = None;
        let mut at = None;
        for (i, c) in self.commands().enumerate() {
            if c.damaged() {
                return Err(tf!("Файл .rd пошкоджено: команда {} має неправильну довжину", i));
            }
            job.apply(c, &mut layer, &mut at).map_err(|e| tf!("Команда {}: {}", i, e))?;
        }
        Ok(job)
    }
}

fn check_size(data: &[u8]) -> Result<(), String> {
    match data.len() {
        0 => Err(tr("Файл порожній").into()),
        n if n > MAX_FILE => Err(tf!("Файл завеликий: понад {} МБ", MAX_FILE >> 20)),
        _ => Ok(()),
    }
}

/// Перший байт (D8) дає рівно один ключ; решту перевіряють другий і останній. Найчастіший байт, як у MeerK40t,
/// не годиться: у файлі з кривих найчастіше стоїть не нуль, а A9.
fn guess_magic(data: &[u8]) -> Option<u8> {
    let magic = magic_for(*data.first()?, 0xD8);
    let plain = |b: &u8| unscramble(*b, magic);
    (matches!(plain(data.get(1)?), 0x10..=0x12) && plain(data.last()?) == 0xD7).then_some(magic)
}

/// Ключ перемішування або None, якщо певності немає.
pub fn detect_magic(data: &[u8]) -> Option<u8> {
    RdFile::parse(data).ok().map(|f| f.magic)
}

/// Команди → байти файла.
pub fn assemble<'a>(commands: impl IntoIterator<Item = Command<'a>>, magic: u8) -> Result<Vec<u8>, String> {
    let mut out = vec![];
    for c in commands {
        c.encode(&mut out)?;
    }
    out.iter_mut().for_each(|b| *b = scramble(*b, magic));
    Ok(out)
}

/// Потужність, %.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Power {
    pub min: Option<f64>,
    pub max: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Params {
    /// мм/с
    pub speed: Option<f64>,
    /// Лазери 1–4.
    pub power: [Power; LASERS],
}

impl Params {
    fn set_power(&mut self, laser: usize, max: bool, raw: u16) {
        let p = &mut self.power[laser];
        *(if max { &mut p.max } else { &mut p.min }) = Some(power_to_percent(raw));
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layer {
    pub index: u8,
    pub rgb: Option<[u8; 3]>,
    pub mode: Option<u8>,
    pub air: Option<bool>,
    /// Два протилежні кути, мм.
    pub min: Option<Pt>,
    pub max: Option<Pt>,
    /// Ті самі параметри файл пише двічі: у заголовку і перед рухами шару. У зразках вони однакові;
    /// котрі важать для контролера, коли різні, — невідомо, тому обидва набори окремо.
    pub header: Params,
    /// Останні задані в тілі шару.
    pub body: Params,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move {
    pub layer: u8,
    /// Різ чи холостий перехід.
    pub cut: bool,
    /// Кінець руху, мм, у координатах файла.
    pub to: Pt,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Job {
    /// У порядку появи у файлі.
    pub layers: Vec<Layer>,
    pub moves: Vec<Move>,
}

impl Job {
    pub fn layer(&self, index: u8) -> Option<&Layer> {
        self.layers.iter().find(|l| l.index == index)
    }

    pub fn moves_of(&self, layer: u8) -> impl Iterator<Item = &Move> {
        self.moves.iter().filter(move |m| m.layer == layer)
    }

    fn entry(&mut self, index: u8) -> &mut Layer {
        let i = self.layers.iter().position(|l| l.index == index).unwrap_or_else(|| {
            self.layers.push(Layer { index, ..Layer::default() });
            self.layers.len() - 1
        });
        &mut self.layers[i]
    }

    fn apply(&mut self, c: Command, current: &mut Option<u8>, at: &mut Option<(i64, i64)>) -> Result<(), String> {
        let body = current.ok_or_else(|| tr("немає шару, до якого вона належить"));
        match c {
            Command::LayerSpeed { layer, um_s } => self.entry(layer).header.speed = Some(mm_from_um(um_s)),
            Command::LayerPower { layer, laser, max, raw } => self.entry(layer).header.set_power(laser, max, raw),
            Command::LayerColor { layer, bgr } => self.entry(layer).rgb = Some(rgb(bgr)),
            Command::LayerMode { layer, mode } => self.entry(layer).mode = Some(mode),
            Command::LayerCorner { code: 0x52, layer, x, y } => self.entry(layer).min = Some(point(x, y)),
            Command::LayerCorner { code: 0x53, layer, x, y } => self.entry(layer).max = Some(point(x, y)),
            Command::BeginLayer(layer) => {
                self.entry(layer);
                *current = Some(layer);
            }
            Command::Speed(um_s) => self.entry(body?).body.speed = Some(mm_from_um(um_s)),
            Command::Power { laser, max, raw } => self.entry(body?).body.set_power(laser, max, raw),
            Command::Flag(v @ (0x12 | 0x13)) => self.entry(body?).air = Some(v == 0x13),
            Command::Motion { cut, step } => {
                let (x, y) = go(step, *at).ok_or_else(|| tr("відносний рух без початкового положення або надто далекий"))?;
                *at = Some((x, y));
                self.moves.push(Move { layer: body?, cut, to: point(x, y) });
            }
            _ => {}
        }
        Ok(())
    }
}

fn go(step: Step, at: Option<(i64, i64)>) -> Option<(i64, i64)> {
    let (dx, dy) = match step {
        Step::To { x, y } => return Some((x, y)),
        Step::By { dx, dy } => (dx, dy),
        Step::ByX(dx) => (dx, 0),
        Step::ByY(dy) => (0, dy),
    };
    let (x, y) = at?;
    Some((x.checked_add(dx.into())?, y.checked_add(dy.into())?))
}

fn point(x: i64, y: i64) -> Pt {
    pt(mm_from_um(x), mm_from_um(y))
}
