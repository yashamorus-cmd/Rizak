//! Мова інтерфейсу. Тексти в коді — українські; вони ж є ключами, за якими шукається переклад.
//!
//! Кожен крейт має свою таблицю перекладів і додає її через `add`. Чого в таблиці немає, лишається українською.
//! Мова — окрема для кожного потоку: так тести з різними мовами не заважають один одному.
//! Потік, який щось робить для вікна, бере мову в того, хто його запустив (`lang` → `set_lang`).
use std::cell::Cell;
use std::collections::HashMap;
use std::fmt::Display;
use std::path::Path;
use std::sync::RwLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Lang {
    #[default]
    Uk,
    En,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::Uk, Lang::En];
    /// Як мова записується у файлі налаштувань і в назві мови системи.
    pub fn code(self) -> &'static str {
        match self {
            Lang::Uk => "uk",
            Lang::En => "en",
        }
    }
    /// Назва мови нею самою: її впізнає той, хто іншої мови не читає.
    pub fn name(self) -> &'static str {
        match self {
            Lang::Uk => "Українська",
            Lang::En => "English",
        }
    }
    /// Мова за кодом на кшталт «uk», «uk_UA.UTF-8», «en-GB».
    pub fn from_code(code: &str) -> Option<Lang> {
        let short = code.trim().split(['_', '-', '.', '@']).next().unwrap_or_default().to_ascii_lowercase();
        Lang::ALL.into_iter().find(|l| l.code() == short)
    }
}

thread_local! {
    static LANG: Cell<Lang> = const { Cell::new(Lang::Uk) };
}
static TABLE: RwLock<Option<HashMap<&'static str, &'static str>>> = RwLock::new(None);

pub fn lang() -> Lang {
    LANG.with(Cell::get)
}
/// Мова цього потоку.
pub fn set_lang(lang: Lang) {
    LANG.with(|l| l.set(lang));
}

/// Додає переклади крейту. Повторний виклик нічого не псує.
pub fn add(table: &[(&'static str, &'static str)]) {
    if let Ok(mut all) = TABLE.write() {
        all.get_or_insert_default().extend(table.iter().copied());
    }
}

/// Текст мовою цього потоку.
pub fn tr(uk: &str) -> &str {
    if lang() == Lang::Uk {
        return uk;
    }
    TABLE.read().ok().and_then(|all| all.as_ref()?.get(uk).copied()).unwrap_or(uk)
}

