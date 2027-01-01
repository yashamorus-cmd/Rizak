//! Читання векторних PDF і файлів Illustrator (.ai, сумісних із PDF).
//!
//! Файл розбираємо самі й лише ті об'єкти, на які посилається сторінка: бібліотеки читають усе відразу, тож маленький
//! зловмисний файл може зайняти всю пам'ять ще до того, як ми щось перевіримо.
use crate::{Import, Item, Level, Report, Units};
use flate2::read::ZlibDecoder;
use rizak_core::{Affine, Document, Layer, Object, Pt, Shape, Spline, Vertex, pt, tf, tr};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::time::{Duration, Instant};

const MAX_FILE: usize = 512 << 20;
/// Скільки байтів можуть дати всі стиснені дані файла разом і один ланцюжок фільтрів.
const MAX_UNPACKED: usize = 256 << 20;
const MAX_FILTERS: usize = 8;
/// Скільки значень можна розібрати поза вмістом сторінки: `[0 0 0 …` займає в пам'яті у двадцять разів більше, ніж у файлі.
const MAX_VALUES: usize = 5_000_000;
/// Рядків у стиснених таблицях об'єктів: більше об'єктів не дозволяє й сам стандарт PDF 1.7 (додаток C).
const MAX_ENTRIES: usize = 8_388_607;
/// Значень в одній команді вмісту.
const MAX_ARGS: usize = 200_000;
const MAX_NESTING: usize = 64;
/// Об'єкт, для читання якого потрібен інший (довжина потоку, потік об'єктів).
const MAX_CHAIN: usize = 16;
const MAX_FORMS: usize = 32;
const MAX_STATES: usize = 10_000;
/// Скільки вмісту можна пройти повторно через вкладені форми понад вісім розмірів самого вмісту.
const MAX_REUSED_TEXT: usize = 20 << 20;
const MAX_TEXT: usize = 512 << 20;
const MAX_OBJECTS: usize = 3_000_000;
const MAX_POINTS: usize = 10_000_000;
const MAX_ITEMS: usize = 500;
const MAX_TIME: Duration = Duration::from_secs(60);

/// Пункт PDF у міліметрах: 1/72 дюйма.
const POINT: f64 = 25.4 / 72.0;
/// Кінець замкненого контуру, що не дійшов до початку на стільки мм, — похибка запису, а не окремий відрізок.
const SAME: f64 = 5e-4;

const BROKEN: &str = "Файл пошкоджено: його не вдалося розібрати.";
const BOMB: &str = "Дані у файлі розпаковуються до завеликого розміру: так роблять шкідливі файли.";
const FULL: &str = "Креслення завелике: прочитано лише першу частину, решту пропущено";

/// Чи це PDF. Заголовок буває не з першого байта, розширення не має значення: .ai теж може бути PDF.
pub fn looks_like_pdf(bytes: &[u8]) -> bool {
    header(bytes).is_some()
}

/// Скільки сторінок у файлі.
pub fn pdf_pages(bytes: &[u8]) -> Result<usize, String> {
    open(bytes, |f| match f.pages(0)?.0 {
        0 => Err(tr(NO_PAGES).into()),
        n => Ok(n),
    })
}

/// Перша сторінка файла.
pub fn read_pdf(bytes: Vec<u8>) -> Result<Import, String> {
    read_pdf_page(bytes, 1)
}

/// Сторінка за номером; перша — 1.
pub fn read_pdf_page(bytes: Vec<u8>, page: usize) -> Result<Import, String> {
    open(&bytes, |f| {
        let (count, found) = f.pages(page)?;
        let Some(found) = found else {
            return Err(if count == 0 { tr(NO_PAGES).into() } else { tf!("У файлі немає сторінки {}: усього сторінок {}.", page, count) });
        };
        Reader::new(f).run(&found, page, count)
    })
}

const NO_PAGES: &str = "У файлі немає жодної сторінки: його обрізано або пошкоджено.";

fn header(b: &[u8]) -> Option<usize> {
    b[..b.len().min(1024)].windows(5).position(|w| w == b"%PDF-")
}

fn open<T>(bytes: &[u8], read: impl Fn(&File) -> Result<T, String>) -> Result<T, String> {
    let Some(start) = header(bytes) else {
        // C5 D0 D3 C6 — PostScript із картинкою для попереднього перегляду
        let postscript = bytes.starts_with(&[0xc5, 0xd0, 0xd3, 0xc6]) || bytes[..bytes.len().min(1024)].windows(4).any(|w| w == b"%!PS");
        return Err(if postscript {
            tr("Це PostScript (старий файл Illustrator або EPS), його Rizak не читає. Відкрийте файл в Illustrator і збережіть з позначкою «Створити файл, сумісний із PDF» або експортуйте в PDF чи SVG.").into()
        } else {
            tr("Це не PDF: у файлі немає заголовка %PDF.").into()
        });
    };
    if bytes.len() > MAX_FILE {
        return Err(tf!("Файл завеликий: понад {} МБ.", MAX_FILE >> 20));
    }
    // файл чужий: збій має стати повідомленням, а не падінням програми
    catch_unwind(AssertUnwindSafe(|| {
        let b = &bytes[start..];
        let first = File::open(b, false).and_then(|f| read(&f).map(|v| (v, f.broken.get())));
        match first {
            Ok((v, false)) => Ok(v),
            // таблиця об'єктів бреше: шукаємо об'єкти самі й беремо те, що вийшло
            first => match File::open(b, true).and_then(|f| read(&f)) {
                Ok(v) => Ok(v),
                Err(e) => first.map(|v| v.0).map_err(|old| if old == tr(LOCKED) { old } else { e }),
            },
        }
    }))
    .unwrap_or_else(|_| Err(tr(BROKEN).into()))
}

const LOCKED: &str = "Файл захищено шифруванням: Rizak такі не читає. Збережіть копію без пароля й обмежень і відкрийте її.";

// ---------------------------------------------------------------- значення

type Dict = HashMap<Rc<str>, Obj>;

#[derive(Clone, Debug)]
enum Obj {
    Null,
    Bool(bool),
    Num(f64),
    Str(Rc<[u8]>),
    /// Байти назви як літери Latin-1: різні назви лишаються різними.
    Name(Rc<str>),
    Arr(Rc<Vec<Obj>>),
    Dict(Rc<Dict>),
    Ref(u32),
    /// Словник і місце стиснених даних у файлі.
    Stream(Rc<Dict>, usize, usize),
}

impl Obj {
    fn num(&self) -> Option<f64> {
        if let Obj::Num(v) = self { Some(*v) } else { None }
    }
    fn index(&self) -> Option<usize> {
        self.num().filter(|v| (0.0..1e15).contains(v)).map(|v| v as usize)
    }
    fn name(&self) -> &str {
        if let Obj::Name(v) = self { v } else { "" }
    }
    fn items(&self) -> &[Obj] {
        if let Obj::Arr(v) = self { v } else { &[] }
    }
    fn dict(&self) -> Option<&Rc<Dict>> {
        if let Obj::Dict(d) | Obj::Stream(d, ..) = self { Some(d) } else { None }
    }
}

enum Tok<'a> {
    Obj(Obj),
    Word(&'a [u8]),
    End,
}

fn space(c: u8) -> bool {
    matches!(c, 0 | 9 | 10 | 12 | 13 | 32)
}
fn delimiter(c: u8) -> bool {
    b"()<>[]{}/%".contains(&c)
}

struct Lexer<'a> {
    b: &'a [u8],
    at: usize,
    /// Скільки значень ще можна розібрати.
    left: usize,
}

