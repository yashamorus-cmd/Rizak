//! Мова вікна: яку взяти під час першого запуску і як її перемкнути.
use crate::app::App;
use rizak_core::Lang;

/// Ключ у файлі налаштувань.
pub const KEY: &str = "lang";

/// Переклади всіх частин програми. Без цього англійською не було б жодного слова.
pub fn load() {
    for table in tables() {
        rizak_core::add_translations(table);
    }
}

fn tables() -> [&'static [(&'static str, &'static str)]; 6] {
    [rizak_core::en::EN, rizak_formats::en::EN, rizak_rd::en::EN, rizak_text::en::EN, crate::en_window::EN, crate::en_work::EN]
}

/// Мова з рядка налаштувань; немає рядка чи він незрозумілий — мова системи.
pub fn chosen(settings: &str) -> Option<Lang> {
    settings.lines().filter_map(|l| l.strip_prefix(KEY)?.strip_prefix('=')).find_map(Lang::from_code)
}

pub fn line(lang: Lang) -> String {
    format!("{KEY}={}\n", lang.code())
}

/// Мова зі змінних середовища, як її задають Linux і термінал macOS. Система з іншою мовою, ніж українська, — англійська:
/// її прочитає більше людей. «C» і «POSIX» — це «мову не задано».
pub fn from_env(get: impl Fn(&str) -> Option<String>) -> Option<Lang> {
    let set = ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"].into_iter().filter_map(get).find(|v| !v.trim().is_empty())?;
    // у LANGUAGE буває кілька мов через двокрапку: перша — найбажаніша
    let first = set.split(':').next().unwrap_or_default().trim();
    match first.split(['.', '@']).next().unwrap_or_default() {
        "" | "C" | "POSIX" => None,
        _ => Some(Lang::from_code(first).unwrap_or(Lang::En)),
    }
}

/// Мова системи; None — дізнатися не вдалося, тоді лишається українська.
pub fn system() -> Option<Lang> {
    from_env(|name| std::env::var(name).ok()).or_else(asked)
}

/// Windows не задає мову змінними середовища: питаємо саму систему.
#[cfg(windows)]
fn asked() -> Option<Lang> {
    unsafe extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    // молодші 10 бітів — мова без країни; 0x22 — українська (таблиця мов Windows)
    const LANGUAGE_BITS: u16 = 0x3ff;
    const UKRAINIAN: u16 = 0x22;
    // SAFETY: функція без параметрів із kernel32, який std приєднує завжди
    let id = unsafe { GetUserDefaultUILanguage() };
    Some(if id & LANGUAGE_BITS == UKRAINIAN { Lang::Uk } else { Lang::En })
}

/// macOS задає змінні лише в терміналі; програмі з Dock мову каже `defaults`.
#[cfg(target_os = "macos")]
fn asked() -> Option<Lang> {
    let out = std::process::Command::new("/usr/bin/defaults").args(["read", "-g", "AppleLocale"]).output().ok()?;
    let locale = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (out.status.success() && !locale.is_empty()).then(|| Lang::from_code(&locale).unwrap_or(Lang::En))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn asked() -> Option<Lang> {
    None
}

impl App {
    /// Перемикає мову вікна й запам'ятовує її.
    pub fn set_language(&mut self, lang: Lang) {
        rizak_core::set_lang(lang);
        self.language = Some(lang);
        self.save_settings();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_of_the_system() {
        let env = |pairs: &'static [(&'static str, &'static str)]| move |name: &str| pairs.iter().find(|p| p.0 == name).map(|p| p.1.to_owned());
        for (pairs, want) in [
            (&[("LANG", "uk_UA.UTF-8")][..], Some(Lang::Uk)),
            (&[("LANG", "en_GB.UTF-8")], Some(Lang::En)),
            (&[("LANG", "de_DE.UTF-8")], Some(Lang::En)),
            (&[("LANG", "uk_UA.UTF-8"), ("LC_ALL", "pl_PL")], Some(Lang::En)),
            (&[("LANG", "en_US.UTF-8"), ("LANGUAGE", "uk:en")], Some(Lang::Uk)),
            (&[("LANG", "uk_UA.UTF-8"), ("LC_ALL", "")], Some(Lang::Uk)),
            (&[("LANG", "C.UTF-8")], None),
            (&[("LANG", "POSIX")], None),
            (&[], None),
        ] {
            assert_eq!(from_env(env(pairs)), want, "{pairs:?}");
        }
    }

    /// Вибрана мова записується у файл і повертається з нього; мова системи у файл не йде.
    #[test]
    fn chosen_language_is_remembered() {
        let dir = std::env::temp_dir().join(format!("rizak-language-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.txt");
        let open = || App::new(&eframe::egui::Context::default(), None).remember(Some(file.clone()));
        let mut app = open();
        app.set_desk(crate::desk::Desk { width: 700.0, ..app.canvas.set.desk });
        assert!(!std::fs::read_to_string(&file).unwrap().contains(KEY), "мови ніхто не вибирав");
        app.set_language(Lang::En);
        assert_eq!((rizak_core::lang(), chosen(&std::fs::read_to_string(&file).unwrap())), (Lang::En, Some(Lang::En)));
        rizak_core::set_lang(Lang::Uk);
        assert_eq!((open().language, rizak_core::lang()), (Some(Lang::En), Lang::En));
        rizak_core::set_lang(Lang::Uk);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Одне слово в різних частинах програми — один переклад: інакше діяв би той, чию таблицю додано останньою.
    #[test]
    fn tables_agree() {
        let all: Vec<_> = tables().into_iter().flatten().collect();
        let clash: Vec<_> = all.iter().filter(|a| all.iter().any(|b| b.0 == a.0 && b.1 != a.1)).collect();
        assert!(clash.is_empty(), "{clash:?}");
    }

    /// Жодного українського тексту вікна без перекладу — у всьому застосунку разом.
    #[test]
    fn whole_window_is_translated() {
        let table: Vec<_> = tables().into_iter().flatten().copied().collect();
        let data = [crate::en_window::DATA, crate::en_work::DATA].concat();
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        assert_eq!(rizak_core::untranslated(&src, &table, &data, &["_tests", "testing", "script", "en_"]), Vec::<String>::new());
    }

    #[test]
    fn keys_are_named_as_on_a_mac() {
        assert_eq!(crate::text::mac_keys("Зберегти як… (Ctrl+Shift+S)"), "Зберегти як… (Cmd+Shift+S)");
        assert_eq!(crate::text::keys("Зберегти (Ctrl+S)"), "Зберегти (Ctrl+S)", "у тестах назви кнопок не міняються");
    }

    #[test]
    fn numbers_follow_the_language() {
        assert_eq!(crate::text::num(0.5), "0,5");
        rizak_core::set_lang(Lang::En);
        let en = (crate::text::num(0.5), crate::text::num(-0.0001), crate::text::parse_num("0.5 mm"), crate::text::parse_num("0,5"));
        rizak_core::set_lang(Lang::Uk);
        assert_eq!(en, ("0.5".to_owned(), "0".to_owned(), Some(0.5), Some(0.5)));
    }

    #[test]
    fn language_in_settings() {
        assert_eq!(chosen("desk_width=600\nlang=en\n"), Some(Lang::En));
        assert_eq!(chosen(&line(Lang::Uk)), Some(Lang::Uk));
        assert_eq!(chosen("lang=xx\nlanguage=en\n"), None);
        assert_eq!(chosen(""), None);
    }
}
