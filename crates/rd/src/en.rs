//! Англійські тексти: (український текст із коду, переклад).
pub const EN: &[(&str, &str)] = &[
    ("Пульт може не показати назву: краще до 8 знаків, A–Z, 0–9, _", "The panel may not show this name: keep it to 8 characters, A–Z, 0–9, _"),
    // числа
    ("Число {} не вміщується у 14 біт", "The number {} does not fit in 14 bits"),
    ("Відносний рух {} мкм задовгий: межа ±8,191 мм", "The relative move of {} µm is too long: the limit is ±8.191 mm"),
    ("Число {} не вміщується у 35 біт", "The number {} does not fit in 35 bits"),
    ("Потужність {} %: потрібно від 0 до 100", "Power {} %: it must be from 0 to 100"),
    ("Швидкість {} мм/с не підходить: потрібне число, більше за нуль", "Speed {} mm/s is not valid: a number greater than zero is needed"),
    ("Координата {} мм поза межами файла .rd", "The coordinate {} mm is beyond the limits of an .rd file"),
    // порівняння
    ("№{}/{}: ", "#{}/{}: "),
    ("№{}, лише в першому: ", "#{}, only in the first: "),
    ("№{}, лише в другому: ", "#{}, only in the second: "),
    ("Файли однакові", "The files are identical"),
    ("Різні ключі перемішування: {} і {}", "Different scrambling keys: {} and {}"),
    ("Показано перші {} відмінностей, є ще", "Showing the first {} differences, there are more"),
    // команди
    ("Робота: початок", "Job: start"),
    ("Робота: кінець", "Job: end"),
    ("Документ: початок", "Document: start"),
    ("Документ: кінець", "Document: end"),
    ("Масив: початок", "Array: start"),
    ("Масив: кінець", "Array: end"),
    ("Елемент: початок", "Element: start"),
    ("Елемент: кінець", "Element: end"),
    ("Межа", "Boundary"),
    ("{} ({}; {}) мм", "{} ({}; {}) mm"),
    ("макс", "max"),
    ("мін", "min"),
    ("Початок координат: режим {}", "Origin: mode {}"),
    ("Різ", "Cut"),
    ("Перехід", "Travel"),
    ("{} до ({}; {}) мм", "{} to ({}; {}) mm"),
    ("{} на ({}; {}) мм", "{} by ({}; {}) mm"),
    ("{} на {} мм по X", "{} by {} mm along X"),
    ("{} на {} мм по Y", "{} by {} mm along Y"),
    ("Шар {}: швидкість {} мм/с", "Layer {}: speed {} mm/s"),
    ("Швидкість {} мм/с", "Speed {} mm/s"),
    ("Шар {}: лазер {}, {} {} %", "Layer {}: laser {}, {} {} %"),
    ("Лазер {}, {} {} %", "Laser {}, {} {} %"),
    ("Шар {}: колір {}", "Layer {}: color {}"),
    ("Шар {}: режим {}", "Layer {}: mode {}"),
    ("Останній шар {}", "Last layer {}"),
    ("Початок шару {}", "Start of layer {}"),
    ("Обдув вимкнено", "Air assist off"),
    ("Обдув увімкнено", "Air assist on"),
    ("Ознака CA 01 {}", "Flag CA 01 {}"),
    ("Затримка вимкнення: {} мкс", "Turn-off delay: {} µs"),
    ("Затримка увімкнення: {} мкс", "Turn-on delay: {} µs"),
    ("Шар {}: межа E7 {} ({}; {}) мм", "Layer {}: boundary E7 {} ({}; {}) mm"),
    ("Масив {}×{}, ({}; {}) мм", "Array {}×{}, ({}; {}) mm"),
    ("Сума файла {}", "File checksum {}"),
    ("Кінець файла", "End of file"),
    ("Невідома команда", "Unknown command"),
    // читання
    ("Команда {} має неправильні байти", "The command {} has invalid bytes"),
    ("Немає лазера {}", "There is no laser {}"),
    (
        "Це не файл .rd: не видно його початку або кінця. Можливо, файл обрізано",
        "This is not an .rd file: its start or end is missing. The file may be cut short",
    ),
    ("Це не файл .rd з ключем {}: немає початку", "This is not an .rd file with the key {}: the start is missing"),
    ("Файл .rd пошкоджено: після кінця є ще дані", "The .rd file is damaged: there is data after its end"),
    ("Файл .rd обрізано: немає кінця", "The .rd file is cut short: the end is missing"),
    ("Це не файл .rd або ключ {} неправильний: команди невідомі", "This is not an .rd file, or the key {} is wrong: the commands are unknown"),
    ("Файл .rd пошкоджено: команда {} має неправильну довжину", "The .rd file is damaged: command {} has a wrong length"),
    ("Команда {}: {}", "Command {}: {}"),
    ("Файл порожній", "The file is empty"),
    ("Файл завеликий: понад {} МБ", "The file is too large: over {} MB"),
    ("немає шару, до якого вона належить", "there is no layer it belongs to"),
    ("відносний рух без початкового положення або надто далекий", "a relative move with no starting position, or too far"),
    // запис
    ("Немає чого записувати", "Nothing to write"),
    ("Етапів {}, а у файл .rd вміщується {}", "There are {} stages, but an .rd file can hold only {}"),
    ("Кольорів {}, а етапів {}", "There are {} colors but {} stages"),
    ("Етап {}: {}", "Stage {}: {}"),
    ("праворуч", "right"),
    ("ліворуч", "left"),
    ("угорі", "top"),
    ("унизу", "bottom"),
    ("Поки що старт — лише «{} {}»", "For now the start can only be “{1} {0}”"),
    ("не вписано режим", "the laser settings are missing"),
    ("вкажіть обдув", "choose air assist on or off"),
    ("мінімальна потужність більша за максимальну", "the minimum power is greater than the maximum power"),
    ("проходи — щонайменше один", "at least one pass is needed"),
    ("немає чого різати", "nothing to cut"),
    (
        "файл завеликий для верстата: розділіть креслення або зменште кількість проходів",
        "the file is too large for the machine: split the drawing or reduce the number of passes",
    ),
];
/// Рядки, які є даними, а не текстом: їх не перекладаємо.
/// Літери, які macOS розкладає на два знаки (name.rs збирає їх назад перед транслітерацією).
pub const DATA: &[&str] = &["и\u{306}", "й", "И\u{306}", "Й", "і\u{308}", "ї", "І\u{308}", "Ї", "е\u{308}", "ё", "Е\u{308}", "Ё"];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::{power_from_percent, speed_from_mm};
    use crate::{Command, RdFile, Step};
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
        let texts = || {
            let cut = Command::Motion { cut: true, step: Step::ByX(1500) };
            let power = Command::LayerPower { layer: 2, laser: 0, max: true, raw: power_from_percent(50.0).unwrap() };
            [RdFile::parse(&[]).unwrap_err(), speed_from_mm(-1.5).unwrap_err(), cut.to_string(), power.to_string()]
        };
        let uk = texts();
        set_lang(Lang::En);
        let en = texts();
        set_lang(Lang::Uk);
        let speed = "Швидкість -1.5 мм/с не підходить: потрібне число, більше за нуль";
        assert_eq!(uk, ["Файл порожній", speed, "Різ на 1.5 мм по X", "Шар 2: лазер 1, макс 50.00 %"]);
        let speed = "Speed -1.5 mm/s is not valid: a number greater than zero is needed";
        assert_eq!(en, ["The file is empty", speed, "Cut by 1.5 mm along X", "Layer 2: laser 1, max 50.00 %"]);
    }
}
