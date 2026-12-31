//! Коротко про файл: cargo run --release -p rizak-formats --example info -- файл.dxf
fn main() {
    for path in std::env::args().skip(1) {
        let t = std::time::Instant::now();
        match std::fs::read(&path).map_err(|e| e.to_string()).and_then(rizak_formats::read_dxf) {
            Ok(i) => {
                println!("{path}: {} з {} об'єктів за {:.2?}, одиниці {:?}, габарит {:?}", i.report.imported, i.report.seen, t.elapsed(), i.units, i.doc.bounds());
                let (t, used) = (std::time::Instant::now(), vec![true; i.doc.layers.len()]);
                let (found, parts) = (rizak_core::check(&i.doc, 0.1), rizak_core::split_parts(&i.doc, &used));
                println!("  проблем {}, деталей {}, поза деталями {} — за {:.2?}", found.len(), parts.parts.len(), parts.loose.len(), t.elapsed());
                found.iter().take(8).for_each(|p| println!("  {:?} біля {:.3}; {:.3}, об'єкти {:?}", p.kind, p.at.x, p.at.y, p.objects));
                i.report.items.iter().for_each(|i| println!("  {:?}: {} [{}] × {}", i.level, i.text, i.layer, i.count));
            }
            Err(e) => println!("{path}: {e}"),
        }
    }
}
