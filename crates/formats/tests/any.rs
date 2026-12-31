//! Усі формати через один вхід: кожен у кожен без зміни розміру.
use rizak_formats::{Format, Units, read_any};
use std::{fs, path::Path};

#[test]
fn every_format_converts_to_every_other() {
    let dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/dxf"));
    for name in ["all_R2018", "insert_array", "spline_closed", "arc_flipped", "polyline_heavy"] {
        let path = dir.join(format!("{name}.dxf"));
        let (doc, _) = read_any(&path, fs::read(&path).unwrap()).unwrap().into_mm(Units::Mm);
        let want = doc.bounds().unwrap();
        for first in Format::ALL {
            for second in Format::ALL {
                // через файл із чужим розширенням: формат має впізнатися за вмістом
                let a = first.write(&doc).unwrap().bytes;
                assert_eq!(Format::guess(&a), first, "{name}");
                let mid = read_any(Path::new("x.bin"), a).unwrap();
                assert_eq!(mid.units, Some(Units::Mm), "{name} {first:?}");
                let b = second.write(&mid.into_mm(Units::Mm).0).unwrap().bytes;
                let got = read_any(Path::new(&format!("x.{}", second.extensions()[0])), b).unwrap().into_mm(Units::Mm).0.bounds().unwrap();
                // PLT округлює до 0,025 мм і ставить креслення як є; SVG і DXF точні
                let slack = if first == Format::Plt || second == Format::Plt { 0.06 } else { 1e-4 };
                for (g, w) in [(got.width(), want.width()), (got.height(), want.height())] {
                    assert!((g - w).abs() <= slack, "{name}: {first:?} → {second:?}: {g} замість {w}");
                }
            }
        }
    }
}

#[test]
fn notes_tell_what_changed() {
    let path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/dxf/all_R2018.dxf"));
    let (mut doc, _) = read_any(path, fs::read(path).unwrap()).unwrap().into_mm(Units::Mm);
    assert!(Format::Dxf.write(&doc).unwrap().notes.is_empty());
    let used = doc.objects[0].layer;
    doc.layers[used].visible = false;
    let notes = Format::Plt.write(&doc).unwrap().notes;
    assert!(notes.len() == 2 && notes[0].contains("Сховані") && notes[1].contains("0,01 мм"), "{notes:?}");
    assert_eq!(Format::from_path(Path::new("Креслення.HPGL")), Some(Format::Plt));
    assert_eq!(Format::from_path(Path::new("a.cdr")), None);
}
