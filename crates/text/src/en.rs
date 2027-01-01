//! Англійські тексти: (український текст із коду, переклад).
pub const EN: &[(&str, &str)] = &[
    ("Шрифт зіпсований: прочитати його літери не вдалося", "The font is damaged: its letters could not be read"),
    ("Шрифт обробляється задовго: схоже, він зіпсований. Виберіть інший", "The font takes too long to process: it is probably damaged. Choose another one"),
    ("Файл шрифту завеликий: понад {} МБ", "The font file is too large: over {} MB"),
    ("У шрифті немає контурів: він растровий, вирізати його неможливо", "The font has no outlines: it is a bitmap font and cannot be cut"),
    ("Не вдалося прочитати шрифт {}: {}", "Could not read the font {}: {}"),
    ("{} — не файл шрифту", "{} is not a font file"),
    ("Висота літери має бути більшою за нуль", "The letter height must be greater than zero"),
    ("У шрифті немає великих літер: задайте розмір кегля", "The font has no capital letters: set the font size instead"),
    ("Це не шрифт TTF/OTF/TTC, або файл зіпсований", "This is not a TTF/OTF/TTC font, or the file is damaged"),
    ("Не вдалося почати обробку шрифту: {}", "Could not start processing the font: {}"),
    ("{} — від {} до {}", "{} must be from {} to {}"),
    ("Розмір тексту, мм", "Text size (mm)"),
    ("Міжрядковий інтервал", "Line spacing"),
    ("Відстань між літерами, мм", "Letter spacing (mm)"),
    ("Текст задовгий: понад {} символів", "The text is too long: over {} characters"),
    ("Шрифт зіпсований: у літер неможливі розміри", "The font is damaged: its letters have impossible sizes"),
    ("Напис завеликий: забагато точок у контурах літер", "The text is too large: too many points in the letter outlines"),
];
/// Рядки, які є даними, а не текстом: за цією абеткою перевіряємо, чи є в шрифті українські літери.
pub const DATA: &[&str] = &["абвгґдеєжзиіїйклмнопрстуфхцчшщьюяАБВГҐДЕЄЖЗИІЇЙКЛМНОПРСТУФХЦЧШЩЬЮЯ"];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Font, FontInfo};
    use rizak_core::{Lang, set_lang};

    #[test]
    fn every_text_is_translated() {
        assert_eq!(rizak_core::table_faults(EN), Vec::<String>::new());
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        assert_eq!(rizak_core::untranslated(&src, EN, DATA, &[]), Vec::<String>::new());
    }

    #[test]
    fn messages_follow_the_language() {
        rizak_core::add_translations(EN);
        let path = env!("CARGO_MANIFEST_DIR").into();
        let folder = FontInfo { family: String::new(), style: String::new(), bold: false, italic: false, ukrainian: false, path, index: 0 };
        set_lang(Lang::En);
        // перше повідомлення приходить з окремого потоку шрифту
        let (broken, not_file) = (Font::from_bytes(vec![1, 2, 3], 0).err(), Font::load(&folder).err());
        set_lang(Lang::Uk);
        assert_eq!(broken.as_deref(), Some("This is not a TTF/OTF/TTC font, or the file is damaged"));
        assert_eq!(not_file, Some(format!("{} is not a font file", env!("CARGO_MANIFEST_DIR"))));
        assert_eq!(Font::from_bytes(vec![1, 2, 3], 0).err().as_deref(), Some("Це не шрифт TTF/OTF/TTC, або файл зіпсований"));
    }
}
