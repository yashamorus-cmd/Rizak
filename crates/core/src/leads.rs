//! Вхід і вихід променя, перекриття замикання й перемички. Креслення не змінюється: це лише шлях променя.
use crate::contour::{Grid, inside};
use crate::nodes::cross;
use crate::parts::Nest;
use crate::{Bounds, Pt, pt, tr};

/// Кінці, ближчі за це, мм, — одна точка: верстат рахує в мікрометрах.
const JOIN: f64 = 1e-3;
/// Вершина, ближча за це, мм, до краю проходу зіллється з ним: інакше лишився б відрізок з похибки округлення.
const ZERO: f64 = 1e-9;
/// Площа проти квадрата довжини, менша за це, — контур складено в лінію: де в нього відхід, невідомо.
const FLAT: f64 = 1e-12;
/// Сума двох одиничних напрямків, коротша за це, — розворот на 180°: бісектриси немає.
const TURN: f64 = 1e-6;
/// Ближче за це, мм, до контуру вхід не перевіряємо на перетин: там він сам до контуру прилягає.
const NEAR: f64 = 0.01;
/// Ближче за це, мм, — уже дотик: інакше рівно впертий у стінку вхід проскочив би через округлення.
const TOUCH: f64 = 1e-4;
/// Клітинка пошуку, мм: близько до звичайної довжини входу, тож вхід переглядає лише кілька клітинок.
const CELL: f64 = 2.0;
/// Скільки клітинок у середньому може зайняти відрізок: довгі лінії збільшують клітинку, а не пам'ять.
const SPREAD: f64 = 8.0;
/// Крок уздовж відрізка в клітинках. Менший за 1, щоб сусідні клітинки накривали ще й NEAR.
const STEP: f64 = 0.9;
/// Довший за 100 мм вхід — найпевніше описка: він пішов би через увесь лист.
const MAX_LENGTH: f64 = 100.0;
/// Більше перемичок на контурі — описка: їх і ламати довелося б руками.
const MAX_TABS: u32 = 99;

/// Усе в міліметрах; 0 — вимкнено.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Leads {
    /// Довжина входу: промінь вмикається у відході й підходить до контуру.
    pub lead_in: f64,
    /// Довжина виходу: промінь після контуру відходить у відхід.
    pub lead_out: f64,
    /// На скільки промінь проходить далі за місце замикання.
    pub overlap: f64,
    /// Скільки перемичок лишити на контурі.
    pub tabs: u32,
    /// Ширина однієї перемички.
    pub tab: f64,
}

impl Leads {
    pub fn is_off(&self) -> bool {
        *self == Leads::default()
    }
    /// Що не так із числами; сумнівне не виправляємо.
    pub fn check(&self) -> Result<(), &'static str> {
        let wrong = |v: f64| !(0.0..=MAX_LENGTH).contains(&v);
        if wrong(self.lead_in) {
            Err(tr("вхід має бути від 0 до 100 мм"))
        } else if wrong(self.lead_out) {
            Err(tr("вихід має бути від 0 до 100 мм"))
        } else if wrong(self.overlap) {
            Err(tr("перекриття має бути від 0 до 100 мм"))
        } else if wrong(self.tab) {
            Err(tr("ширина перемички має бути від 0 до 100 мм"))
        } else if self.tabs > MAX_TABS {
            Err(tr("перемичок має бути не більше 99"))
        } else if self.tabs > 0 && self.tab == 0.0 {
            Err(tr("ширина перемички має бути більшою за 0"))
        } else {
            Ok(())
        }
    }
}

/// Усе, що ріжеться наскрізь: вхід чи вихід не має цього перетинати.
pub struct Fence {
    /// Точки всіх ліній підряд; відрізок — номер його першої точки.
    points: Vec<Pt>,
    grid: Grid,
    step: f64,
    /// Замкнені лінії: за ними видно, де деталь, а де отвір.
    nest: Nest,
    /// Де про відхід нічого певного не скажеш: габарити груп ліній, що торкаються одна одної й серед яких є незамкнена.
    unsure: Vec<Bounds>,
}

