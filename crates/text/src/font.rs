use crate::glyph;
use rizak_core::{lang, set_lang, tf, tr};
use rustybuzz::Face;
use rustybuzz::ttf_parser::name_id::{SUBFAMILY, TYPOGRAPHIC_SUBFAMILY};
use rustybuzz::ttf_parser::{self, Language};
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

/// Найбільші справжні шрифти (китайські колекції) — близько 100 МБ.
const MAX_FILE: u64 = 256 << 20;
/// Найдовший дозволений текст набирається за частки секунди; довше працює лише шрифт-пастка.
const LIMIT: Duration = Duration::from_secs(5);
const BROKEN: &str = "Шрифт зіпсований: прочитати його літери не вдалося";
const HUNG: &str = "Шрифт обробляється задовго: схоже, він зіпсований. Виберіть інший";

/// Накреслення, знайдене в системі.
#[derive(Clone, Debug, PartialEq)]
pub struct FontInfo {
    pub family: String,
    /// Як назвав автор шрифту: «Book», «Condensed Bold Oblique».
    pub style: String,
    pub bold: bool,
    pub italic: bool,
    /// Є всі українські літери, зокрема і, ї, є, ґ.
    pub ukrainian: bool,
    pub path: PathBuf,
    /// Номер шрифту у файлі-колекції (TTC); у звичайних — 0.
    pub index: u32,
}

/// Чи є в шрифті контури; растрові (кольорові емодзі) вирізати неможливо.
fn has_outlines(face: &ttf_parser::Face) -> bool {
    let t = face.tables();
    t.glyf.is_some() || t.cff.is_some() || t.cff2.is_some()
}

fn style_name(face: &ttf_parser::Face) -> Option<String> {
    let find = |id| {
        let names = || face.names().into_iter().filter(move |n| n.name_id == id);
        names().find(|n| n.language() == Language::English_UnitedStates).and_then(|n| n.to_string()).or_else(|| names().find_map(|n| n.to_string()))
    };
    find(TYPOGRAPHIC_SUBFAMILY).or_else(|| find(SUBFAMILY))
}

/// Усі контурні шрифти системи за абеткою. Перший виклик читає сотні файлів — до секунди, тож результат варто запам'ятати.
pub fn system_fonts() -> Vec<FontInfo> {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    // назви — з чужих файлів: без керівних символів і не довші за розумне
    let tidy = |s: &str| s.chars().filter(|c| !c.is_control()).take(200).collect::<String>().trim().to_owned();
    let mut out: Vec<FontInfo> = db
        .faces()
        .filter_map(|f| {
            let fontdb::Source::File(path) = &f.source else { return None };
            let (style, ukrainian) = db.with_face_data(f.id, |data, index| {
                let face = ttf_parser::Face::parse(data, index).ok().filter(has_outlines)?;
                let ukrainian = "абвгґдеєжзиіїйклмнопрстуфхцчшщьюяАБВГҐДЕЄЖЗИІЇЙКЛМНОПРСТУФХЦЧШЩЬЮЯ".chars().all(|c| face.glyph_index(c).is_some());
                Some((style_name(&face).unwrap_or_default(), ukrainian))
            })??;
            let (bold, italic) = (f.weight.0 >= 600, f.style != fontdb::Style::Normal);
            let plain = ["Regular", "Italic", "Bold", "Bold Italic"][usize::from(bold) * 2 + usize::from(italic)];
            let style = Some(tidy(&style)).filter(|s| !s.is_empty()).unwrap_or_else(|| plain.to_owned());
            Some(FontInfo { family: tidy(&f.families.first()?.0), style, bold, italic, ukrainian, path: path.clone(), index: f.index })
        })
        .collect();
    out.sort_by_cached_key(|f| (f.family.to_lowercase(), f.bold, f.italic, f.style.clone(), f.path.clone(), f.index));
    out
}

