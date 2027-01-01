//! Назва файла, яку покаже пульт станка.
//!
//! За повідомленнями користувачів, пульти Ruida показують лише латиницю, цифри й `_` і обрізають назву.
//! Офіційно це не підтверджено, тому тут лише порада: записати можна файл з будь-якою назвою.

/// Скільки знаків назви видно на пульті — теж лише за повідомленнями користувачів.
pub const PANEL_NAME: usize = 8;
/// Коли від назви креслення нічого не лишилося.
const FALLBACK: &str = "job";

fn plain(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Мала літера латиницею за таблицею з постанови КМУ № 55 від 27.01.2010; first — на початку слова.
/// Російських літер у таблиці немає, їхній запис — наш.
fn latin(c: char, first: bool) -> Option<&'static str> {
    Some(match c {
        'а' => "a",
        'б' => "b",
        'в' => "v",
        'г' => "h",
        'ґ' => "g",
        'д' => "d",
        'е' | 'э' => "e",
        'є' => if first { "ye" } else { "ie" },
        'ж' => "zh",
        'з' => "z",
        'и' | 'ы' => "y",
        'і' => "i",
        'ї' => if first { "yi" } else { "i" },
        'й' => if first { "y" } else { "i" },
        'к' => "k",
        'л' => "l",
        'м' => "m",
        'н' => "n",
        'о' => "o",
        'п' => "p",
        'р' => "r",
        'с' => "s",
        'т' => "t",
        'у' => "u",
        'ф' => "f",
        'х' => "kh",
        'ц' => "ts",
        'ч' => "ch",
        'ш' => "sh",
        'щ' => "shch",
        'ь' | 'ъ' => "",
        'ю' => if first { "yu" } else { "iu" },
        'я' => if first { "ya" } else { "ia" },
        'ё' => if first { "yo" } else { "io" },
        _ => return None,
    })
}

/// macOS віддає назви файлів розкладеними: «й» там — «и» і окремий знак над нею.
fn composed(stem: &str) -> String {
    let pairs = [("и\u{306}", "й"), ("И\u{306}", "Й"), ("і\u{308}", "ї"), ("І\u{308}", "Ї"), ("е\u{308}", "ё"), ("Е\u{308}", "Ё")];
    pairs.iter().fold(stem.to_owned(), |s, (from, to)| s.replace(from, to))
}

/// Кирилиця латиницею; решта знаків — як є.
fn transliterate(stem: &str) -> String {
    let (mut out, mut before) = (String::new(), None::<char>);
    let stem = composed(stem);
    let mut chars = stem.chars().peekable();
    while let Some(c) = chars.next() {
        // апостроф не передається, але й слова не ділить: «об'єкт» — obiekt
        if matches!(c, '\'' | '’' | 'ʼ') {
            continue;
        }
        let small = c.to_lowercase().next().unwrap_or(c);
        match latin(small, before.is_none()) {
            Some(text) => {
                // «зг» — zgh, бо zh — це «ж»
                let text = if small == 'г' && before.is_some_and(|b| matches!(b, 'з' | 'З')) { "gh" } else { text };
                // у слові з самих великих і друга латинська літера велика: «ЯЩИК» — YASHCHYK, а «Ящик» — Yashchyk
                let caps = chars.peek().copied().filter(|n| n.is_alphabetic()).or(before).is_some_and(char::is_uppercase);
                if !c.is_uppercase() {
                    out.push_str(text);
                } else if caps {
                    out.push_str(&text.to_uppercase());
                } else {
                    out.extend(text.chars().enumerate().map(|(i, t)| if i == 0 { t.to_ascii_uppercase() } else { t }));
                }
            }
            None => out.push(c),
        }
        before = Some(c).filter(|c| c.is_alphabetic());
    }
    out
}

/// Безпечна назва без розширення.
pub fn suggest(stem: &str) -> String {
    let mut name = String::new();
    for c in transliterate(stem).chars().map(|c| if matches!(c, ' ' | '-') { '_' } else { c }).filter(|c| plain(*c)) {
        // `_` на початку й повтори лише з'їдали б видимі знаки
        if c != '_' || !(name.is_empty() || name.ends_with('_')) {
            name.push(c);
        }
    }
    // номер наприкінці розрізняє «Деталь 1» і «Деталь 2»: обрізаємо назву перед ним, а не його
    let digits = name.len() - name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    if name.len() > PANEL_NAME && (1..PANEL_NAME - 1).contains(&digits) {
        let (head, number) = name.split_at(name.len() - digits);
        let head = head[..PANEL_NAME - digits - 1].trim_end_matches('_');
        return format!("{head}_{number}");
    }
    name.truncate(PANEL_NAME);
    // після обрізання `_` міг опинитися на краю
    let name = name.trim_end_matches('_');
    if name.is_empty() { FALLBACK.into() } else { name.into() }
}