impl<'a> Lexer<'a> {
    fn new(b: &'a [u8], at: usize, left: usize) -> Self {
        Lexer { b, at, left }
    }
    fn peek(&self) -> Option<u8> {
        self.b.get(self.at).copied()
    }
    /// Довгі рядки й коментарі теж вичерпують запас: інакше тисячі незакритих дужок щоразу читали б файл до кінця.
    fn charge(&mut self, from: usize) {
        self.at = self.at.min(self.b.len());
        self.left = self.left.saturating_sub(self.at.saturating_sub(from) / 64);
    }
    fn skip(&mut self) {
        let from = self.at;
        while let Some(c) = self.peek() {
            if c == b'%' {
                while self.peek().is_some_and(|c| c != b'\n' && c != b'\r') {
                    self.at += 1;
                }
            } else if !space(c) {
                break;
            } else {
                self.at += 1;
            }
        }
        self.charge(from);
    }
    fn run(&mut self, ok: impl Fn(u8) -> bool) -> &'a [u8] {
        let from = self.at.min(self.b.len());
        while self.peek().is_some_and(&ok) {
            self.at += 1;
        }
        &self.b[from..self.at.max(from)]
    }
    fn stop(&mut self) -> Tok<'a> {
        self.at = self.b.len();
        Tok::End
    }

    fn next(&mut self, depth: usize) -> Tok<'a> {
        self.skip();
        let Some(c) = self.peek() else { return Tok::End };
        if depth > MAX_NESTING || self.left == 0 {
            return self.stop();
        }
        self.left -= 1;
        let from = self.at;
        let pair = self.b.get(from + 1) == Some(&c);
        Tok::Obj(match c {
            b'/' => {
                self.at += 1;
                Obj::Name(self.name())
            }
            b'(' => Obj::Str(self.string()),
            b'<' if pair => {
                self.at += 2;
                Obj::Dict(Rc::new(self.dict(depth)))
            }
            b'<' => {
                self.at += 1;
                let hex = self.run(|c| c != b'>');
                self.at += 1;
                self.charge(from);
                Obj::Str(unhex(hex).into())
            }
            b'[' => {
                self.at += 1;
                Obj::Arr(Rc::new(self.list(b"]", depth)))
            }
            b'>' if pair => {
                self.at += 2;
                return Tok::Word(b">>");
            }
            b'0'..=b'9' | b'+' | b'-' | b'.' => Obj::Num(number(self.run(|c| c.is_ascii_digit() || b"+-.".contains(&c)))),
            c if delimiter(c) => {
                self.at += 1;
                return Tok::Word(&self.b[from..self.at]);
            }
            _ => match self.run(|c| !space(c) && !delimiter(c)) {
                b"true" => Obj::Bool(true),
                b"false" => Obj::Bool(false),
                b"null" => Obj::Null,
                w => return Tok::Word(w),
            },
        })
    }

    /// Значення до закривальної дужки; `5 0 R` стає посиланням.
    fn list(&mut self, close: &[u8], depth: usize) -> Vec<Obj> {
        let mut out = vec![];
        loop {
            let at = self.at;
            match self.next(depth + 1) {
                Tok::Obj(o) => out.push(o),
                Tok::Word(b"R") => {
                    if let [.., Obj::Num(n), Obj::Num(_)] = out[..] {
                        out.truncate(out.len() - 2);
                        out.push(Obj::Ref(n as u32));
                    }
                }
                Tok::Word(w) if w == close => return out,
                // дужку загубили: далі вже інші об'єкти
                Tok::Word(b"endobj" | b"stream" | b"endstream" | b"obj") => {
                    self.at = at;
                    return out;
                }
                Tok::Word(_) => {}
                Tok::End => return out,
            }
        }
    }
    fn dict(&mut self, depth: usize) -> Dict {
        let mut items = self.list(b">>", depth).into_iter().peekable();
        let mut out = Dict::new();
        while let Some(k) = items.next() {
            if let (Obj::Name(k), Some(_)) = (k, items.peek()) {
                out.insert(k, items.next().unwrap());
            }
        }
        out
    }
    /// Окреме значення поза масивом.
    fn value(&mut self) -> Option<Obj> {
        let Tok::Obj(o) = self.next(0) else { return None };
        let at = self.at;
        if let Obj::Num(n) = o
            && let (Tok::Obj(Obj::Num(_)), Tok::Word(b"R")) = (self.next(0), self.next(0))
        {
            return Some(Obj::Ref(n as u32));
        }
        self.at = at;
        Some(o)
    }

    fn name(&mut self) -> Rc<str> {
        let raw = self.run(|c| !space(c) && !delimiter(c));
        let (mut s, mut i) = (String::with_capacity(raw.len()), 0);
        while i < raw.len() {
            let code = raw.get(i + 1..i + 3).filter(|_| raw[i] == b'#').and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
            s.push(code.unwrap_or(raw[i]) as char);
            i += if code.is_some() { 3 } else { 1 };
        }
        s.into()
    }
    fn string(&mut self) -> Rc<[u8]> {
        let (mut out, mut open, from) = (vec![], 0usize, self.at);
        while let Some(c) = self.peek() {
            self.at += 1;
            match c {
                b'(' => {
                    open += 1;
                    if open == 1 {
                        continue;
                    }
                }
                b')' => {
                    open -= 1;
                    if open == 0 {
                        break;
                    }
                }
                b'\\' => {
                    let c = self.peek().unwrap_or(b'\\');
                    self.at += 1;
                    out.push(match c {
                        b'n' => b'\n',
                        b'r' => b'\r',
                        b't' => b'\t',
                        b'b' => 8,
                        b'f' => 12,
                        b'0'..=b'7' => {
                            self.at -= 1;
                            let mut v = 0u32;
                            for _ in 0..3 {
                                let Some(d @ b'0'..=b'7') = self.peek() else { break };
                                v = v * 8 + (d - b'0') as u32;
                                self.at += 1;
                            }
                            v as u8
                        }
                        b'\r' | b'\n' => {
                            self.at += (c == b'\r' && self.peek() == Some(b'\n')) as usize;
                            continue;
                        }
                        c => c,
                    });
                    continue;
                }
                _ => {}
            }
            out.push(c);
        }
        self.charge(from);
        out.into()
    }
}

fn number(s: &[u8]) -> f64 {
    let s = std::str::from_utf8(s).unwrap_or("");
    s.parse().unwrap_or_else(|_| {
        // «--5», «0.5-3», «1.2.3»: беремо число до помилки
        let minus = s.starts_with('-');
        let s = s.trim_start_matches(['-', '+']);
        let s = &s[..s.find(['-', '+']).unwrap_or(s.len())];
        let end = s.match_indices('.').nth(1).map_or(s.len(), |v| v.0);
        let v: f64 = s[..end].parse().unwrap_or(0.0);
        if minus { -v } else { v }
    })
}

fn unhex(s: &[u8]) -> Vec<u8> {
    let digits: Vec<u8> = s.iter().filter_map(|c| (*c as char).to_digit(16)).map(|d| d as u8).collect();
    digits.chunks(2).map(|d| d[0] << 4 | d.get(1).unwrap_or(&0)).collect()
}

/// Текст для людини: UTF-16, UTF-8 або PDFDocEncoding.
fn text(s: &[u8]) -> String {
    let wide = |s: &[u8], f: fn([u8; 2]) -> u16| String::from_utf16_lossy(&s.as_chunks().0.iter().map(|&b| f(b)).collect::<Vec<_>>());
    let t = match s {
        [0xfe, 0xff, s @ ..] => wide(s, u16::from_be_bytes),
        [0xff, 0xfe, s @ ..] => wide(s, u16::from_le_bytes),
        [0xef, 0xbb, 0xbf, s @ ..] => String::from_utf8_lossy(s).into_owned(),
        _ => s
            .iter()
            .map(|&c| match c {
                0x18..=0x1f => ['˘', 'ˇ', 'ˆ', '˙', '˝', '˛', '˚', '˜'][c as usize - 0x18],
                0x80..=0x9e => "•†‡…—–ƒ⁄‹›−‰„“”‘’‚™ﬁﬂŁŒŠŸŽıłœšž".chars().nth(c as usize - 0x80).unwrap_or(' '),
                0xa0 => '€',
                c => c as char,
            })
            .collect(),
    };
    t.chars().filter(|c| !c.is_control()).take(255).collect::<String>().trim().to_owned()
}

// ---------------------------------------------------------------- файл

#[derive(Clone, Copy)]
enum Entry {
    Free,
    At(usize),
    /// Потік об'єктів і місце в ньому.
    In(u32, usize),
}

/// Розпакований потік об'єктів: дані й де в них кожен об'єкт.
type Pack = Rc<(Rc<Vec<u8>>, Vec<(u32, usize)>)>;

/// Розпакований вміст потоку або чому його немає.
type Unpacked = Result<Rc<Vec<u8>>, String>;

struct File<'a> {
    b: &'a [u8],
    xref: HashMap<u32, Entry>,
    trailer: Dict,
    /// Таблицю об'єктів складено пошуком по файлу.
    rebuilt: bool,
    /// Таблиця об'єктів вказує не туди.
    broken: Cell<bool>,
    /// Частину стиснених даних не вдалося прочитати.
    torn: Cell<bool>,
    values: Cell<usize>,
    unpacked: Cell<usize>,
    cache: RefCell<HashMap<u32, Obj>>,
    packs: RefCell<HashMap<u32, Option<Pack>>>,
    streams: RefCell<HashMap<usize, Unpacked>>,
    loading: RefCell<Vec<u32>>,
    start: Instant,
}

/// Сторінка й те, що вона успадкувала.
struct Page {
    dict: Rc<Dict>,
    inherited: Rc<Dict>,
}

impl<'a> File<'a> {
    fn open(b: &'a [u8], rebuild: bool) -> Result<Self, String> {
        let mut f = File {
            b,
            xref: HashMap::new(),
            trailer: Dict::new(),
            rebuilt: rebuild,
            broken: Cell::new(false),
            torn: Cell::new(false),
            values: Cell::new(MAX_VALUES),
            unpacked: Cell::new(MAX_UNPACKED),
            cache: RefCell::default(),
            packs: RefCell::default(),
            streams: RefCell::default(),
            loading: RefCell::default(),
            start: Instant::now(),
        };
        if rebuild {
            f.scan();
        } else {
            f.tables().ok_or(tr(BROKEN))?;
        }
        if f.trailer.contains_key("Encrypt") {
            return Err(tr(LOCKED).into());
        }
        Ok(f)
    }

