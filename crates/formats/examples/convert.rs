//! Перетворення між форматами: cargo run -p rizak-formats --example convert -- вхід.dxf вихід.plt
use rizak_formats::{Format, Units, read_any, save_atomic};
use std::path::Path;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [from, to] = &args[..] else { return Err("Потрібно два шляхи: звідки й куди.".into()) };
    let import = read_any(Path::new(from), std::fs::read(from).map_err(|e| format!("{from}: {e}"))?)?;
    if let Some(why) = import.doubt() {
        eprintln!("Увага: {why}");
    }
    let units = import.units.unwrap_or(Units::Mm);
    let (doc, report) = import.into_mm(units);
    report.items.iter().for_each(|i| eprintln!("{:?}: {} [{}] × {}", i.level, i.text, i.layer, i.count));
    let format = Format::from_path(Path::new(to)).ok_or("Невідомий формат для запису: потрібне розширення dxf, svg або plt.")?;
    let written = format.write(&doc)?;
    written.notes.iter().for_each(|n| eprintln!("Запис: {n}"));
    save_atomic(Path::new(to), &written.bytes)
}