/// Середини шматків відрізка, не довших за step.
fn middles(a: Pt, b: Pt, step: f64) -> impl Iterator<Item = Pt> {
    let n = ((a.dist(b) / step).ceil() as usize).max(1);
    (0..n).map(move |i| a + (b - a) * ((i as f64 + 0.5) / n as f64))
}

/// Чи перетинаються або торкаються два відрізки.
fn meet(a: Pt, b: Pt, c: Pt, d: Pt) -> bool {
    let apart = |a: Pt, b: Pt, c: Pt, d: Pt| (cross(b - a, c - a) > 0.0) != (cross(b - a, d - a) > 0.0);
    let touch = |p: Pt, a: Pt, b: Pt| p.dist_to_segment(a, b) <= TOUCH;
    (apart(a, b, c, d) && apart(c, d, a, b)) || touch(a, c, d) || touch(b, c, d) || touch(c, a, b) || touch(d, a, b)
}

impl Fence {
    pub fn new<'a>(lines: impl IntoIterator<Item = &'a [Pt]>) -> Fence {
        let (mut points, mut starts): (Vec<Pt>, Vec<usize>) = (vec![], vec![]);
        for line in lines {
            starts.push(points.len());
            points.extend_from_slice(line);
        }
        let spans = || starts.iter().enumerate().flat_map(|(i, &from)| from..starts.get(i + 1).map_or(points.len(), |&z| z).saturating_sub(1));
        let sizes = || spans().map(|s| points[s].dist(points[s + 1])).filter(|d| d.is_finite());
        let cell = CELL.max(sizes().sum::<f64>() / (SPREAD * sizes().count().max(1) as f64));
        let (mut grid, step) = (Grid::new(cell), cell * STEP);
        for s in spans().filter(|&s| points[s].dist(points[s + 1]).is_finite()) {
            middles(points[s], points[s + 1], step).for_each(|p| grid.add_point(p, s));
        }
        let lines: Vec<&[Pt]> = (0..starts.len()).map(|i| &points[starts[i]..starts.get(i + 1).map_or(points.len(), |&z| z)]).collect();
        let nest = Nest::of_lines(lines.iter().copied());
        let unsure = unsure(&lines, &points, &starts, &grid, step);
        Fence { points, grid, step, nest, unsure }
    }
    /// Скільки контурів охоплює замкнену лінію, не рахуючи її саму: парне — деталь, непарне — отвір.
    pub fn depth(&self, line: &[Pt]) -> usize {
        self.nest.depth_of(line)
    }
    /// Чи заважає щось променю між контуром (at) і кінцем входу (end). depth — скільки контурів має охоплювати відхід.
    fn blocks(&self, at: Pt, end: Pt, depth: usize) -> bool {
        let from = at + (end - at) * (NEAR / at.dist(end)).min(0.5);
        let crossed = |s: usize| meet(from, end, self.points[s], self.points[s + 1]);
        if middles(at, end, self.step).flat_map(|p| self.grid.around(p)).any(crossed) {
            return true;
        }
        // острів, що торкається стінки отвору, і деталь зі спільною стороною вхід не перетинає, а йде просто в сусіда
        self.nest.depth_at(end) != depth || self.unsure.iter().any(|b| b.contains(end, JOIN))
    }
}