    fn lexer<'b>(&self, b: &'b [u8], at: usize) -> Lexer<'b> {
        Lexer::new(b, at, self.values.get())
    }

    /// Таблиці об'єктів за посиланнями з кінця файла: новіші — першими.
    fn tables(&mut self) -> Option<()> {
        let tail = self.b.len().saturating_sub(4096);
        let at = tail + self.b[tail..].windows(9).rposition(|w| w == b"startxref")?;
        let mut next = self.lexer(self.b, at + 9).value()?.index();
        let mut seen = HashSet::new();
        while let Some(at) = next.take().filter(|&at| at < self.b.len() && seen.insert(at)) {
            let mut l = self.lexer(self.b, at);
            l.skip();
            let dict = if self.b[l.at..].starts_with(b"xref") {
                l.at += 4;
                self.table(&mut l)?
            } else {
                self.stream_table(at)?
            };
            // у змішаних файлах поруч зі звичайною таблицею є ще й потік
            if let Some(extra) = dict.get("XRefStm").and_then(Obj::index).filter(|&at| seen.insert(at)) {
                self.stream_table(extra);
            }
            next = dict.get("Prev").and_then(Obj::index);
            for (k, v) in dict {
                self.trailer.entry(k).or_insert(v);
            }
        }
        self.trailer.contains_key("Root").then_some(())
    }
    fn table(&mut self, l: &mut Lexer) -> Option<Dict> {
        loop {
            match l.next(0) {
                Tok::Word(b"trailer") => break,
                Tok::Obj(Obj::Num(first)) => {
                    let count = l.value()?.index()?;
                    for i in 0..count {
                        // записів буває багато, і вони не входять у загальну кількість значень
                        l.left = l.left.max(100);
                        let (Tok::Obj(at), Tok::Obj(_), Tok::Word(kind)) = (l.next(0), l.next(0), l.next(0)) else { return None };
                        let entry = if kind == b"n" { Entry::At(at.index()?) } else { Entry::Free };
                        self.xref.entry((first as u32).wrapping_add(i as u32)).or_insert(entry);
                    }
                }
                _ => return None,
            }
        }
        l.value()?.dict().map(|d| (**d).clone())
    }
    fn stream_table(&mut self, at: usize) -> Option<Dict> {
        let (_, o) = self.indirect(at)?;
        let Obj::Stream(d, ..) = &o else { return None };
        let data = self.data(&o).ok()?;
        let w: Vec<usize> = d.get("W")?.items().iter().filter_map(Obj::index).collect();
        let &[a, b, c] = &w[..] else { return None };
        let size = a.checked_add(b)?.checked_add(c)?;
        if size == 0 || a > 8 || b > 8 || c > 8 {
            return None;
        }
        let field = |s: &[u8]| s.iter().fold(0usize, |v, &b| v << 8 | b as usize);
        let whole = [Obj::Num(0.0), Obj::Num(u32::MAX as f64)];
        let index = d.get("Index").map_or(&whole[..], Obj::items);
        let mut rows = data.chunks_exact(size);
        for [first, count] in index.as_chunks().0 {
            let (first, count) = (first.index()?, count.index()?);
            for (i, row) in rows.by_ref().take(count).enumerate() {
                // сотні кілобайтів стиснених нулів — це сотні мільйонів рядків, а кожен займає місце
                if self.xref.len() >= MAX_ENTRIES {
                    return None;
                }
                let (x, y) = (field(&row[a..a + b]), field(&row[a + b..]));
                let entry = match if a == 0 { 1 } else { field(&row[..a]) } {
                    0 => Entry::Free,
                    1 => Entry::At(x),
                    2 => Entry::In(x as u32, y),
                    _ => continue,
                };
                self.xref.entry((first as u32).wrapping_add(i as u32)).or_insert(entry);
            }
        }
        Some((**d).clone())
    }

    /// Таблиці немає або вона бреше: шукаємо «12 0 obj» по всьому файлу. Пізніші об'єкти замінюють раніші.
    fn scan(&mut self) {
        let b = self.b;
        let (mut packs, mut roots) = (vec![], None);
        let mut at = 0;
        while at + 3 <= b.len() {
            if b[at] == b't' && b[at..].starts_with(b"trailer") {
                let mut l = self.lexer(b, at + 7);
                let value = l.value();
                (at, _) = (l.at, self.values.set(l.left));
                if let Some(Obj::Dict(d)) = value {
                    self.trailer.extend(d.iter().map(|(k, v)| (k.clone(), v.clone())));
                }
                continue;
            }
            if b[at] != b'o' || b[at + 1] != b'b' || b[at + 2] != b'j' {
                at += 1;
                continue;
            }
            at += 3;
            let Some((n, from)) = number_before(b, at - 3) else { continue };
            self.xref.insert(n, Entry::At(from));
            let head = &b[at..b.len().min(at + 1024)];
            let head = &head[..find(head, b"obj").unwrap_or(head.len())];
            if find(head, b"/ObjStm").is_some() {
                packs.push(n);
            } else if find(head, b"/XRef").is_some()
                && let Some((_, o)) = self.indirect(from)
                && let Some(d) = o.dict()
            {
                self.trailer.extend(d.iter().map(|(k, v)| (k.clone(), v.clone())));
            } else if find(head, b"/Catalog").is_some() {
                roots = Some(n);
            }
        }
        for n in packs {
            let Some(pack) = self.pack(n) else { continue };
            for (i, &(k, _)) in pack.1.iter().enumerate() {
                self.xref.entry(k).or_insert(Entry::In(n, i));
            }
        }
        if let (false, Some(n)) = (self.trailer.contains_key("Root"), roots) {
            self.trailer.insert("Root".into(), Obj::Ref(n));
        }
    }

    /// Об'єкт «12 0 obj …» за його місцем у файлі.
    fn indirect(&self, at: usize) -> Option<(u32, Obj)> {
        let mut l = self.lexer(self.b, at);
        let head = (l.next(0), l.next(0), l.next(0));
        let o = if let (.., Tok::Word(b"obj")) = head { l.value() } else { None };
        self.values.set(l.left);
        let (Tok::Obj(Obj::Num(n)), Tok::Obj(Obj::Num(_)), Tok::Word(b"obj")) = head else { return None };
        let Some(Obj::Dict(d)) = o else { return Some((n as u32, o.unwrap_or(Obj::Null))) };
        l.skip();
        if !self.b[l.at..].starts_with(b"stream") {
            return Some((n as u32, Obj::Dict(d)));
        }
        let mut from = l.at + 6;
        from += (self.b.get(from) == Some(&b'\r')) as usize;
        from += (self.b.get(from) == Some(&b'\n')) as usize;
        let from = from.min(self.b.len());
        let rest = &self.b[from..];
        let said = d.get("Length").and_then(|v| self.get(v).index()).filter(|&n| {
            let tail = rest.get(n..rest.len().min(n.saturating_add(20))).unwrap_or(&[]);
            find(tail, b"endstream").is_some()
        });
        // довжина бреше: шукаємо кінець самі
        let len = said.unwrap_or_else(|| {
            let end = find(rest, b"endstream");
            self.torn.set(self.torn.get() || end.is_none());
            let len = end.unwrap_or(rest.len());
            self.values.set(self.values.get().saturating_sub(len / 64));
            len
        });
        Some((n as u32, Obj::Stream(d, from, from + len)))
    }

    fn load(&self, n: u32) -> Obj {
        if let Some(o) = self.cache.borrow().get(&n) {
            return o.clone();
        }
        {
            let mut loading = self.loading.borrow_mut();
            if loading.len() >= MAX_CHAIN || loading.contains(&n) {
                return Obj::Null;
            }
            loading.push(n);
        }
        let o = match self.xref.get(&n) {
            Some(&Entry::At(at)) => match self.indirect(at) {
                Some((k, o)) if k == n => Some(o),
                _ => None,
            },
            Some(&Entry::In(pack, i)) => self.pack(pack).and_then(|p| {
                let at = p.1.get(i).filter(|v| v.0 == n).or_else(|| p.1.iter().find(|v| v.0 == n))?.1;
                let mut l = self.lexer(&p.0, at);
                let o = l.value();
                self.values.set(l.left);
                o
            }),
            // посилання на відсутній об'єкт — за стандартом те саме, що null
            Some(Entry::Free) | None => Some(Obj::Null),
        };
        self.loading.borrow_mut().pop();
        let o = o.unwrap_or_else(|| {
            self.broken.set(true);
            Obj::Null
        });
        self.cache.borrow_mut().insert(n, o.clone());
        o
    }
    fn pack(&self, n: u32) -> Option<Pack> {
        if let Some(p) = self.packs.borrow().get(&n) {
            return p.clone();
        }
        let read = || {
            // потік об'єктів сам лежить просто у файлі
            let Some(&Entry::At(at)) = self.xref.get(&n) else { return None };
            let (_, o) = self.indirect(at).filter(|v| v.0 == n)?;
            let Obj::Stream(d, ..) = &o else { return None };
            let data = self.data(&o).ok()?;
            let (count, first) = (self.get(d.get("N")?).index()?, self.get(d.get("First")?).index()?);
            let mut l = self.lexer(&data, 0);
            let mut list = vec![];
            for _ in 0..count {
                let (Tok::Obj(k), Tok::Obj(at)) = (l.next(0), l.next(0)) else { break };
                let (Some(k), Some(at)) = (k.index(), at.index()) else { break };
                list.push((k as u32, first.saturating_add(at)));
            }
            self.values.set(l.left);
            Some(Rc::new((data, list)))
        };
        let p = read();
        self.packs.borrow_mut().insert(n, p.clone());
        p
    }

    /// Саме значення замість посилання на нього.
    fn get(&self, o: &Obj) -> Obj {
        let mut o = o.clone();
        for _ in 0..MAX_CHAIN {
            let Obj::Ref(n) = o else { return o };
            o = self.load(n);
        }
        Obj::Null
    }
    fn key(&self, d: &Dict, k: &str) -> Obj {
        d.get(k).map_or(Obj::Null, |v| self.get(v))
    }
    /// Запис зі словника всередині словника, без розкриття посилання.
    fn within(&self, d: &Dict, group: &str, name: &str) -> Option<Obj> {
        self.key(d, group).dict()?.get(name).cloned()
    }

    /// Розпакований вміст потоку.
    fn data(&self, o: &Obj) -> Unpacked {
        let &Obj::Stream(ref d, from, to) = o else { return Err(tr("немає вмісту").into()) };
        if let Some(v) = self.streams.borrow().get(&from) {
            return v.clone();
        }
        let v = self.unpack(d, from..to).map(Rc::new);
        self.streams.borrow_mut().insert(from, v.clone());
        v
    }
    fn unpack(&self, d: &Dict, range: Range<usize>) -> Result<Vec<u8>, String> {
        let either = |a: &str, b: &str| match self.key(d, a) {
            Obj::Null => self.key(d, b),
            o => o,
        };
        let list = |o: Obj| if let Obj::Arr(v) = &o { v.iter().map(|o| self.get(o)).collect() } else { vec![o] };
        let (filters, params) = (list(either("Filter", "F")), list(either("DecodeParms", "DP")));
        if filters.len() > MAX_FILTERS {
            return Err(tr(BOMB).into());
        }
        // скільки байтів ще не враховано в загальній межі: inflate, lzw і run_length рахують свої самі
        let mut raw = range.len();
        let mut data = std::borrow::Cow::Borrowed(&self.b[range]);
        for (i, f) in filters.iter().enumerate() {
            let p = params.get(i).and_then(Obj::dict);
            let param = |k: &str, default: usize| p.and_then(|p| self.key(p, k).index()).unwrap_or(default);
            let next = match f.name() {
                "" | "Crypt" => continue,
                "FlateDecode" | "Fl" => self.inflate(&data)?,
                "LZWDecode" | "LZW" => self.lzw(&data, param("EarlyChange", 1) != 0)?,
                "ASCII85Decode" | "A85" => self.ascii85(&data)?,
                "ASCIIHexDecode" | "AHx" => {
                    let v = unhex(&data[..data.iter().position(|&c| c == b'>').unwrap_or(data.len())]);
                    self.spend(v.len())?;
                    v
                }
                "RunLengthDecode" | "RL" => self.run_length(&data)?,
                f => return Err(tf!("дані стиснено способом {}, якого Rizak не знає", f.chars().take(30).collect::<String>())),
            };
            raw = 0;
            data = match param("Predictor", 1) {
                0 | 1 => next,
                kind => unpredict(next, kind, param("Colors", 1), param("BitsPerComponent", 8), param("Columns", 1)).ok_or(tr("дані сторінки пошкоджено"))?,
            }
            .into();
        }
        // нестиснені дані теж рахуємо: на один потік можуть посилатися мільйон разів
        self.spend(raw)?;
        Ok(data.into_owned())
    }
    fn spend(&self, n: usize) -> Result<(), String> {
        let left = self.unpacked.get().checked_sub(n);
        self.unpacked.set(left.unwrap_or(0));
        left.map(|_| ()).ok_or_else(|| tr(BOMB).into())
    }
    fn inflate(&self, data: &[u8]) -> Result<Vec<u8>, String> {
        let mut out = vec![];
        // зіпсований кінець — не привід втрачати початок
        if ZlibDecoder::new(data).take(self.unpacked.get() as u64 + 1).read_to_end(&mut out).is_err() {
            self.torn.set(true);
        }
        self.spend(out.len())?;
        Ok(out)
    }
    fn lzw(&self, data: &[u8], early: bool) -> Result<Vec<u8>, String> {
        use weezl::{BitOrder::Msb, LzwStatus, decode::Decoder};
        let mut d = if early { Decoder::with_tiff_size_switch(Msb, 8) } else { Decoder::new(Msb, 8) };
        let (mut out, mut chunk, mut data) = (vec![], vec![0; 1 << 16], data);
        loop {
            let r = d.decode_bytes(data, &mut chunk);
            data = &data[r.consumed_in..];
            self.spend(r.consumed_out)?;
            out.extend_from_slice(&chunk[..r.consumed_out]);
            match r.status {
                Ok(LzwStatus::Done) => return Ok(out),
                Ok(LzwStatus::Ok) if r.consumed_in + r.consumed_out > 0 => {}
                _ => {
                    self.torn.set(true);
                    return Ok(out);
                }
            }
        }
    }
    fn ascii85(&self, data: &[u8]) -> Result<Vec<u8>, String> {
        let out = ascii85(data, self.unpacked.get());
        self.spend(out.len())?;
        Ok(out)
    }
    fn run_length(&self, mut data: &[u8]) -> Result<Vec<u8>, String> {
        let mut out = vec![];
        // кожні два байти дають до 128, тож межу перевіряємо дорогою, а не наприкінці
        while let [n, rest @ ..] = data
            && out.len() <= self.unpacked.get()
        {
            data = match n {
                128 => break,
                0..=127 => {
                    let (a, b) = rest.split_at((*n as usize + 1).min(rest.len()));
                    out.extend_from_slice(a);
                    b
                }
                _ => {
                    let Some((&v, b)) = rest.split_first() else { break };
                    out.resize(out.len() + 257 - *n as usize, v);
                    b
                }
            };
        }
        self.spend(out.len())?;
        Ok(out)
    }

    /// Кількість сторінок і сторінка з потрібним номером.
    fn pages(&self, wanted: usize) -> Result<(usize, Option<Page>), String> {
        let (mut count, mut found) = (0, None);
        let root = self.key(&self.trailer, "Root");
        let pages = root.dict().and_then(|d| d.get("Pages")).cloned();
        let mut stack: Vec<(Obj, Rc<Dict>)> = pages.map(|p| (p, Rc::default())).into_iter().collect();
        let (mut seen, mut left) = (HashSet::new(), MAX_VALUES);
        while let Some((o, up)) = stack.pop() {
            if let Obj::Ref(n) = o
                && !seen.insert(n)
            {
                continue;
            }
            let Some(d) = self.get(&o).dict().cloned() else { continue };
            let kids = self.key(&d, "Kids");
            if let Obj::Arr(kids) = &kids {
                // усі вузли можуть посилатися на один довгий список
                left = left.checked_sub(kids.len()).ok_or_else(|| tr(BOMB))?;
                let own: Vec<_> = ["MediaBox", "CropBox", "Rotate", "Resources"].into_iter().filter_map(|k| Some((k.into(), d.get(k)?.clone()))).collect();
                let mut all = up;
                if !own.is_empty() {
                    Rc::make_mut(&mut all).extend(own);
                }
                stack.extend(kids.iter().rev().map(|k| (k.clone(), all.clone())));
            } else {
                count += 1;
                if count == wanted {
                    found = Some(Page { dict: d, inherited: up });
                }
            }
        }
        // дерево сторінок втрачено: беремо сторінки в тому порядку, в якому вони лежать у файлі
        if count == 0 && self.rebuilt {
            let mut all: Vec<_> = self
                .xref
                .iter()
                .filter_map(|(&n, e)| {
                    if let Entry::At(at) = e {
                        Some((*at, 0, n))
                    } else if let Entry::In(p, i) = e {
                        Some((usize::MAX, (*p as usize) << 32 | i, n))
                    } else {
                        None
                    }
                })
                .collect();
            all.sort_unstable();
            for (.., n) in all {
                let o = self.load(n);
                if let Obj::Dict(d) = &o
                    && self.key(d, "Type").name() == "Page"
                {
                    count += 1;
                    if count == wanted {
                        found = Some(Page { dict: d.clone(), inherited: Rc::default() });
                    }
                }
            }
        }
        if count == 0 && self.values.get() == 0 {
            return Err(tr(BOMB).into());
        }
        Ok((count, found))
    }
}

