//! Один вхід для всіх форматів: інтерфейсу не треба знати, як кожен читається.
use crate::{Import, Item, Level, dxf_layer_renames, looks_like_pdf, read_dxf, read_pdf, read_plt, read_svg, units::decimal, write_dxf, write_plt, write_svg_report};
use rizak_core::{Document, Shape, tf, tr};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Dxf,
    Svg,
    Plt,
    /// Лише читається.
    Pdf,
}

/// Записаний файл і те, що в ньому вийшло не так, як у документі. Показати людині.
#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    pub bytes: Vec<u8>,
    pub notes: Vec<String>,
}

/// Точність ламаних у PLT, мм.
const PLT_TOL: f64 = 0.01;

impl Format {
    /// Усі, які читаємо.
    pub const ALL: [Format; 4] = [Format::Dxf, Format::Svg, Format::Plt, Format::Pdf];
    /// Ті, у які ще й записуємо.
    pub const WRITE: [Format; 3] = [Format::Dxf, Format::Svg, Format::Plt];

    pub fn name(self) -> &'static str {
        match self {
            Format::Dxf => "DXF",
            Format::Svg => "SVG",
            Format::Plt => "PLT (HPGL)",
            Format::Pdf => "PDF",
        }
    }
    /// Розширення файлів; перше — те, з яким зберігаємо.
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Format::Dxf => &["dxf"],
            Format::Svg => &["svg"],
            Format::Plt => &["plt", "hpgl", "hpg"],
            // Illustrator зазвичай зберігає .ai як PDF
            Format::Pdf => &["pdf", "ai"],
        }
    }
    pub fn from_path(path: &Path) -> Option<Format> {
        let ext = path.extension()?.to_str()?.to_lowercase();
        Format::ALL.into_iter().find(|f| f.extensions().contains(&ext.as_str()))
    }
    /// Формат, у який можна записати файл із такою назвою.
    pub fn for_writing(path: &Path) -> Option<Format> {
        Format::from_path(path).filter(|f| Format::WRITE.contains(f))
    }
    /// За розширенням, а якщо воно незнайоме — за вмістом.
    pub fn of(path: &Path, bytes: &[u8]) -> Format {
        Format::from_path(path).unwrap_or_else(|| Format::guess(bytes))
    }
    /// За вмістом — для файлів без розширення чи з чужим.
    pub fn guess(bytes: &[u8]) -> Format {
        if looks_like_pdf(bytes) {
            return Format::Pdf;
        }
        let head = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]).to_lowercase();
        if head.contains("<svg") || head.trim_start().starts_with("<?xml") {
            Format::Svg
        } else if head.contains("section") || head.starts_with("autocad binary dxf") {
            Format::Dxf
        } else {
            Format::Plt
        }
    }

    pub fn read(self, bytes: Vec<u8>) -> Result<Import, String> {
        match self {
            Format::Dxf => read_dxf(bytes),
            Format::Svg => read_svg(bytes),
            Format::Plt => read_plt(bytes),
            Format::Pdf => read_pdf(bytes),
        }
    }

    pub fn write(self, doc: &Document) -> Result<Written, String> {
        match self {
            Format::Dxf => {
                let notes = dxf_layer_renames(doc).into_iter().map(|(a, b)| tf!("Шар «{}» у файлі називається «{}»", a, b)).collect();
                Ok(Written { bytes: write_dxf(doc)?, notes })
            }
            Format::Svg => {
                let (bytes, report) = write_svg_report(doc)?;
                let line = |i: &Item| if i.layer.is_empty() { format!("{}: {}", i.text, i.count) } else { tf!("{} — шар «{}»: {}", i.text, i.layer, i.count) };
                let notes = report.items.iter().filter(|i| i.level != Level::Note).map(line).collect();
                Ok(Written { bytes, notes })
            }
            Format::Plt => {
                let shown = |o: &&rizak_core::Object| doc.layers.get(o.layer).is_some_and(|l| l.visible);
                let hidden = doc.objects.iter().filter(|o| !shown(o)).count();
                let straight = |s: &Shape| matches!(s, Shape::Line { .. }) || matches!(s, Shape::Path { v, .. } if v.iter().all(|v| v.bulge == 0.0));
                let curved = doc.objects.iter().filter(shown).filter(|o| !straight(&o.shape)).count();
                let mut notes = vec![];
                if hidden > 0 {
                    notes.push(tf!("Сховані шари не записано, щоб плотер їх не вирізав: {}", hidden));
                }
                if curved > 0 {
                    notes.push(tf!("Дуги й криві записано короткими відрізками з точністю {} мм: {}", decimal(PLT_TOL.to_string()), curved));
                }
                Ok(Written { bytes: write_plt(doc, PLT_TOL)?, notes })
            }
            Format::Pdf => Err(tr("У PDF Rizak не записує. Збережіть як DXF.").into()),
        }
    }
}

/// Читає файл будь-якого формату; з PDF — першу сторінку.
pub fn read_any(path: &Path, bytes: Vec<u8>) -> Result<Import, String> {
    Format::of(path, &bytes).read(bytes)
}
