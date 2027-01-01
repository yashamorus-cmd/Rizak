//! Запис .rd: завдання ядра → байти для флешки.
//!
//! Порядок команд і ті з них, чийого змісту ніхто не описав, — як у square_tri_test_rdworks.rd (RDWorks, 2017).
//! Сумнівне — відмова: здогад тут коштує зіпсованого матеріалу.
use crate::codec::*;
use crate::read::{Command, MAX_FILE, Step};
use rizak_core::{LaserMode, Pt, Task, tf, tr};

/// Номер шару — 7 біт.
const MAX_LAYERS: usize = 128;
/// Найдовший відносний рух уздовж осі, мкм.
const MAX_STEP: i64 = 8191;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub magic: u8,
    /// Креслення має X праворуч і Y вгору. Типове «у файлі Y вниз» — припущення: зразок симетричний, і куди
    /// насправді їде голова, покаже лише проба на верстаті з літерою «F».
    pub flip_x: bool,
    pub flip_y: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { magic: DEFAULT_MAGIC, flip_x: false, flip_y: true }
    }
}

type Um = (i64, i64);

/// Етап у числах файла.
struct Block {
    speed: i64,
    min: u16,
    max: u16,
    air: bool,
    passes: u32,
    bgr: i64,
    strokes: Vec<Vec<Um>>,
    corners: (Um, Um),
}

/// Файл .rd. colors — колір кожного етапу. Етап стає окремим шаром файла.
pub fn write(task: &Task, colors: &[[u8; 3]], o: &Options) -> Result<Vec<u8>, String> {
    if task.stages.is_empty() {
        return Err(tr("Немає чого записувати").into());
    }
    if task.stages.len() > MAX_LAYERS {
        return Err(tf!("Етапів {}, а у файл .rd вміщується {}", task.stages.len(), MAX_LAYERS));
    }
    if colors.len() != task.stages.len() {
        return Err(tf!("Кольорів {}, а етапів {}", colors.len(), task.stages.len()));
    }
    let place = |p: &Pt| -> Result<Um, String> {
        let axis = |v: f64, from: f64, flip: bool| um_from_mm(if flip { from - v } else { v - from });
        Ok((axis(p.x, task.origin.x, o.flip_x)?, axis(p.y, task.origin.y, o.flip_y)?))
    };
    let mut blocks = vec![];
    for (i, (stage, color)) in task.stages.iter().zip(colors).enumerate() {
        let strokes = stage.strokes.iter().map(|s| s.iter().map(place).collect()).collect::<Result<_, _>>()?;
        blocks.push(block(stage.mode, *color, strokes).map_err(|e| tf!("Етап {}: {}", i + 1, e))?);
    }
    let (min, max) = corners(blocks.iter().flat_map(|b| [b.corners.0, b.corners.1])).ok_or(tr("Немає чого записувати"))?;
    // у всіх зразках робота починається з (0; 0) файла; як записати іншу точку старту — невідомо
    if min != (0, 0) {
        let (x, y) = (if o.flip_x { tr("праворуч") } else { tr("ліворуч") }, if o.flip_y { tr("угорі") } else { tr("унизу") });
        return Err(tf!("Поки що старт — лише «{} {}»", x, y));
    }
    let mut out = vec![];
    header(&mut out, &blocks, max)?;
    let burn = blocks.iter().enumerate().try_fold(0, |sum, (i, b)| Ok::<_, String>(sum + body(&mut out, i as u8, b).map_err(|e| tf!("Етап {}: {}", i + 1, e))?))?;
    // DA 01 06 20: |dx| + |dy| усього різу в мм, дріб відкинуто. Правило не описане ніде, але сходиться на трьох зразках
    let mm = encode_i35(burn / 1000)?;
    let total = [&[0xDA, 0x01, 0x06, 0x20][..], &mm, &mm].concat();
    put(&mut out, &[Command::Raw(&[0xEB]), Command::Raw(&[0xE7, 0x00]), Command::Raw(&total), Command::End])?;
    out.iter_mut().for_each(|b| *b = scramble(*b, o.magic));
    Ok(out)
}