fn find(b: &[u8], what: &[u8]) -> Option<usize> {
    let (&first, n) = (what.first()?, what.len());
    let mut at = 0;
    while at + n <= b.len() {
        at += b[at..].iter().position(|&c| c == first)?;
        if b[at..].starts_with(what) {
            return Some(at);
        }
        at += 1;
    }
    None
}

/// Номер об'єкта перед словом obj і де він починається.
fn number_before(b: &[u8], end: usize) -> Option<(u32, usize)> {
    let back = |mut at: usize, ok: fn(u8) -> bool| {
        while at > 0 && end - at < 64 && ok(b[at - 1]) {
            at -= 1;
        }
        at
    };
    let digit = |c: u8| c.is_ascii_digit();
    let a = back(end, space);
    let g = back(a, digit);
    let s = back(g, space);
    let n = back(s, digit);
    (g < a && s < g && n < s).then(|| Some((std::str::from_utf8(&b[n..s]).ok()?.parse().ok()?, n)))?
}

/// most — більше байтів не потрібно: літера z дає чотири.
fn ascii85(data: &[u8], most: usize) -> Vec<u8> {
    let (mut out, mut group, mut n) = (vec![], 0u32, 0);
    for &c in data {
        if out.len() > most {
            break;
        }
        match c {
            b'z' if n == 0 => out.extend([0; 4]),
            b'!'..=b'u' => {
                group = group.wrapping_mul(85).wrapping_add((c - b'!') as u32);
                n += 1;
                if n == 5 {
                    out.extend(group.to_be_bytes());
                    (group, n) = (0, 0);
                }
            }
            b'~' => break,
            _ => {}
        }
    }
    if n > 1 {
        for _ in n..5 {
            group = group.wrapping_mul(85).wrapping_add(84);
        }
        out.extend(&group.to_be_bytes()[..n - 1]);
    }
    out
}