/// Попередження, якщо пульт може показати назву не такою, як вона є.
pub fn doubt(stem: &str) -> Option<&'static str> {
    let safe = !stem.is_empty() && stem.len() <= PANEL_NAME && stem.chars().all(plain);
    (!safe).then(|| rizak_core::tr("Пульт може не показати назву: краще до 8 знаків, A–Z, 0–9, _"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_keeps_only_what_the_panel_shows() {
        for (stem, name) in [
            ("Креслення", "Kreslenn"),
            ("Ящик", "Yashchyk"),
            ("Згорани", "Zghorany"),
            ("Їжак 2", "Yizhak_2"),
            ("об'єкт", "obiekt"),
            ("Мʼята-3", "Miata_3"),
            ("МАЯК", "MAIAK"),
            ("и\u{306}од і\u{308}жа", "yod_yizh"),
            ("ь", "job"),
            ("板", "job"),
            ("", "job"),
            (" - _", "job"),
            ("Деталь 12 box", "Detal_12"),
            ("Box-Деталь-2", "Box_De_2"),
            ("a  -  b", "a_b"),
            ("__a__", "a"),
            ("LongPanelName", "LongPane"),
            ("sevench rest", "sevench"),
            ("plan.v2", "planv2"),
            ("Box_12", "Box_12"),
            ("ABCDefgh", "ABCDefgh"),
        ] {
            assert_eq!(suggest(stem), name, "{stem}");
        }
        for (stem, name) in [("Креслення 1", "Kresle_1"), ("Креслення 2", "Kresle_2"), ("Кришка-12", "Krysh_12"), ("a_b_c_d_e_77", "a_b_c_77"), ("Деталь 1", "Detal_1"), ("1234567890", "12345678")] {
            assert_eq!(suggest(stem), name, "{stem}");
            assert!(doubt(&suggest(stem)).is_none(), "{stem}");
            assert_eq!(doubt(name), None, "порада сама безпечна: {name}");
            assert_eq!(suggest(name), name, "безпечна назва лишається як є");
        }
    }

    /// Приклади з таблиці постанови й приміток до неї, а далі — те, чого в ній немає.
    #[test]
    fn ukrainian_table() {
        for (from, to) in [
            ("Єнакієве", "Yenakiieve"),
            ("Гаєвич", "Haievych"),
            ("Ґалаґан", "Galagan"),
            ("Їжакевич", "Yizhakevych"),
            ("Кадиївка", "Kadyivka"),
            ("Йосипівка", "Yosypivka"),
            ("Стрий", "Stryi"),
            ("Згорани", "Zghorany"),
            ("Розгон", "Rozghon"),
            ("Знам'янка", "Znamianka"),
            ("Гоща", "Hoshcha"),
            ("Русь", "Rus"),
            ("Юрій", "Yurii"),
            ("Костянтин", "Kostiantyn"),
            ("Феодосія Харків Біла Церква", "Feodosiia Kharkiv Bila Tserkva"),
            ("ЯЩИК Я Ще ЗГ", "YASHCHYK Ya Shche ZGH"),
            ("объём рыбы Эхо Ёлка", "obiom ryby Ekho Yolka"),
            ("Box_1.v2", "Box_1.v2"),
        ] {
            assert_eq!(transliterate(from), to, "{from}");
        }
        for c in 'а'..='я' {
            assert!(latin(c, true).is_some(), "{c}");
        }
    }

    #[test]
    fn other_names_are_doubted() {
        for stem in ["", "Креслення", "дім", "a b", "a-b", "a.b", "LongPanelName", "123456789"] {
            let text = doubt(stem).unwrap_or_else(|| panic!("без попередження: {stem}"));
            assert!(text.chars().count() <= 60 && text.contains(&format!("до {PANEL_NAME} знаків")), "{text}");
        }
    }
}
