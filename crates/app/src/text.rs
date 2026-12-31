//! Слова й числа для людини.
use rizak_core::{Kind, Shape};
use std::path::Path;

/// Число для людини: до тисячних, без зайвих нулів, з комою.
pub fn num(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.replace('.', ",") }
}

/// Відсотки: одного знака після коми досить.
pub fn percent(v: f64) -> String {
    num((v * 10.0).round() / 10.0)
}

/// Число з поля вводу: і крапка, і кома.
pub fn parse_num(s: &str) -> Option<f64> {
    s.replace(',', ".").replace("мм", "").trim().parse().ok().filter(|v: &f64| v.is_finite())
}

/// «1 отвір», «3 отвори», «5 отворів».
pub fn count(n: usize, [one, few, many]: [&str; 3]) -> String {
    let word = match (n % 10, n % 100) {
        (_, 11..=14) => many,
        (1, _) => one,
        (2..=4, _) => few,
        _ => many,
    };
    format!("{n} {word}")
}

pub const OBJECTS: [&str; 3] = ["об'єкт", "об'єкти", "об'єктів"];

pub const PARTS: [&str; 3] = ["деталь", "деталі", "деталей"];

pub fn size(w: f64, h: f64) -> String {
    format!("{} × {} мм", num(w), num(h))
}

pub fn file_name(p: &Path) -> String {
    p.file_name().unwrap_or(p.as_os_str()).to_string_lossy().into_owned()
}

pub fn describe(s: &Shape) -> String {
    match s {
        Shape::Line { .. } => "Відрізок".into(),
        Shape::Arc { r, .. } => format!("Дуга R {}", num(*r)),
        Shape::Circle { r, .. } => format!("Коло Ø {}", num(r * 2.0)),
        Shape::Ellipse { .. } => "Еліпс".into(),
        Shape::Path { closed: true, .. } => "Замкнена ламана".into(),
        Shape::Path { .. } => "Незамкнена ламана".into(),
        Shape::Spline(_) => "Крива".into(),
    }
}

/// Назва й пояснення; порядок — від того, що можна виправити.
pub const PROBLEMS: [(&str, &str); 5] = [
    ("Розриви", "Кінці майже сходяться. Виправлення з'єднає їх."),
    ("Повтори", "Верстат пройде двічі. Виправлення прибере зайве."),
    ("Крихти", "Майже нульова довжина. Виправлення прибере їх."),
    ("Накладання", "Верстат пройде там двічі. Виправте вручну."),
    ("Незамкнені контури", "Для гравіювання нормально, для вирізання замкніть вручну."),
];

/// Номер у PROBLEMS.
pub fn problem_group(k: &Kind) -> usize {
    match k {
        Kind::Gap { .. } => 0,
        Kind::Duplicate => 1,
        Kind::Tiny => 2,
        Kind::Overlap { .. } => 3,
        Kind::Open => 4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_for_people() {
        assert_eq!([num(10.0), num(0.1234), num(-0.0001), num(1200.5), num(100.0)], ["10", "0,123", "0", "1200,5", "100"]);
        assert_eq!([parse_num("0,1"), parse_num(" 0.25 мм"), parse_num("inf")], [Some(0.1), Some(0.25), None]);
    }

    #[test]
    fn counted_words() {
        let words = [1, 3, 5, 11, 21, 112, 122, 0].map(|n| count(n, ["отвір", "отвори", "отворів"]));
        assert_eq!(words, ["1 отвір", "3 отвори", "5 отворів", "11 отворів", "21 отвір", "112 отворів", "122 отвори", "0 отворів"]);
    }
}