fn block(mode: Option<LaserMode>, color: [u8; 3], strokes: Vec<Vec<Um>>) -> Result<Block, String> {
    let m = mode.ok_or(tr("не вписано режим"))?;
    let air = m.air.ok_or(tr("вкажіть обдув"))?;
    let (min, max) = (power_from_percent(m.min_power)?, power_from_percent(m.power)?);
    if min > max {
        return Err(tr("мінімальна потужність більша за максимальну").into());
    }
    if m.passes == 0 {
        return Err(tr("проходи — щонайменше один").into());
    }
    // ламана, що вся зійшлася в один мікрометр, лишила б порожній перехід
    let strokes: Vec<Vec<Um>> = strokes.into_iter().filter(|s| s.windows(2).any(|w| w[0] != w[1])).collect();
    let corners = corners(strokes.iter().flatten().copied()).ok_or(tr("немає чого різати"))?;
    let [r, g, b] = color.map(i64::from);
    Ok(Block { speed: speed_from_mm(m.speed)?, min, max, air, passes: m.passes, bgr: b << 16 | g << 8 | r, strokes, corners })
}

fn corners(points: impl Iterator<Item = Um>) -> Option<(Um, Um)> {
    points.map(|p| (p, p)).reduce(|(a, b), (c, d)| ((a.0.min(c.0), a.1.min(c.1)), (b.0.max(d.0), b.1.max(d.1))))
}

fn put(out: &mut Vec<u8>, commands: &[Command]) -> Result<(), String> {
    commands.iter().try_for_each(|c| c.encode(out))
}

/// Мін. і макс. усіх чотирьох лазерів у порядку файла. У верстата з однією трубкою працює перший; решті даємо те саме:
/// числа зі зразка чужі (там до 76 %), а як контролер сприйме нуль — невідомо.
fn powers(b: &Block) -> impl Iterator<Item = (usize, bool, u16)> {
    let (min, max) = (b.min, b.max);
    (0..4).flat_map(move |laser| [(laser, false, min), (laser, true, max)])
}