/// Слово для числа: «1 отвір», «3 отвори», «5 отворів» — або «1 hole», «3 holes».
pub fn plural(n: usize, [one, few, many]: [&'static str; 3]) -> &'static str {
    match (lang(), n % 10, n % 100) {
        (Lang::En, ..) => tr(if n == 1 { one } else { many }),
        (_, _, 11..=14) => many,
        (_, 1, _) => one,
        (_, 2..=4, _) => few,
        _ => many,
    }
}

/// Підставляє значення в текст: `{}` — наступне по черзі, `{0}`, `{1}` — за номером, бо в іншій мові порядок слів інший.
/// `{{` і `}}` — самі дужки. Зайве чи незрозуміле місце лишається як є: переклад не має валити програму.
pub fn fill(text: &str, values: &[&dyn Display]) -> String {
    let (mut out, mut next, mut rest) = (String::with_capacity(text.len() + 16), 0, text);
    while let Some(at) = rest.find(['{', '}']) {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        if tail.starts_with("{{") || tail.starts_with("}}") {
            out.push_str(&tail[..1]);
            rest = &tail[2..];
            continue;
        }
        let place = tail.strip_prefix('{').and_then(|t| t.split_once('}')).filter(|p| p.0.bytes().all(|b| b.is_ascii_digit()));
        let Some((number, after)) = place else {
            out.push_str(&tail[..1]);
            rest = &tail[1..];
            continue;
        };
        let index = if number.is_empty() { next } else { number.parse().unwrap_or(usize::MAX) };
        next += usize::from(number.is_empty());
        match values.get(index) {
            Some(v) => out.push_str(&v.to_string()),
            None => out.push_str(&tail[..number.len() + 2]),
        }
        rest = after;
    }
    out + rest
}

/// Текст мовою потоку з підставленими значеннями: `tf!("Записано: {}", name)`.
#[macro_export]
macro_rules! tf {
    ($text:expr $(, $value:expr)* $(,)?) => {
        $crate::fill($crate::tr($text), &[$(&$value as &dyn ::std::fmt::Display),*])
    };
}

fn cyrillic(text: &str) -> bool {
    text.chars().any(|c| ('\u{400}'..='\u{4ff}').contains(&c))
}

/// Скільки значень чекає текст: найбільший номер або кількість `{}`.
fn places(text: &str) -> usize {
    let marks: Vec<String> = (0..16).map(|i| format!("<{i}>")).collect();
    let values: Vec<&dyn Display> = marks.iter().map(|m| m as &dyn Display).collect();
    let filled = fill(text, &values);
    marks.iter().rposition(|m| filled.contains(m.as_str())).map_or(0, |i| i + 1)
}

/// Для тестів: що не так із таблицею перекладів. Порожньо — усе гаразд.
pub fn table_faults(table: &[(&str, &str)]) -> Vec<String> {
    let mut faults = vec![];
    for (i, (uk, en)) in table.iter().enumerate() {
        if table[..i].iter().any(|t| t.0 == *uk) {
            faults.push(format!("двічі: {uk}"));
        }
        if en.is_empty() || cyrillic(en) {
            faults.push(format!("не перекладено: {uk}"));
        }
        if places(uk) != places(en) {
            faults.push(format!("інша кількість значень: {uk} → {en}"));
        }
    }
    faults
}

/// Рядки з коду Rust: без коментарів і без модуля тестів наприкінці файла.
fn literals(code: &str) -> Vec<String> {
    const TEST: &str = "#[cfg(test)]";
    // окрема функція під #[cfg(test)] посеред файла — не кінець коду
    let tests = code.match_indices(TEST).find(|(at, _)| code[at + TEST.len()..].trim_start().trim_start_matches("pub ").starts_with("mod "));
    let code = &code[..tests.map_or(code.len(), |t| t.0)];
    let (chars, mut out, mut i) = (code.chars().collect::<Vec<_>>(), vec![], 0);
    let at = |i: usize| chars.get(i).copied().unwrap_or('\0');
    while i < chars.len() {
        match (chars[i], at(i + 1)) {
            ('/', '/') => i += chars[i..].iter().position(|c| *c == '\n').unwrap_or(chars.len() - i),
            ('/', '*') => i += chars[i..].windows(2).position(|w| w == ['*', '/']).map_or(chars.len() - i, |p| p + 2),
            // 'a', '\n', '"' — не початок рядка; час життя 'a без другого апострофа пропускаємо як звичайні знаки
            ('\'', '\\') => i += chars[i + 2..].iter().position(|c| *c == '\'').map_or(2, |p| p + 3),
            ('\'', _) if at(i + 2) == '\'' => i += 3,
            ('r', '"' | '#') if !at(i.wrapping_sub(1)).is_alphanumeric() => {
                let hashes = chars[i + 1..].iter().take_while(|c| **c == '#').count();
                if at(i + 1 + hashes) != '"' {
                    i += 1;
                    continue;
                }
                let (start, end) = (i + 2 + hashes, ['"'].into_iter().chain(std::iter::repeat_n('#', hashes)).collect::<Vec<_>>());
                let len = chars[start..].windows(end.len()).position(|w| w == end).unwrap_or(chars.len() - start);
                out.push(chars[start..start + len].iter().collect());
                i = start + len + end.len();
            }
            ('"', _) => {
                let (text, used) = quoted(&chars[i + 1..]);
                out.push(text);
                i += used + 1;
            }
            _ => i += 1,
        }
    }
    out
}

/// Вміст звичайного рядка від знака після лапок і скільки знаків він зайняв разом із закритими лапками.
fn quoted(chars: &[char]) -> (String, usize) {
    let (mut text, mut i) = (String::new(), 0);
    while i < chars.len() && chars[i] != '"' {
        if chars[i] != '\\' {
            text.push(chars[i]);
            i += 1;
            continue;
        }
        i += 2;
        match chars.get(i - 1) {
            Some('n') => text.push('\n'),
            Some('r') => text.push('\r'),
            Some('t') => text.push('\t'),
            Some('0') => text.push('\0'),
            // перенесений рядок: пробіли на початку наступного не рахуються
            Some('\n') => i += chars[i..].iter().take_while(|c| c.is_whitespace()).count(),
            Some('u') => {
                let len = chars[i..].iter().position(|c| *c == '}').unwrap_or(0);
                let code: String = chars[i..i + len].iter().filter(|c| c.is_ascii_hexdigit()).collect();
                text.extend(u32::from_str_radix(&code, 16).ok().and_then(char::from_u32));
                i += len + 1;
            }
            Some('x') => {
                let code: String = chars[i..].iter().take(2).collect();
                text.extend(u8::from_str_radix(&code, 16).ok().map(char::from));
                i += 2;
            }
            Some(c) => text.push(*c),
            None => {}
        }
    }
    (text, i + 1)
}

/// Для тестів: українські тексти з нетестового коду теки, яких немає в таблиці. `data` — рядки, які є даними, а не текстом
/// для людини (слова у файлах, літери абетки); файли з `skip` у назві пропускаються.
pub fn untranslated(src: &Path, table: &[(&str, &str)], data: &[&str], skip: &[&str]) -> Vec<String> {
    let mut missing = vec![];
    let mut folders = vec![src.to_owned()];
    while let Some(folder) = folders.pop() {
        let mut entries: Vec<_> = std::fs::read_dir(&folder).into_iter().flatten().flatten().map(|e| e.path()).collect();
        entries.sort();
        for path in entries {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            if path.is_dir() {
                folders.push(path);
            } else if name.ends_with(".rs") && !skip.iter().any(|s| name.contains(s)) {
                let code = std::fs::read_to_string(&path).unwrap_or_default();
                let texts = literals(&code).into_iter().filter(|t| cyrillic(t) && !table.iter().any(|row| row.0 == t) && !data.contains(&t.as_str()));
                missing.extend(texts.map(|t| format!("{name}: {t}")));
            }
        }
    }
    missing
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: [(&str, &str); 4] = [("Зберегти", "Save"), ("отвір", "hole"), ("отворів", "holes"), ("«{}» у теці {}", "{1} holds “{0}”")];

    #[test]
    fn text_follows_the_language_of_its_thread() {
        add(&TABLE);
        add(&TABLE);
        assert_eq!((lang(), tr("Зберегти")), (Lang::Uk, "Зберегти"));
        set_lang(Lang::En);
        assert_eq!((tr("Зберегти"), tr("Немає в таблиці")), ("Save", "Немає в таблиці"));
        assert_eq!(tf!("«{}» у теці {}", "a.dxf", 7), "7 holds “a.dxf”");
        // інший потік живе своєю мовою
        assert_eq!(std::thread::spawn(|| (lang(), tr("Зберегти").to_owned())).join().unwrap(), (Lang::Uk, "Зберегти".to_owned()));
        set_lang(Lang::Uk);
        assert_eq!(tf!("«{}» у теці {}", "a.dxf", 7), "«a.dxf» у теці 7");
    }

    #[test]
    fn words_follow_the_number() {
        add(&TABLE);
        let forms = ["отвір", "отвори", "отворів"];
        let words = |ns: [usize; 7]| ns.map(|n| plural(n, forms));
        assert_eq!(words([0, 1, 2, 5, 11, 21, 112]), ["отворів", "отвір", "отвори", "отворів", "отворів", "отвір", "отворів"]);
        set_lang(Lang::En);
        assert_eq!(words([0, 1, 2, 5, 11, 21, 112]), ["holes", "hole", "holes", "holes", "holes", "holes", "holes"]);
        set_lang(Lang::Uk);
    }

    #[test]
    fn values_fill_the_text() {
        let v: [&dyn Display; 2] = [&1.5, &"b"];
        for (text, want) in [
            ("{} і {}", "1.5 і b"),
            ("{1} і {0}", "b і 1.5"),
            ("{{}} {} }}", "{} 1.5 }"),
            ("немає місць", "немає місць"),
            ("зайве {} {} {}", "зайве 1.5 b {}"),
            ("{7} {x} {", "{7} {x} {"),
            ("} кінець {}", "} кінець 1.5"),
            ("", ""),
        ] {
            assert_eq!(fill(text, &v), want, "{text}");
        }
    }

    #[test]
    fn language_codes() {
        for (code, want) in [("uk", Some(Lang::Uk)), ("uk_UA.UTF-8", Some(Lang::Uk)), ("en-GB", Some(Lang::En)), (" EN ", Some(Lang::En)), ("ukr", None), ("C", None), ("", None)] {
            assert_eq!(Lang::from_code(code), want, "{code}");
        }
        assert!(Lang::ALL.into_iter().all(|l| Lang::from_code(l.code()) == Some(l)));
    }

    #[test]
    fn faults_of_a_table_are_found() {
        assert_eq!(table_faults(&TABLE), Vec::<String>::new());
        let bad = [("Так", "Yes"), ("Так", "Yes"), ("Ні", ""), ("Файл {}", "File"), ("Шар", "Шар"), ("{} з {}", "{1} of {0}")];
        assert_eq!(table_faults(&bad), ["двічі: Так", "не перекладено: Ні", "інша кількість значень: Файл {} → File", "не перекладено: Шар"]);
    }

    #[test]
    fn texts_are_read_from_code() {
        let code = r##"
            // "коментар" не рахується
            /* і "цей" теж */
            const A: &str = "Перший";
            fn f<'a>(x: &'a str) -> char { let _ = ('"', '\'', 'я'); format!("Другий «{}»\n", r#"сирий "рядок""#); 'x' }
            let long = "довгий \
                        рядок \u{1F600} \"з лапками\"";
            #[cfg(test)]
            fn only_for_tests() {}
            let latin = "only latin";
            #[cfg(test)]
            mod tests { const T: &str = "тестовий"; }
        "##;
        assert_eq!(literals(code), ["Перший", "Другий «{}»\n", "сирий \"рядок\"", "довгий рядок \u{1F600} \"з лапками\"", "only latin"]);
    }

    #[test]
    fn missing_translations_are_listed() {
        let dir = std::env::temp_dir().join(format!("rizak-lang-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("inner")).unwrap();
        std::fs::write(dir.join("a.rs"), r#"fn a() { ("Зберегти", "Новий текст", "latin", "мм"); }"#).unwrap();
        std::fs::write(dir.join("inner").join("b.rs"), r#"const B: &str = "Глибше";"#).unwrap();
        std::fs::write(dir.join("a_tests.rs"), r#"const T: &str = "Тест";"#).unwrap();
        let missing = untranslated(&dir, &TABLE, &["мм"], &["_tests"]);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(missing, ["a.rs: Новий текст", "b.rs: Глибше"]);
    }
}