/// Незамкнена лінія, що торкається інших, може разом з ними обмежувати деталь (спільний різ, сітка, розрив у контурі),
/// а порахувати таку деталь як контур не вдасться. Усередині габариту такої групи входів не робимо.
fn unsure(lines: &[&[Pt]], points: &[Pt], starts: &[usize], grid: &Grid, step: f64) -> Vec<Bounds> {
    fn root(group: &mut [usize], mut i: usize) -> usize {
        while group[i] != i {
            group[i] = group[group[i]];
            i = group[i];
        }
        i
    }
    let mut group: Vec<usize> = (0..lines.len()).collect();
    let open: Vec<bool> = lines.iter().map(|l| !is_closed(l)).collect();
    for (i, line) in lines.iter().enumerate().filter(|(i, _)| open[*i]) {
        for s in starts[i]..starts[i] + line.len().saturating_sub(1) {
            let (a, b) = (points[s], points[s + 1]);
            if !a.dist(b).is_finite() {
                continue;
            }
            for t in middles(a, b, step).flat_map(|p| grid.around(p)) {
                let j = starts.partition_point(|&z| z <= t) - 1;
                if j != i && meet(a, b, points[t], points[t + 1]) {
                    let (x, y) = (root(&mut group, i), root(&mut group, j));
                    group[x] = y;
                }
            }
        }
    }
    let mut boxes: Vec<Option<Bounds>> = vec![None; lines.len()];
    let mut loose = vec![false; lines.len()];
    for (i, line) in lines.iter().enumerate() {
        let r = root(&mut group, i);
        loose[r] |= open[i];
        let finite = line.iter().copied().filter(|p| p.x.is_finite() && p.y.is_finite());
        boxes[r] = Bounds::of(finite).map(|b| boxes[r].map_or(b, |old| old.union(b))).or(boxes[r]);
    }
    boxes.into_iter().zip(loose).filter_map(|(b, loose)| b.filter(|_| loose)).collect()
}

/// Контур після обробки.
#[derive(Clone, Debug, PartialEq)]
pub struct Led {
    /// Проходи замість одного контуру; перемички ділять його на кілька.
    pub strokes: Vec<Vec<Pt>>,
    /// Щось не вмістилося, і цю частину пропущено.
    pub tight: bool,
}

fn is_closed(line: &[Pt]) -> bool {
    line.len() > 1 && line[0].dist(line[line.len() - 1]) < JOIN
}

/// Чи є в ламаній три різні точки.
fn has_corners(line: &[Pt]) -> bool {
    let apart = |a: Pt, b: Pt| a.dist(b) >= JOIN;
    let a = line[0];
    line.iter().find(|&&b| apart(a, b)).is_some_and(|&b| line.iter().any(|&c| apart(a, c) && apart(b, c)))
}

/// Замкнений контур; місце на ньому — відстань від старту.
struct Ring {
    /// Вершини без повторів; після останньої — знову перша.
    points: Vec<Pt>,
    at: Vec<f64>,
    total: f64,
    /// 1 — відхід ліворуч від напрямку обходу, -1 — праворуч, 0 — невідомо.
    side: f64,
}

impl Ring {
    fn new(line: &[Pt], hole: bool) -> Ring {
        let mut points = line.to_vec();
        points.dedup();
        if points.len() > 1 && points.first() == points.last() {
            points.pop();
        }
        let (n, mut total, mut twice) = (points.len(), 0.0, 0.0);
        let mut at = Vec::with_capacity(n);
        for i in 0..n {
            let (a, b) = (points[i], points[(i + 1) % n]);
            at.push(total);
            total += a.dist(b);
            twice += cross(a - points[0], b - points[0]);
        }
        let inward = if twice > 0.0 { 1.0 } else { -1.0 };
        let side = if twice.abs() > FLAT * total * total { if hole { inward } else { -inward } } else { 0.0 };
        Ring { points, at, total, side }
    }
    fn point(&self, s: f64) -> Pt {
        let (s, n) = (s % self.total, self.points.len());
        let i = self.at.partition_point(|&a| a <= s).max(1) - 1;
        let (a, b) = (self.points[i], self.points[(i + 1) % n]);
        a + (b - a) * ((s - self.at[i]) / a.dist(b)).min(1.0)
    }
    /// Шматок контуру; to може бути далі за старт, тоді шматок переходить через нього.
    fn slice(&self, from: f64, to: f64) -> Vec<Pt> {
        let n = self.points.len();
        let first = self.at.partition_point(|&a| a <= from + ZERO);
        let middle = (first..).take_while(|i| self.at[i % n] + self.total * (i / n) as f64 <= to - ZERO).map(|i| self.points[i % n]);
        std::iter::once(self.point(from)).chain(middle).chain([self.point(to)]).collect()
    }
    /// Куди від контуру відхід: нормаль, а в куті — бісектриса нормалей.
    fn away(&self, s: f64) -> Option<Pt> {
        let (s, n, p) = (s % self.total, self.points.len(), self.point(s));
        // мікронний відрізок на стику двох ліній креслення напрямку не показує
        let to = |q: Pt| Some(p.dist(q)).filter(|&d| d >= JOIN).map(|d| (q - p) * (1.0 / d));
        let (next, prev) = (self.at.partition_point(|&a| a <= s), self.at.partition_point(|&a| a < s));
        let ahead = (0..n).find_map(|i| to(self.points[(next + i) % n]))?;
        let behind = (1..=n).find_map(|i| to(self.points[(prev + n - i) % n]))?;
        let along = ahead - behind;
        (self.side != 0.0 && along.len() > TURN).then(|| pt(-along.y, along.x) * (self.side / along.len()))
    }
}

