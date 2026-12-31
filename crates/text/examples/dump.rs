//! Для незалежної звірки (tools/check_text.py): dump ШРИФТ НОМЕР КЕГЛЬ ТЕКСТ [МІЖРЯДКОВИЙ] → контури кривими Безьє, JSON.
//! Замість шрифту — «-»: список шрифтів системи.
use rizak_core::Shape;
use rizak_text::{Font, FontInfo, TextOptions, system_fonts, text_to_shapes};

fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.first().is_some_and(|a| a == "-") {
        for f in system_fonts() {
            println!("{}\t{}\t{}\t{}\t{}\t{}\t{}", f.family, f.style, f.bold, f.italic, f.ukrainian, f.index, f.path.display());
        }
        return Ok(());
    }
    let [path, index, size, text, rest @ ..] = &a[..] else { return Err("dump ШРИФТ НОМЕР КЕГЛЬ ТЕКСТ [МІЖРЯДКОВИЙ]".into()) };
    let number = |s: &String| s.parse::<f64>().map_err(|e| e.to_string());
    let info = FontInfo { family: String::new(), style: String::new(), bold: false, italic: false, ukrainian: false, path: path.into(), index: number(index)? as u32 };
    let font = Font::load(&info)?;
    let o = TextOptions { size: number(size)?, line_spacing: rest.first().map_or(Ok(1.2), number)?, ..Default::default() };
    let t = text_to_shapes(&font, text, &o)?;
    let shapes: Vec<_> = t
        .shapes
        .iter()
        .map(|s| match s {
            Shape::Spline(s) => (s.degree(), s.ctrl().iter().map(|p| [p.x, p.y]).collect::<Vec<_>>()),
            s => (1, s.flatten(1.0).iter().map(|p| [p.x, p.y]).collect()),
        })
        .collect();
    let shapes: Vec<_> = shapes.iter().map(|(d, p)| format!("[{d},{p:?}]")).collect();
    let bounds = t.bounds.map_or(vec![], |b| vec![b.min.x, b.min.y, b.max.x, b.max.y]);
    let missing: Vec<_> = t.missing.iter().map(|c| *c as u32).collect();
    println!("{{\"lines\":{:?},\"bounds\":{bounds:?},\"missing\":{missing:?},\"shapes\":[{}]}}", t.lines, shapes.join(","));
    Ok(())
}
