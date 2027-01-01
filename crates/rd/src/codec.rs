//! Байти й числа .rd: перемішування, 7-бітові числа, відсотки, швидкість, міліметри.
//!
//! Старший біт байта позначає початок команди, тому в даних лише 7 біт на байт, старші — спершу.
//! Значення поза діапазоном — помилка: обрізане число стало б іншим рухом чи іншою потужністю.
use rizak_core::tf;

/// Ключ перемішування більшості контролерів (644X тощо). В інших він інший: за MeerK40t 0x11 у 634XG,
/// зразком не підтверджено.
pub const DEFAULT_MAGIC: u8 = 0x88;
/// Ключ RDC634XG за MeerK40t (rdjob.py: «0x11 for the 634XG»); зразком не підтверджено.
pub const MAGIC_634XG: u8 = 0x11;
/// 100 % потужності.
pub const POWER_MAX: u16 = 0x3FFF;

const I35_END: i64 = 1 << 34;
const I14_END: i32 = 1 << 13;
const UM: f64 = 1000.0;

/// Перший і останній біти міняються місцями; решта на місці.
const fn swap_ends(b: u8) -> u8 {
    b & 0x7E | b >> 7 | b << 7
}

pub const fn scramble(b: u8, magic: u8) -> u8 {
    (swap_ends(b) ^ magic).wrapping_add(1)
}

pub const fn unscramble(b: u8, magic: u8) -> u8 {
    swap_ends(b.wrapping_sub(1) ^ magic)
}

/// Єдиний ключ, з яким байт `raw` означає `plain`.
pub(crate) const fn magic_for(raw: u8, plain: u8) -> u8 {
    raw.wrapping_sub(1) ^ swap_ends(plain)
}

fn join(bytes: &[u8]) -> i64 {
    bytes.iter().fold(0, |v, b| v << 7 | i64::from(b & 0x7F))
}

/// 14 біт без знака. Старший біт кожного байта не враховується: у даних команди він завжди 0.
pub fn decode_u14(b: [u8; 2]) -> u16 {
    join(&b) as u16
}

pub fn decode_i14(b: [u8; 2]) -> i32 {
    let v = i32::from(decode_u14(b));
    if v >= I14_END { v - 2 * I14_END } else { v }
}

pub fn decode_i35(b: [u8; 5]) -> i64 {
    let v = join(&b);
    if v >= I35_END { v - 2 * I35_END } else { v }
}

pub fn encode_u14(v: u16) -> Result<[u8; 2], String> {
    if v > POWER_MAX {
        return Err(tf!("Число {} не вміщується у 14 біт", v));
    }
    Ok([(v >> 7) as u8, (v & 0x7F) as u8])
}

pub fn encode_i14(v: i32) -> Result<[u8; 2], String> {
    if !(-I14_END..I14_END).contains(&v) {
        return Err(tf!("Відносний рух {} мкм задовгий: межа ±8,191 мм", v));
    }
    encode_u14((v & 0x3FFF) as u16)
}

pub fn encode_i35(v: i64) -> Result<[u8; 5], String> {
    if !(-I35_END..I35_END).contains(&v) {
        return Err(tf!("Число {} не вміщується у 35 біт", v));
    }
    Ok([28, 21, 14, 7, 0].map(|shift| (v >> shift & 0x7F) as u8))
}

/// Дріб відкидається, як у RDWorks: 1 % — 163, а не 164.
pub fn power_from_percent(percent: f64) -> Result<u16, String> {
    if !(0.0..=100.0).contains(&percent) {
        return Err(tf!("Потужність {} %: потрібно від 0 до 100", percent));
    }
    Ok((percent * f64::from(POWER_MAX) / 100.0) as u16)
}

pub fn power_to_percent(raw: u16) -> f64 {
    f64::from(raw) * 100.0 / f64::from(POWER_MAX)
}

/// Швидкість у мкм/с.
pub fn speed_from_mm(mm_s: f64) -> Result<i64, String> {
    match um_from_mm(mm_s) {
        Ok(v) if v > 0 => Ok(v),
        _ => Err(tf!("Швидкість {} мм/с не підходить: потрібне число, більше за нуль", mm_s)),
    }
}

pub fn um_from_mm(mm: f64) -> Result<i64, String> {
    let um = (mm * UM).round();
    if um.is_nan() || um.abs() >= I35_END as f64 {
        return Err(tf!("Координата {} мм поза межами файла .rd", mm));
    }
    Ok(um as i64)
}

/// Те саме для координат і швидкостей: мкм → мм.
pub fn mm_from_um(um: i64) -> f64 {
    um as f64 / UM
}