/// Знімає передбачення PNG і TIFF: у стиснених таблицях об'єктів воно є майже завжди.
fn unpredict(mut data: Vec<u8>, kind: usize, colors: usize, bits: usize, columns: usize) -> Option<Vec<u8>> {
    let row = colors.checked_mul(bits)?.checked_mul(columns)?.div_ceil(8);
    let step = (colors * bits).div_ceil(8);
    if row == 0 || step == 0 || row > 1 << 26 {
        return None;
    }
    if kind == 2 {
        if bits == 8 {
            data.chunks_mut(row).for_each(|r| (step..r.len()).for_each(|i| r[i] = r[i].wrapping_add(r[i - step])));
        }
        return Some(data);
    }
    let mut out: Vec<u8> = Vec::with_capacity(data.len());
    let mut old = vec![0; row];
    for line in data.chunks(row + 1) {
        let mut new = vec![0; row];
        for (i, &v) in line[1..].iter().enumerate() {
            let (left, up, corner) = (if i < step { 0 } else { new[i - step] }, old[i], if i < step { 0 } else { old[i - step] });
            new[i] = v.wrapping_add(match line[0] {
                1 => left,
                2 => up,
                3 => ((left as u16 + up as u16) / 2) as u8,
                4 => {
                    let p = left as i32 + up as i32 - corner as i32;
                    let far = |v: u8| (p - v as i32).abs();
                    if far(left) <= far(up) && far(left) <= far(corner) {
                        left
                    } else if far(up) <= far(corner) {
                        up
                    } else {
                        corner
                    }
                }
                _ => 0,
            });
        }
        out.extend_from_slice(&new[..line.len() - 1]);
        old = new;
    }
    Some(out)
}

// ---------------------------------------------------------------- кольори

#[derive(Clone, Copy, PartialEq)]
enum Ink {
    None,
    Rgb([u8; 3]),
    Pattern,
}

/// Функція особливої фарби: основний колір, значення для 0 і 1, степінь.
type Mix = (Space, Vec<f64>, Vec<f64>, f64);

#[derive(Clone)]
enum Space {
    Gray,
    Rgb,
    Cmyk,
    Lab,
    Pattern,
    Indexed(Rc<Space>, Rc<[u8]>),
    /// Особлива фарба (Separation). Без функції — просто відтінок сірого.
    Tint(Option<Rc<Mix>>),
    /// Фарба None нічого не малює.
    Nothing,
}

impl Space {
    fn size(&self) -> usize {
        match self {
            Space::Rgb | Space::Lab => 3,
            Space::Cmyk => 4,
            _ => 1,
        }
    }
    /// Колір, який діє відразу після вибору простору.
    fn initial(&self) -> Ink {
        match self {
            Space::Cmyk => self.ink(&[0.0, 0.0, 0.0, 1.0]),
            Space::Tint(_) => self.ink(&[1.0]),
            Space::Pattern => Ink::Pattern,
            _ => self.ink(&[0.0; 3]),
        }
    }
    fn ink(&self, v: &[f64]) -> Ink {
        let at = |i: usize| v.get(i).copied().filter(|v| v.is_finite()).unwrap_or(0.0);
        let unit = |i: usize| at(i).clamp(0.0, 1.0);
        let byte = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        Ink::Rgb(match self {
            Space::Gray => [byte(at(0)); 3],
            Space::Rgb => [byte(at(0)), byte(at(1)), byte(at(2))],
            Space::Cmyk => [0, 1, 2].map(|i| byte((1.0 - unit(i)) * (1.0 - unit(3)))),
            Space::Lab => {
                let l = (at(0) + 16.0) / 116.0;
                let f = |t: f64| if t > 6.0 / 29.0 { t * t * t } else { (t - 4.0 / 29.0) * 108.0 / 841.0 };
                let (x, y, z) = (0.9505 * f(l + at(1) / 500.0), f(l), 1.089 * f(l - at(2) / 200.0));
                [3.2406 * x - 1.5372 * y - 0.4986 * z, -0.9689 * x + 1.8758 * y + 0.0415 * z, 0.0557 * x - 0.204 * y + 1.057 * z]
                    .map(|v| byte(if v <= 0.0031308 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }))
            }
            Space::Pattern => return Ink::Pattern,
            Space::Nothing => return Ink::None,
            Space::Indexed(base, table) => {
                let n = base.size();
                let i = at(0).clamp(0.0, 255.0) as usize * n;
                let v: Vec<f64> = (i..i + n).map(|i| table.get(i).copied().unwrap_or(0) as f64 / 255.0).collect();
                return match **base {
                    Space::Lab => base.ink(&[v[0] * 100.0, v[1] * 255.0 - 128.0, v[2] * 255.0 - 128.0]),
                    _ => base.ink(&v),
                };
            }
            Space::Tint(Some(f)) => {
                let t = unit(0).powf(f.3);
                let v: Vec<f64> = f.1.iter().zip(&f.2).map(|(a, b)| a + (b - a) * t).collect();
                return f.0.ink(&v);
            }
            Space::Tint(None) => [byte(1.0 - v.iter().copied().fold(0.0, f64::max)); 3],
        })
    }
}

// ---------------------------------------------------------------- контури

/// Неперервна лінія в міліметрах: початок і відрізки; криві мають дві керівні точки.
struct Contour {
    from: Pt,
    segs: Vec<(Option<(Pt, Pt)>, Pt)>,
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
            self.segs.push((None, to));
        }
    }
    fn curve(&mut self, a: Pt, b: Pt, to: Pt) {
        let p = self.end();
        if a != p || b != p || to != p {
            self.segs.push((Some((a, b)), to));
        }
    }
    /// Прямі поспіль → ламана, криві поспіль → сплайн: так само, як у SVG.
    fn shapes(mut self, out: &mut Vec<Shape>) {
        if self.segs.is_empty() {
            return;
        }
        if self.closed && self.end().dist(self.from) <= SAME {
            self.segs.last_mut().unwrap().1 = self.from;
        } else if self.closed {
            self.line(self.from);
        }
        let closed = self.closed && self.segs.iter().all(|s| s.0.is_none());
        let mut from = self.from;
        for run in self.segs.chunk_by(|a, b| a.0.is_none() == b.0.is_none()) {
            match run {
                [(None, b)] if !closed => out.push(Shape::Line { a: from, b: *b }),
                [(None, _), ..] => {
                    let mut v: Vec<Vertex> = std::iter::once(from).chain(run.iter().map(|s| s.1)).map(|p| Vertex { p, bulge: 0.0 }).collect();
                    if closed {
                        v.pop();
                    }
                    out.push(Shape::Path { v, closed });
                }
                _ => {
                    // ланцюг кривих Безьє — це точно B-сплайн, де кожен вузол повторено тричі
                    let (mut ctrl, mut knots) = (vec![from], vec![0.0; 4]);
                    for (i, &(c, to)) in run.iter().enumerate() {
                        ctrl.extend(c.map(|(a, b)| [a, b, to]).into_iter().flatten());
                        knots.extend([(i + 1) as f64; 3]);
                    }
                    knots.push(run.len() as f64);
                    out.extend(Spline::new(3, knots, ctrl, vec![]).map(Shape::Spline));
                }
            }
            from = run[run.len() - 1].1;
        }
    }
}

// ---------------------------------------------------------------- вміст сторінки

#[derive(Clone)]
struct State {
    /// Одиниці вмісту → міліметри креслення.
    m: Affine,
    stroke: Ink,
    fill: Ink,
    stroke_space: Space,
    fill_space: Space,
    /// Повністю прозорі лінії або заливка.
    clear: (bool, bool),
    dashed: bool,
    wide: bool,
}

struct Reader<'f, 'a> {
    f: &'f File<'a>,
    doc: Document,
    seen: usize,
    skipped: usize,
    tally: BTreeMap<(Level, String, String), usize>,
    names: HashMap<String, usize>,
    repeats: HashMap<String, usize>,
    /// Шари PDF, які вже траплялися: ключ — номер об'єкта або назва.
    groups: HashMap<String, usize>,
    /// Номери вимкнених шарів; None — вимкнено всі, крім увімкнених явно.
    off: HashSet<u32>,
    on: Option<HashSet<u32>>,
    painted: HashSet<usize>,
    /// Форми, всередині яких ми зараз: захист від форми, що малює сама себе.
    stack: Vec<usize>,
    text: usize,
    max_text: usize,
    /// Форми, які вже малювали: перший раз — безкоштовно, рахуємо лише повтори.
    drawn: HashSet<usize>,
    points: usize,
    full: bool,
    path: Vec<Contour>,
    clip: bool,
    flaw: bool,
}

impl<'f, 'a> Reader<'f, 'a> {
    fn new(f: &'f File<'a>) -> Self {
        let mut r = Reader {
            f,
            doc: Document::default(),
            seen: 0,
            skipped: 0,
            tally: BTreeMap::new(),
            names: HashMap::new(),
            repeats: HashMap::new(),
            groups: HashMap::new(),
            off: HashSet::new(),
            on: None,
            painted: HashSet::new(),
            stack: vec![],
            text: 0,
            max_text: 0,
            drawn: HashSet::new(),
            points: 0,
            full: false,
            path: vec![],
            clip: false,
            flaw: false,
        };
        let refs = |o: Obj| o.items().iter().filter_map(|o| if let Obj::Ref(n) = o { Some(*n) } else { None }).collect::<HashSet<_>>();
        let root = f.key(&f.trailer, "Root");
        if let Some(d) = root.dict().and_then(|d| f.within(d, "OCProperties", "D")).map(|d| f.get(&d)).as_ref().and_then(Obj::dict) {
            r.off = refs(f.key(d, "OFF"));
            r.on = (f.key(d, "BaseState").name() == "OFF").then(|| refs(f.key(d, "ON")));
        }
        r
    }

