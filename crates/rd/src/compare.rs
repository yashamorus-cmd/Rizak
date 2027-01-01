//! Звірка двох файлів .rd команда за командою: наш проти зробленого в RDWorks.
use crate::read::{Command, Commands, RdFile};
use rizak_core::{tf, tr};
use std::fmt;

/// Скільки відмінностей показувати: далі файли просто різні, а список лише росте.
const MAX_DIFFERENCES: usize = 200;
/// Як далеко, у командах, шукати місце, де файли знову сходяться.
const WINDOW: usize = 64;

/// Відмінність. Команда є лише з одного боку — в іншому файлі її немає. Число — номер команди від 0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Difference<'a> {
    pub first: Option<(usize, &'a [u8])>,
    pub second: Option<(usize, &'a [u8])>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comparison<'a> {
    /// Ключі обох файлів.
    pub magic: [u8; 2],
    pub differences: Vec<Difference<'a>>,
    /// Показано лише перші відмінності.
    pub more: bool,
}

impl Comparison<'_> {
    pub fn same(&self) -> bool {
        self.magic[0] == self.magic[1] && self.differences.is_empty()
    }
}

struct Side<'a> {
    rest: Commands<'a>,
    index: usize,
}

impl<'a> Side<'a> {
    fn ahead(&self) -> Vec<&'a [u8]> {
        let mut rest = self.rest.clone();
        std::iter::from_fn(|| rest.next_bytes()).take(WINDOW).collect()
    }

    fn take(&mut self) -> Option<(usize, &'a [u8])> {
        let bytes = self.rest.next_bytes()?;
        self.index += 1;
        Some((self.index - 1, bytes))
    }
}

pub fn compare<'a>(first: &'a RdFile, second: &'a RdFile) -> Comparison<'a> {
    let mut out = Comparison { magic: [first.magic(), second.magic()], differences: vec![], more: false };
    let [mut a, mut b] = [first, second].map(|f| Side { rest: f.commands(), index: 0 });
    loop {
        let (mut next_a, mut next_b) = (a.rest.clone(), b.rest.clone());
        match (next_a.next_bytes(), next_b.next_bytes()) {
            (None, None) => return out,
            (x, y) if x == y => {
                a.take();
                b.take();
                continue;
            }
            _ => {}
        }
        let found: Vec<Difference> = match resync(&a.ahead(), &b.ahead()) {
            (0, 0) => vec![Difference { first: a.take(), second: b.take() }],
            (skip_a, skip_b) => {
                let only_a = (0..skip_a).map(|_| Difference { first: a.take(), second: None });
                only_a.chain((0..skip_b).map(|_| Difference { first: None, second: b.take() })).collect()
            }
        };
        out.differences.extend(found);
        if out.differences.len() > MAX_DIFFERENCES {
            out.differences.truncate(MAX_DIFFERENCES);
            out.more = true;
            return out;
        }
    }
}

/// Скільки команд пропустити з кожного боку, щоб далі знову йшли однакові за змістом. (0, 0) — перші дві команди є парою.
fn resync(a: &[&[u8]], b: &[&[u8]]) -> (usize, usize) {
    let (Some(a0), Some(b0)) = (a.first(), b.first()) else {
        // один файл скінчився: решта другого — зайва
        return (a.len(), b.len());
    };
    if key(a0) == key(b0) {
        // вставлена команда того самого виду: далі все збігається зі зсувом на одну
        let shifted = |long: &[&[u8]], short: &[&[u8]]| long.len() > 2 && short.len() > 1 && long[1..3] == short[..2];
        let next_same = a.len() > 1 && b.len() > 1 && a[1] == b[1];
        return match (next_same, shifted(a, b), shifted(b, a)) {
            (false, true, _) => (1, 0),
            (false, _, true) => (0, 1),
            _ => (0, 0),
        };
    }
    let near = |total: usize| (0..=total).map(move |i| (i, total - i)).filter(|(i, j)| *i < a.len() && *j < b.len());
    (1..a.len() + b.len()).flat_map(near).find(|(i, j)| key(a[*i]) == key(b[*j])).unwrap_or((0, 0))
}

/// Те, що робить команду «тією самою» за різних значень: код, а де є — ще й номер шару чи осі.
fn key(bytes: &[u8]) -> &[u8] {
    let len = match bytes {
        [0x80..=0xBF, ..] => 1,
        [0xC6, 0x31..=0x38 | 0x41 | 0x42, ..] | [0xC9, 0x04, ..] | [0xCA, 0x06 | 0x41, ..] => 3,
        [0xE7, 0x52..=0x55 | 0x61 | 0x62, ..] => 3,
        [0xDA, ..] => 4,
        _ => 2,
    };
    &bytes[..len.min(bytes.len())]
}

fn describe(f: &mut fmt::Formatter, bytes: &[u8]) -> fmt::Result {
    write!(f, "{} [", Command::decode(bytes))?;
    for (i, b) in bytes.iter().enumerate() {
        write!(f, "{}{b:02X}", if i > 0 { " " } else { "" })?;
    }
    f.write_str("]")
}

impl fmt::Display for Difference<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match (self.first, self.second) {
            (Some((i, a)), Some((j, b))) => {
                f.write_str(&tf!("№{}/{}: ", i, j))?;
                describe(f, a)?;
                f.write_str(" ↔ ")?;
                describe(f, b)
            }
            (Some((i, a)), None) => {
                f.write_str(&tf!("№{}, лише в першому: ", i))?;
                describe(f, a)
            }
            (None, Some((j, b))) => {
                f.write_str(&tf!("№{}, лише в другому: ", j))?;
                describe(f, b)
            }
            (None, None) => Ok(()),
        }
    }
}

impl fmt::Display for Comparison<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let [a, b] = self.magic;
        if self.same() {
            return f.write_str(tr("Файли однакові"));
        }
        if a != b {
            writeln!(f, "{}", tf!("Різні ключі перемішування: {} і {}", format!("{a:#04X}"), format!("{b:#04X}")))?;
        }
        self.differences.iter().try_for_each(|d| writeln!(f, "{d}"))?;
        if self.more {
            writeln!(f, "{}", tf!("Показано перші {} відмінностей, є ще", MAX_DIFFERENCES))?;
        }
        Ok(())
    }
}