/// Що відомо про контур, коли до нього додають вхід чи вихід.
struct Site<'a> {
    line: &'a [Pt],
    ring: Ring,
    hole: bool,
    /// Скільки контурів охоплює відхід цього контуру.
    depth: usize,
    fence: &'a Fence,
}

impl Site<'_> {
    /// Кінець входу чи виходу, що прилягає до контуру в s. None — не вміщається.
    fn branch(&self, s: f64, length: f64) -> Option<Pt> {
        let at = self.ring.point(s);
        let end = at + self.ring.away(s)? * length;
        // у контурі, що перетинає сам себе, знак площі про бік ще не каже
        (inside(self.line, end) == self.hole && !self.fence.blocks(at, end, self.depth)).then_some(end)
    }
    /// Додає до проходу вхід у from і вихід у to. false — щось не вмістилося.
    fn finish(&self, stroke: &mut Vec<Pt>, from: f64, to: f64, l: &Leads) -> bool {
        let wanted = |length: f64| length > 0.0 && length.is_finite();
        let entry = wanted(l.lead_in).then(|| self.branch(from, l.lead_in));
        let exit = wanted(l.lead_out).then(|| self.branch(to, l.lead_out));
        stroke.splice(0..0, entry.flatten());
        stroke.extend(exit.flatten());
        entry != Some(None) && exit != Some(None)
    }
}

/// Проходи між перемичками: звідки й докуди. None — перемички не вміщаються.
fn spans(total: f64, l: &Leads) -> Option<Vec<(f64, f64)>> {
    let pitch = total / l.tabs as f64;
    // коли різу менше, ніж перемичок, деталь уже не вирізано
    let fits = l.tab > 0.0 && l.tabs <= MAX_TABS && pitch - l.tab >= l.tab;
    let span = |k: u32| ((k as f64 + 0.5) * pitch + l.tab / 2.0, (k as f64 + 1.5) * pitch - l.tab / 2.0);
    fits.then(|| (0..l.tabs).map(span).collect())
}

/// hole — контур є отвором: відхід у нього всередині, а не зовні.
pub fn lead(line: &[Pt], hole: bool, l: &Leads, fence: &Fence) -> Led {
    let same = |tight: bool| Led { strokes: vec![line.to_vec()], tight };
    if l.is_off() || !is_closed(line) || !has_corners(line) {
        return same(false);
    }
    let site = Site { line, ring: Ring::new(line, hole), hole, depth: fence.depth(line) + usize::from(hole), fence };
    let total = site.ring.total;
    if !total.is_finite() {
        return same(true);
    }
    let tabs = if l.tabs > 0 { spans(total, l) } else { None };
    let mut tight = l.tabs > 0 && tabs.is_none();
    let strokes = if let Some(spans) = tabs {
        let cut = |(from, to): (f64, f64)| {
            let mut stroke = site.ring.slice(from, to);
            tight |= !site.finish(&mut stroke, from, to, l);
            stroke
        };
        spans.into_iter().map(cut).collect()
    } else {
        tight |= l.overlap >= total;
        let overlap = if l.overlap > 0.0 && l.overlap < total { l.overlap } else { 0.0 };
        let mut stroke = if overlap > 0.0 { site.ring.slice(0.0, total + overlap) } else { line.to_vec() };
        tight |= !site.finish(&mut stroke, 0.0, total + overlap, l);
        vec![stroke]
    };
    Led { strokes, tight }
}