    fn run(mut self, page: &Page, number: usize, count: usize) -> Result<Import, String> {
        let f = self.f;
        let own = |k: &str| match f.key(&page.dict, k) {
            Obj::Null => f.key(&page.inherited, k),
            o => o,
        };
        let rect = |k: &str| {
            let v: Vec<f64> = own(k).items().iter().filter_map(|o| f.get(o).num()).collect();
            let &[a, b, c, d] = &v[..] else { return None };
            let r = (a.min(c), b.min(d), a.max(c), b.max(d));
            (r.2 - r.0 > 0.0 && r.3 - r.1 > 0.0 && v.iter().all(|v| v.abs() < 1e9)).then_some(r)
        };
        let media = rect("MediaBox").unwrap_or_else(|| {
            self.note(tr("У файлі немає розміру сторінки: взято аркуш Letter"));
            (0.0, 0.0, 612.0, 792.0)
        });
        let cut = rect("CropBox").map(|c| (c.0.max(media.0), c.1.max(media.1), c.2.min(media.2), c.3.min(media.3)));
        let b = cut.filter(|c| c.2 > c.0 && c.3 > c.1).unwrap_or(media);
        let (w, h) = (b.2 - b.0, b.3 - b.1);
        // поворот за годинниковою стрілкою; нижній лівий кут побаченої сторінки — початок координат
        let turn = match own("Rotate").num().map(|v| v.rem_euclid(360.0)) {
            Some(90.0) => Affine { a: 0.0, b: -1.0, c: 1.0, d: 0.0, e: 0.0, f: w },
            Some(180.0) => Affine { a: -1.0, b: 0.0, c: 0.0, d: -1.0, e: w, f: h },
            Some(270.0) => Affine { a: 0.0, b: 1.0, c: -1.0, d: 0.0, e: h, f: 0.0 },
            _ => Affine::IDENTITY,
        };
        let k = POINT * f.key(&page.dict, "UserUnit").num().filter(|v| *v > 0.0 && *v < 1e6).unwrap_or(1.0);
        if count > 1 {
            self.note(&tf!("Сторінок у файлі: {}. Прочитано лише сторінку {}", count, number));
        }
        let state = State {
            m: Affine::scale(k, k) * turn * Affine::translate(pt(-b.0, -b.1)),
            stroke: Ink::Rgb([0; 3]),
            fill: Ink::Rgb([0; 3]),
            stroke_space: Space::Gray,
            fill_space: Space::Gray,
            clear: (false, false),
            dashed: false,
            wide: false,
        };
        let content = self.content(&page.dict)?;
        self.max_text = content.len().saturating_mul(8).saturating_add(MAX_REUSED_TEXT).min(MAX_TEXT);
        let res = own("Resources").dict().cloned().unwrap_or_default();
        self.play(&content, &res, state, None);
        for a in f.key(&page.dict, "Annots").items().iter().take(100_000) {
            if let Some(d) = f.get(a).dict()
                && !matches!(f.key(d, "Subtype").name(), "Link" | "Popup")
            {
                self.skip(tr("Примітка або поле форми (annotation)"), None);
            }
        }
        if f.values.get() == 0 {
            self.stop();
        }
        if f.torn.get() {
            self.add(Level::Changed, tr("Частину даних пошкоджено: прочитано лише те, що вціліло"), None);
        }
        if f.rebuilt {
            self.add(Level::Changed, tr("Файл пошкоджено: його склад відновлено, перевірте, чи все на місці"), None);
        }
        if self.doc.objects.is_empty() && f.within(&page.dict, "PieceInfo", "Illustrator").is_some() {
            self.note(tr("Файл Illustrator може бути збережений без вмісту PDF: відкрийте його в Illustrator і збережіть з позначкою «Створити файл, сумісний із PDF»"));
        }
        let items = self.tally.into_iter().map(|((level, text, layer), count)| Item { level, text, layer, count }).collect();
        Ok(Import { doc: self.doc, report: Report { items, seen: self.seen, imported: self.seen - self.skipped, skipped: self.skipped }, units: Some(Units::Mm) })
    }

    /// Вміст сторінки буває розрізаний на кілька потоків.
    fn content(&mut self, page: &Dict) -> Result<Vec<u8>, String> {
        let o = match self.f.key(page, "Contents") {
            Obj::Null if page.contains_key("Contents") => Obj::Bool(false),
            o => o,
        };
        let (single, mut out) = ([o.clone()], vec![]);
        for part in if let Obj::Arr(v) = &o { &v[..] } else { &single } {
            let part = self.f.get(part);
            if !matches!(part, Obj::Stream(..)) {
                // сторінка без вмісту — звичайна порожня сторінка, а вміст, якого немає, — втрата
                self.f.torn.set(self.f.torn.get() || !matches!(o, Obj::Null));
                continue;
            }
            let data = self.f.data(&part).map_err(|e| tf!("Вміст сторінки не прочитано: {}", e))?;
            if out.len() + data.len() > MAX_UNPACKED {
                return Err(tr(BOMB).into());
            }
            out.extend_from_slice(&data);
            out.push(b'\n');
        }
        Ok(out)
    }

    fn note(&mut self, text: &str) {
        self.add(Level::Note, text, None);
    }
    fn add(&mut self, level: Level, text: impl Into<String>, layer: Option<usize>) {
        let layer = layer.map_or(String::new(), |l| self.doc.layers[l].name.clone());
        let mut key = (level, text.into(), layer);
        if self.tally.len() >= MAX_ITEMS && !self.tally.contains_key(&key) {
            key = (level, tr("Інші зауваження: їх забагато, щоб показати кожне").into(), String::new());
        }
        *self.tally.entry(key).or_default() += 1;
    }
    fn skip(&mut self, text: impl Into<String>, layer: Option<usize>) {
        self.seen += 1;
        self.skipped += 1;
        self.add(Level::Skipped, text, layer);
    }
    fn stop(&mut self) {
        if !self.full {
            self.full = true;
            self.skip(tr(FULL), None);
        }
    }

    // шари

    fn named(&mut self, name: String) -> usize {
        self.doc.layers.push(Layer { name: name.clone(), color: [0; 3], visible: true });
        self.names.insert(name, self.doc.layers.len() - 1);
        self.doc.layers.len() - 1
    }
    /// Шар PDF за записом /OC; різні шари з однаковою назвою не зливаємо.
    fn group(&mut self, o: &Obj, name: &str, up: Option<usize>, s: &State) -> Option<usize> {
        let (mut o, f) = (o.clone(), self.f);
        for _ in 0..4 {
            // набір шарів (OCMD): беремо перший
            let value = f.get(&o);
            let Some(inner) = value.dict().and_then(|d| d.get("OCGs")) else { break };
            o = match f.get(inner) {
                Obj::Arr(v) => v.first()?.clone(),
                _ => inner.clone(),
            };
        }
        let value = f.get(&o);
        let d = value.dict()?;
        let id = if let Obj::Ref(n) = o { Some(n) } else { None };
        let key = id.map_or_else(|| format!("/{name}"), |n| n.to_string());
        if let Some(&l) = self.groups.get(&key) {
            return Some(l);
        }
        let title = if let Obj::Str(s) = f.key(d, "Name") { text(&s) } else { String::new() };
        let base = if title.is_empty() { tr("Шар").to_owned() } else { title };
        let mut name = base.clone();
        while self.names.contains_key(&name) {
            let k = self.repeats.entry(base.clone()).or_insert(1);
            *k += 1;
            name = format!("{base} ({k})");
        }
        let l = self.named(name);
        let shown = id.is_none_or(|n| self.on.as_ref().map_or(!self.off.contains(&n), |on| on.contains(&n)));
        self.doc.layers[l].visible = shown && up.is_none_or(|p| self.doc.layers[p].visible);
        if !self.doc.layers[l].visible {
            self.add(Level::Note, tr("Шар приховано у файлі: він прочитаний, але не показаний"), Some(l));
        }
        if let Ink::Rgb(rgb) = s.stroke {
            self.doc.layers[l].color = rgb;
        }
        self.groups.insert(key, l);
        Some(l)
    }

    // кольори

    fn space(&mut self, o: &Obj, res: &Dict, depth: usize) -> Space {
        let f = self.f;
        let o = f.get(o);
        if depth > 6 {
            return Space::Tint(None);
        }
        match &o {
            Obj::Name(n) => match &**n {
                "DeviceGray" | "G" | "CalGray" => Space::Gray,
                "DeviceRGB" | "RGB" | "CalRGB" => Space::Rgb,
                "DeviceCMYK" | "CMYK" => Space::Cmyk,
                "Pattern" => Space::Pattern,
                n => match f.within(res, "ColorSpace", n) {
                    Some(o) => self.space(&o, res, depth + 1),
                    None => Space::Tint(None),
                },
            },
            Obj::Arr(v) => {
                let at = |i: usize| v.get(i).map_or(Obj::Null, |o| f.get(o));
                match at(0).name() {
                    "ICCBased" => match at(1).dict().and_then(|d| f.key(d, "N").index()) {
                        Some(1) => Space::Gray,
                        Some(4) => Space::Cmyk,
                        _ => Space::Rgb,
                    },
                    "Lab" => Space::Lab,
                    "Indexed" | "I" => {
                        let base = self.space(&at(1), res, depth + 1);
                        let table: Rc<[u8]> = match at(3) {
                            Obj::Str(s) => s,
                            o => f.data(&o).map(|d| d[..d.len().min(1024)].into()).unwrap_or_default(),
                        };
                        Space::Indexed(Rc::new(base), table)
                    }
                    "Separation" if at(1).name() == "None" => Space::Nothing,
                    "Separation" => {
                        let func = at(3);
                        let tint = func.dict().filter(|d| f.key(d, "FunctionType").num() == Some(2.0)).map(|d| {
                            let list = |k: &str, default: f64| match f.key(d, k) {
                                Obj::Arr(v) => v.iter().take(4).filter_map(|o| f.get(o).num()).collect(),
                                _ => vec![default],
                            };
                            Rc::new((self.space(&at(2), res, depth + 1), list("C0", 0.0), list("C1", 1.0), f.key(d, "N").num().unwrap_or(1.0)))
                        });
                        Space::Tint(tint)
                    }
                    "DeviceN" => Space::Tint(None),
                    "" => Space::Tint(None),
                    _ => self.space(&at(0), res, depth + 1),
                }
            }
            _ => Space::Tint(None),
        }
    }
    /// Колір з аргументів команди; останнім аргументом буває назва візерунка.
    fn ink(&mut self, space: &Space, args: &[Obj]) -> Ink {
        if let Some(Obj::Name(_)) = args.last() {
            return Ink::Pattern;
        }
        if let Space::Tint(None) = space {
            self.add(Level::Note, tr("Особливу фарбу показано відтінком сірого"), None);
        }
        space.ink(&args.iter().filter_map(Obj::num).collect::<Vec<_>>())
    }