/// Шрифт у пам'яті. Копія дешева: дані спільні.
#[derive(Clone)]
pub struct Font(Arc<Inner>);

struct Inner {
    data: Vec<u8>,
    index: u32,
    /// Обробка не вклалася в час: зупинитися й більше цей шрифт не чіпати.
    hung: AtomicBool,
}

impl Font {
    /// Вміст файла TTF, OTF або TTC; index — номер шрифту в колекції, для звичайних файлів 0.
    pub fn from_bytes(data: Vec<u8>, index: u32) -> Result<Font, String> {
        if data.len() as u64 > MAX_FILE {
            return Err(tf!("Файл шрифту завеликий: понад {} МБ", MAX_FILE >> 20));
        }
        let font = Font(Arc::new(Inner { data, index, hung: AtomicBool::new(false) }));
        font.guarded(|face, _| {
            if has_outlines(face) {
                Ok(())
            } else {
                Err(tr("У шрифті немає контурів: він растровий, вирізати його неможливо").into())
            }
        })?;
        Ok(font)
    }

    pub fn load(info: &FontInfo) -> Result<Font, String> {
        let failed = |e: std::io::Error| tf!("Не вдалося прочитати шрифт {}: {}", info.path.display(), e);
        // іменований канал замість файла завис би вже на відкритті
        if !std::fs::metadata(&info.path).map_err(failed)?.is_file() {
            return Err(tf!("{} — не файл шрифту", info.path.display()));
        }
        let mut data = vec![];
        File::open(&info.path).map_err(failed)?.take(MAX_FILE + 1).read_to_end(&mut data).map_err(failed)?;
        Font::from_bytes(data, info.index)
    }

    /// Кегль (TextOptions::size), за якого велика літера «Н» матиме висоту рівно mm.
    pub fn size_for_cap_height(&self, mm: f64) -> Result<f64, String> {
        if !(mm > 0.0 && mm.is_finite()) {
            return Err(tr("Висота літери має бути більшою за нуль").into());
        }
        let ratio = self.guarded(|face, stop| {
            let drawn = ['H', 'Н'].iter().find_map(|&c| Some(glyph::outline(face, face.glyph_index(c)?, stop)?.bounds?.max.y));
            let height = drawn.or(face.capital_height().map(f64::from)).filter(|h| *h > 0.0);
            height.map(|h| h / f64::from(face.units_per_em())).ok_or_else(|| tr("У шрифті немає великих літер: задайте розмір кегля").to_owned())
        })?;
        Ok(mm / ratio)
    }

    /// Уся робота з чужими даними — в окремому потоці: паніка в розборі стає помилкою, а зависання не тримає програму.
    /// Потік шрифту-пастки, який не малює жодної точки, зупинити неможливо, тому такий шрифт удруге не запускаємо.
    pub(crate) fn guarded<T: Send + 'static>(&self, work: impl FnOnce(&Face, &AtomicBool) -> Result<T, String> + Send + 'static) -> Result<T, String> {
        let font = self.0.clone();
        if font.hung.load(Ordering::Relaxed) {
            return Err(tr(HUNG).into());
        }
        let (tx, rx) = channel();
        let lang = lang();
        let run = move || {
            set_lang(lang);
            let face = Face::from_slice(&font.data, font.index).ok_or_else(|| tr("Це не шрифт TTF/OTF/TTC, або файл зіпсований").to_owned());
            let _ = tx.send(face.and_then(|face| work(&face, &font.hung)));
        };
        std::thread::Builder::new().name("rizak-text".into()).spawn(run).map_err(|e| tf!("Не вдалося почати обробку шрифту: {}", e))?;
        match rx.recv_timeout(LIMIT) {
            Ok(result) => result,
            Err(RecvTimeoutError::Disconnected) => Err(tr(BROKEN).into()),
            Err(RecvTimeoutError::Timeout) => {
                self.0.hung.store(true, Ordering::Relaxed);
                Err(tr(HUNG).into())
            }
        }
    }
}