fn header(out: &mut Vec<u8>, blocks: &[Block], max: Um) -> Result<(), String> {
    const ZEROS: [u8; 10] = [0; 10];
    let corner = |code, (x, y): Um| Command::Corner { code, x, y };
    let zeros = |code: [u8; 2]| [&code[..], &ZEROS].concat();
    // одна деталь без повторень; знаки кроку — як у square_tri, у двох інших зразках мінус при ширині, а не при висоті
    let array = |code| Command::Array { code, columns: 1, rows: 1, x: max.0, y: -max.1 };
    put(
        out,
        &[
            Command::Origin(0x12),
            Command::Raw(&[0xF0]),
            Command::Raw(&[0xF1, 0x02, 0]),
            Command::Raw(&[0xD8, 0x00]),
            Command::Raw(&zeros([0xE7, 0x06])),
            corner([0xE7, 0x03], (0, 0)),
            corner([0xE7, 0x07], max),
            corner([0xE7, 0x50], (0, 0)),
            corner([0xE7, 0x51], max),
            Command::Raw(&[0xE7, 0x04, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
            Command::Raw(&[0xE7, 0x05, 0]),
        ],
    )?;
    for (layer, b) in (0u8..).zip(blocks) {
        put(out, &[Command::LayerSpeed { layer, um_s: b.speed }])?;
        for (laser, max, raw) in powers(b) {
            put(out, &[Command::LayerPower { layer, laser, max, raw }])?;
        }
        let edge = |code, (x, y): Um| Command::LayerCorner { code, layer, x, y };
        let (min, max) = b.corners;
        put(out, &[Command::LayerColor { layer, bgr: b.bgr }, Command::LayerMode { layer, mode: 0 }, edge(0x52, min), edge(0x53, max), edge(0x61, min), edge(0x62, max)])?;
    }
    put(
        out,
        &[
            Command::LastLayer((blocks.len() - 1) as u8),
            Command::Raw(&[0xE7, 0x54, 0, 0, 0, 0, 0, 0]),
            Command::Raw(&[0xE7, 0x54, 1, 0, 0, 0, 0, 0]),
            Command::Raw(&[0xE7, 0x55, 0, 0, 0, 0, 0, 0]),
            Command::Raw(&[0xE7, 0x55, 1, 0, 0, 0, 0, 0]),
            Command::Raw(&zeros([0xF1, 0x03])),
            Command::Raw(&[0xF1, 0x00, 0]),
            Command::Raw(&[0xF1, 0x01, 0]),
            Command::Raw(&[0xF2, 0x00, 0]),
            Command::Raw(&[0xF2, 0x01, 0]),
            // за MeerK40t — «назва елемента»; в усіх зразках та сама
            Command::Raw(&[0xF2, 0x02, 0x05, 0x2A, 0x39, 0x1C, 0x41, 0x04, 0x6A, 0x15, 0x08, 0x20]),
            corner([0xF2, 0x03], (0, 0)),
            corner([0xF2, 0x04], max),
            Command::Raw(&zeros([0xF2, 0x06])),
            Command::Raw(&[0xF2, 0x07, 0]),
            array([0xF2, 0x05]),
            Command::Raw(&[0xEA, 0]),
            Command::Raw(&[0xE7, 0x60, 0]),
            corner([0xE7, 0x13], (0, 0)),
            corner([0xE7, 0x17], max),
            Command::Raw(&zeros([0xE7, 0x23])),
            Command::Raw(&[0xE7, 0x24, 0]),
            array([0xE7, 0x08]),
        ],
    )
}

/// Тіло шару. Повертає |dx| + |dy| різу, мкм.
fn body(out: &mut Vec<u8>, layer: u8, b: &Block) -> Result<i64, String> {
    put(
        out,
        &[
            Command::Flag(0x00),
            Command::BeginLayer(layer),
            Command::Flag(0x30),
            Command::Flag(0x10),
            // 12 (вимкнено) відоме лише з MeerK40t, у зразках обдув завжди ввімкнено
            Command::Flag(if b.air { 0x13 } else { 0x12 }),
            Command::Speed(b.speed),
            Command::Delay { off: false, us: 0 },
            Command::Delay { off: true, us: 0 },
            Command::Raw(&[0xC6, 0x50, 0x3F, 0x7F]),
            Command::Raw(&[0xC6, 0x51, 0x3F, 0x7F]),
            Command::Raw(&[0xC6, 0x55, 0x3F, 0x7F]),
            Command::Raw(&[0xC6, 0x56, 0x3F, 0x7F]),
        ],
    )?;
    for (laser, max, raw) in powers(b) {
        put(out, &[Command::Power { laser, max, raw }])?;
    }
    put(out, &[Command::Raw(&[0xCA, 0x03, 0x0F]), Command::Raw(&[0xCA, 0x10, 0x00])])?;
    const TOO_LONG: &str = "файл завеликий для верстата: розділіть креслення або зменште кількість проходів";
    // найкоротший різ — 3 байти: явно завелике відкидаємо, не заповнюючи пам'ять
    if b.strokes.len().saturating_mul(b.passes as usize).saturating_mul(3) > MAX_FILE {
        return Err(tr(TOO_LONG).into());
    }
    let mut burn = 0;
    // як RDWorks записує кілька проходів, зразками не підтверджено; повторені рухи зрозумілі будь-якому контролеру
    for _ in 0..b.passes {
        // прохід починається з абсолютного руху, щоб не залежати від того, де голова зупинилася
        let mut at = None;
        for stroke in &b.strokes {
            for (i, &p) in stroke.iter().enumerate() {
                let cut = i > 0;
                let Some(step) = step(at, p, cut) else { continue };
                put(out, &[Command::Motion { cut, step }])?;
                if let Some((x, y)) = at.filter(|_| cut) {
                    burn += (p.0 - x).abs() + (p.1 - y).abs();
                }
                at = Some(p);
            }
            if out.len() > MAX_FILE {
                return Err(tr(TOO_LONG).into());
            }
        }
    }
    Ok(burn)
}

/// Рух до точки, як його пише RDWorks: короткий — відносний, довгий — абсолютний. None — уже там.
/// Точки округлено до мкм заздалегідь, тож похибка відносних рухів не накопичується.
fn step(at: Option<Um>, (x, y): Um, cut: bool) -> Option<Step> {
    let Some((from_x, from_y)) = at else { return Some(Step::To { x, y }) };
    let (dx, dy) = (x - from_x, y - from_y);
    if (dx, dy) == (0, 0) {
        return None;
    }
    if dx.abs().max(dy.abs()) > MAX_STEP {
        return Some(Step::To { x, y });
    }
    Some(match (dx as i32, dy as i32) {
        // холості 8A і 8B у зразках не трапляються, тому для переходів — лише повна форма
        (dx, 0) if cut => Step::ByX(dx),
        (0, dy) if cut => Step::ByY(dy),
        (dx, dy) => Step::By { dx, dy },
    })
}