    // контури

    fn need<const N: usize>(&mut self, args: &[Obj]) -> Option<[f64; N]> {
        let v: Vec<f64> = args.iter().rev().take(N).rev().filter_map(Obj::num).collect();
        let v = v.try_into().ok();
        self.flaw |= v.is_none();
        v
    }
    fn spend(&mut self, points: usize) {
        self.points += points;
        if self.points > MAX_POINTS {
            self.stop();
        }
    }
    /// Контур, який зараз малюємо; після замикання новий починається з тієї самої точки.
    fn current(&mut self, points: usize) -> Option<&mut Contour> {
        self.spend(points);
        let Some(last) = self.path.last() else {
            self.flaw = true;
            return None;
        };
        if last.closed {
            let from = last.from;
            self.path.push(Contour::new(from));
        }
        self.path.last_mut()
    }
    fn start(&mut self, p: Pt) {
        self.points += 1;
        match self.path.last_mut() {
            Some(c) if c.segs.is_empty() => *c = Contour::new(p),
            _ => self.path.push(Contour::new(p)),
        }
    }

    fn paint(&mut self, s: &State, layer: Option<usize>, stroke: bool, fill: bool, close: bool) {
        let mut path = std::mem::take(&mut self.path);
        let (clip, flaw) = (std::mem::take(&mut self.clip), std::mem::take(&mut self.flaw));
        if clip {
            self.note(tr("Області відсікання (W) не застосовано: фігури взято цілими"));
        }
        if path.is_empty() && !flaw || clip && !stroke && !fill {
            return;
        }
        if close && let Some(c) = path.last_mut() {
            c.closed = true;
        }
        let drawn = |on: bool, ink: Ink, clear: bool| if on && !clear { ink } else { Ink::None };
        let (stroke, fill) = (drawn(stroke, s.stroke, s.clear.0), drawn(fill, s.fill, s.clear.1));
        let color = match (stroke, fill) {
            (Ink::None, Ink::None) => return self.skip(tr("Невидима фігура: немає ні обведення, ні заливки"), layer),
            (Ink::Rgb(v), _) | (Ink::None, Ink::Rgb(v)) => v,
            _ => [0; 3],
        };
        let k = s.m.det().abs().sqrt();
        if !(k.is_finite() && k > 1e-12) {
            return self.skip(tr("Фігуру стиснуто перетворенням у лінію або точку"), layer);
        }
        let mut shapes = vec![];
        for mut c in path {
            // заливка замикає контур сама, навіть якщо у файлі він розімкнений
            c.closed |= stroke == Ink::None && c.segs.len() > 1;
            c.shapes(&mut shapes);
        }
        if shapes.is_empty() {
            return self.skip(if flaw { tr("Зіпсований контур") } else { tr("Порожня фігура") }, layer);
        }
        if !shapes.iter().all(Shape::is_finite) {
            return self.skip(tr("Зіпсовані координати"), layer);
        }
        if self.doc.objects.len() + shapes.len() > MAX_OBJECTS {
            return self.stop();
        }
        let layer = layer.unwrap_or_else(|| {
            let name = format!("#{:02x}{:02x}{:02x}", color[0], color[1], color[2]);
            self.names.get(&name).copied().unwrap_or_else(|| self.named(name))
        });
        if self.painted.insert(layer) {
            self.doc.layers[layer].color = color;
        } else if self.doc.layers[layer].color != color {
            self.add(Level::Note, tr("Власний колір об'єктів не збережено: показано колір шару"), Some(layer));
        }
        let outlined = stroke != Ink::None;
        for (yes, level, text) in [
            (flaw, Level::Changed, "Контур зіпсовано: пропущено команди, яких не вдалося зрозуміти"),
            (!outlined, Level::Changed, "Заливка без обведення: взято її контур"),
            (outlined && fill != Ink::None, Level::Changed, "Заливку не перенесено: лишився контур"),
            (stroke == Ink::Pattern || fill == Ink::Pattern, Level::Changed, "Градієнт або візерунок не перенесено"),
            (s.dashed && outlined, Level::Changed, "Пунктир став суцільною лінією"),
            (s.wide && outlined, Level::Note, "Товщину ліній не враховано: взято середину лінії"),
        ] {
            if yes {
                self.add(level, tr(text), Some(layer));
            }
        }
        self.seen += 1;
        self.doc.objects.extend(shapes.into_iter().map(|shape| Object::new(layer, shape)));
    }

    // команди

    fn play(&mut self, data: &[u8], res: &Rc<Dict>, state: State, up: Option<usize>) {
        self.text += data.len();
        // час перевіряємо й тут: у форм, коротших за тисячу команд, до перевірки нижче не доходить
        if self.text > self.max_text.max(data.len()) || self.f.start.elapsed() > MAX_TIME {
            return self.stop();
        }
        let mut l = Lexer::new(data, 0, MAX_ARGS);
        let mut s = state;
        let mut saved: Vec<State> = vec![];
        // шари, відкриті командою BDC; кожна пара BMC…EMC теж займає місце
        let mut marks: Vec<Option<usize>> = vec![];
        let (mut lost_states, mut lost_marks) = (0usize, 0usize);
        let mut args: Vec<Obj> = vec![];
        let (mut words, mut count) = (false, 0usize);
        loop {
            let layer = marks.last().copied().unwrap_or(up);
            let word = match l.next(0) {
                Tok::Obj(o) => {
                    args.push(o);
                    continue;
                }
                Tok::Word(w) => w,
                Tok::End => {
                    if l.left == 0 {
                        self.add(Level::Changed, tr("Вміст сторінки пошкоджено: прочитано лише частину до помилки"), None);
                    }
                    break;
                }
            };
            l.left = MAX_ARGS;
            count += 1;
            if count.is_multiple_of(1024) && self.f.start.elapsed() > MAX_TIME {
                self.stop();
            }
            if self.full {
                return;
            }
            let shape = |stroke, fill, close| (stroke, fill, close);
            let mut paint = None;
            match word {
                b"q" if saved.len() >= MAX_STATES => lost_states += 1,
                b"q" => saved.push(s.clone()),
                b"Q" if lost_states > 0 => lost_states -= 1,
                b"Q" => s = saved.pop().unwrap_or(s),
                b"cm" => match self.need(&args) {
                    Some([a, b, c, d, e, f]) => s.m = s.m * Affine { a, b, c, d, e, f },
                    None => self.add(Level::Changed, tr("Зіпсоване перетворення (cm): частина фігур може стояти не на місці"), layer),
                },
                b"m" => {
                    if let Some([x, y]) = self.need(&args) {
                        self.start(s.m.apply(pt(x, y)));
                    }
                }
                b"l" => {
                    if let Some([x, y]) = self.need(&args)
                        && let Some(c) = self.current(1)
                    {
                        c.line(s.m.apply(pt(x, y)));
                    }
                }
                b"c" => {
                    if let Some([a, b, c, d, x, y]) = self.need(&args)
                        && let Some(o) = self.current(3)
                    {
                        o.curve(s.m.apply(pt(a, b)), s.m.apply(pt(c, d)), s.m.apply(pt(x, y)));
                    }
                }
                b"v" | b"y" => {
                    if let Some([a, b, x, y]) = self.need(&args)
                        && let Some(o) = self.current(3)
                    {
                        let (p, to) = (s.m.apply(pt(a, b)), s.m.apply(pt(x, y)));
                        let from = o.end();
                        if word == b"v" { o.curve(from, p, to) } else { o.curve(p, to, to) }
                    }
                }
                b"h" => match self.path.last_mut() {
                    Some(c) => c.closed = true,
                    None => self.flaw = true,
                },
                b"re" => {
                    if let Some([x, y, w, h]) = self.need(&args) {
                        self.start(s.m.apply(pt(x, y)));
                        self.spend(3);
                        let c = self.path.last_mut().unwrap();
                        for (x, y) in [(x + w, y), (x + w, y + h), (x, y + h)] {
                            c.line(s.m.apply(pt(x, y)));
                        }
                        c.closed = true;
                    }
                }
                b"W" | b"W*" => self.clip = true,
                b"n" => paint = Some(shape(false, false, false)),
                b"S" => paint = Some(shape(true, false, false)),
                b"s" => paint = Some(shape(true, false, true)),
                b"f" | b"F" | b"f*" => paint = Some(shape(false, true, false)),
                b"B" | b"B*" => paint = Some(shape(true, true, false)),
                b"b" | b"b*" => paint = Some(shape(true, true, true)),
                b"w" => s.wide = true,
                b"d" => s.dashed = args.first().is_some_and(|a| a.items().iter().any(|v| v.num().is_some_and(|v| v > 0.0))),
                b"G" | b"RG" | b"K" | b"g" | b"rg" | b"k" => {
                    let space = match word.len() {
                        2 => Space::Rgb,
                        _ if word.eq_ignore_ascii_case(b"g") => Space::Gray,
                        _ => Space::Cmyk,
                    };
                    let ink = self.ink(&space, &args);
                    if word[0].is_ascii_uppercase() { (s.stroke, s.stroke_space) = (ink, space) } else { (s.fill, s.fill_space) = (ink, space) }
                }
                b"CS" | b"cs" => {
                    let space = self.space(args.last().unwrap_or(&Obj::Null), res, 0);
                    let ink = space.initial();
                    if word == b"CS" { (s.stroke, s.stroke_space) = (ink, space) } else { (s.fill, s.fill_space) = (ink, space) }
                }
                b"SC" | b"SCN" => s.stroke = self.ink(&s.stroke_space, &args),
                b"sc" | b"scn" => s.fill = self.ink(&s.fill_space, &args),
                b"gs" => self.settings(args.last(), res, &mut s, layer),
                b"Do" => self.draw(args.last().map_or("", Obj::name), res, &s, layer),
                b"sh" => self.skip(tr("Градієнт (sh)"), layer),
                b"BI" => {
                    self.skip(tr("Зображення: растрові картинки не переносяться"), layer);
                    if !inline_image(&mut l) {
                        self.add(Level::Changed, tr("Вміст сторінки пошкоджено: прочитано лише частину до помилки"), None);
                    }
                }
                b"BMC" | b"BDC" if marks.len() >= MAX_STATES => lost_marks += 1,
                b"BMC" => marks.push(layer),
                b"BDC" => {
                    let name = args.get(1).map_or("", Obj::name);
                    let group = args.first().filter(|a| a.name() == "OC").and_then(|_| self.f.within(res, "Properties", name));
                    let own = group.and_then(|o| self.group(&o, name, layer, &s));
                    marks.push(own.or(layer));
                }
                b"EMC" if lost_marks > 0 => lost_marks -= 1,
                b"EMC" => {
                    marks.pop();
                }
                b"Tj" | b"TJ" | b"'" | b"\"" => words = true,
                b"BT" | b"ET" => {
                    if std::mem::take(&mut words) {
                        self.skip(tr(TEXT), layer);
                    }
                }
                b"j" | b"J" | b"M" | b"i" | b"ri" | b"BX" | b"EX" | b"MP" | b"DP" | b"d0" | b"d1" => {}
                b"Tc" | b"Tw" | b"Tz" | b"TL" | b"Tf" | b"Tr" | b"Ts" | b"Td" | b"TD" | b"Tm" | b"T*" => {}
                w => {
                    let name: String = w.iter().take(20).map(|&c| if c.is_ascii_graphic() { c as char } else { '?' }).collect();
                    self.add(Level::Changed, tf!("Невідома команда у вмісті сторінки ({}): її пропущено", name), layer);
                }
            }
            if let Some((stroke, fill, close)) = paint {
                self.paint(&s, layer, stroke, fill, close);
            }
            args.clear();
        }
        if words {
            self.skip(tr(TEXT), up);
        }
        // контур, який так і не намалювали: файл обірвано
        if !self.path.is_empty() {
            self.path.clear();
            self.skip(tr("Незакінчений контур наприкінці вмісту"), up);
        }
        (self.clip, self.flaw) = (false, false);
    }

    /// Параметри з /ExtGState.
    fn settings(&mut self, name: Option<&Obj>, res: &Dict, s: &mut State, layer: Option<usize>) {
        let f = self.f;
        let o = f.within(res, "ExtGState", name.map_or("", Obj::name)).map(|o| f.get(&o));
        let Some(d) = o.as_ref().and_then(Obj::dict) else { return };
        s.wide |= d.contains_key("LW");
        if let Obj::Arr(v) = f.key(d, "D") {
            s.dashed = v.first().is_some_and(|a| f.get(a).items().iter().any(|v| v.num().is_some_and(|v| v > 0.0)));
        }
        if let Some(a) = f.key(d, "CA").num() {
            s.clear.0 = a <= 0.0;
        }
        if let Some(a) = f.key(d, "ca").num() {
            s.clear.1 = a <= 0.0;
        }
        if f.key(d, "SMask").dict().is_some() {
            self.add(Level::Changed, tr("Маску прозорості не враховано: фігури взято цілими"), layer);
        }
    }

    /// Вкладена форма або картинка.
    fn draw(&mut self, name: &str, res: &Rc<Dict>, s: &State, up: Option<usize>) {
        let f = self.f;
        let o = f.within(res, "XObject", name).map_or(Obj::Null, |o| f.get(&o));
        let &Obj::Stream(ref d, at, _) = &o else { return self.skip(tr("Вкладена форма, якої немає у файлі"), up) };
        let layer = d.get("OC").and_then(|oc| self.group(oc, name, up, s)).or(up);
        match f.key(d, "Subtype").name() {
            "Form" => {}
            "Image" => return self.skip(tr("Зображення: растрові картинки не переносяться"), layer),
            _ => return self.skip(tr("Вбудований вміст невідомого виду (XObject)"), layer),
        }
        if self.stack.contains(&at) {
            return self.skip(tr("Вкладена форма, що містить сама себе"), layer);
        }
        if self.stack.len() >= MAX_FORMS {
            return self.skip(tf!("Форми вкладено глибше ніж на {} рівнів", MAX_FORMS), layer);
        }
        let data = match f.data(&o) {
            Ok(v) => v,
            Err(e) => return self.skip(tf!("Вкладену форму не прочитано: {}", e.trim_end_matches('.')), layer),
        };
        if self.drawn.insert(at) {
            self.max_text = self.max_text.saturating_add(data.len().saturating_mul(9)).min(MAX_TEXT);
        }
        let mut s = s.clone();
        // зайві числа роблять матрицю зіпсованою, тож весь список не потрібен: його читали б щоразу
        let v: Vec<f64> = f.key(d, "Matrix").items().iter().take(7).filter_map(|o| f.get(o).num()).collect();
        if let &[a, b, c, d, e, f] = &v[..] {
            s.m = s.m * Affine { a, b, c, d, e, f };
        }
        let own = f.key(d, "Resources").dict().cloned();
        // незакінчений контур належить тому, хто викликав форму
        let outer = (std::mem::take(&mut self.path), self.clip, self.flaw);
        self.stack.push(at);
        self.play(&data, own.as_ref().unwrap_or(res), s, layer);
        self.stack.pop();
        (self.path, self.clip, self.flaw) = outer;
    }
}

const TEXT: &str = "Текст: PDF не містить його контурів, тож перед експортом перетворіть текст на криві";

/// Пропускає вбудоване зображення після BI. false — кінця не знайдено.
fn inline_image(l: &mut Lexer) -> bool {
    let mut d = Dict::new();
    loop {
        match l.next(0) {
            Tok::Obj(Obj::Name(k)) => {
                if let Tok::Obj(v) = l.next(0) {
                    d.insert(k, v);
                }
            }
            Tok::Word(b"ID") => break,
            Tok::End => return false,
            _ => {}
        }
    }
    // після ID рівно один пробіл, далі двійкові дані
    let from = (l.at + 1).min(l.b.len());
    let data = &l.b[from..];
    let get = |a: &str, b: &str| d.get(a).or(d.get(b));
    let ends = |at: usize| data.get(at..at + 2) == Some(b"EI") && data.get(at + 2).is_none_or(|&c| space(c) || delimiter(c));
    let exact = || {
        let mask = matches!(get("ImageMask", "IM"), Some(Obj::Bool(true)));
        let colors = match get("ColorSpace", "CS") {
            _ if mask => 1,
            Some(Obj::Name(n)) => match &**n {
                "DeviceGray" | "G" => 1,
                "DeviceRGB" | "RGB" => 3,
                "DeviceCMYK" | "CMYK" => 4,
                _ => return None,
            },
            Some(Obj::Arr(_)) => 1,
            _ => return None,
        };
        let bits = if mask { 1 } else { get("BitsPerComponent", "BPC")?.index()? };
        get("Width", "W")?.index()?.checked_mul(colors)?.checked_mul(bits)?.div_ceil(8).checked_mul(get("Height", "H")?.index()?)
    };
    let known = get("Length", "L").and_then(Obj::index).or_else(|| if get("Filter", "F").is_none() { exact() } else { None });
    if let Some(n) = known.filter(|&n| n <= data.len()) {
        let gap = data[n..].iter().take(3).take_while(|c| space(**c)).count();
        if ends(n + gap) {
            l.at = from + n + gap + 2;
            return true;
        }
    }
    let mut at = 0;
    while let Some(i) = find(&data[at..], b"EI") {
        at += i;
        // ці дві літери трапляються і всередині картинки: після справжнього кінця йде звичайний текст
        let after = &data[at + 2..data.len().min(at + 18)];
        if (at == 0 || space(data[at - 1])) && ends(at) && after.iter().all(|&c| space(c) && c != 0 || (32..127).contains(&c)) {
            l.at = from + at + 2;
            return true;
        }
        at += 2;
    }
    l.at = l.b.len();
    false
}
