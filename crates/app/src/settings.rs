//! Файл налаштувань, спільний для всіх вікон: рядки `ключ=значення`, група — усі рядки з одним ключем.
//!
//! Вікно пише лише групи, які змінило саме; решту, зокрема незнайомі ключі новішої версії, бере з файла.
//! Списки (матеріали, станки, кольори, останні файли) зводяться поелементно, тож додане в різних вікнах не губиться.
//! Якщо ту саму групу чи той самий запис списку змінили двоє, лишається останній запис. Замка немає: два записи в ту саму мить
//! ще можуть загубити одну зі змін — для 0.1 це прийнятно.
use crate::{machine, materials, recent};
use rizak_core::{tf, tr};
use rizak_formats::save_atomic;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const LOCKED: &str = "Зміни налаштувань у цьому вікні не запам'ятаються.";

pub struct Merged {
    pub text: String,
    /// У файлі чужа зміна: вікну треба перечитати налаштування з `text`.
    pub foreign: bool,
}

fn key(line: &str) -> Option<&str> {
    line.split_once('=').map(|(k, _)| k.trim())
}

/// Різні ключі в порядку першої появи.
fn keys(text: &str) -> Vec<&str> {
    let mut all = Vec::new();
    for k in text.lines().filter_map(key) {
        if !all.contains(&k) {
            all.push(k);
        }
    }
    all
}

fn group<'a>(text: &'a str, name: &str) -> Vec<&'a str> {
    text.lines().filter(|l| key(l) == Some(name)).collect()
}

/// Запис списку: назва, за якою його впізнають у різних вікнах, і весь рядок.
type Entry<'a> = (String, &'a str);

/// Записи списку; None — ключ з одним значенням. Рядок, якого програма не розбирає, сам собі назва.
fn entries<'a>(name: &str, lines: &[&'a str]) -> Option<Vec<Entry<'a>>> {
    let id: fn(&str) -> Option<String> = match name {
        "own_material" => materials::entry_name,
        "own_machine" => machine::entry_name,
        "job" | "turn" | "skip" => |v| v.split_whitespace().next().map(str::to_lowercase), // колір
        recent::KEY => |v| Some(v.to_owned()),
        _ => return None,
    };
    let entry = |l: &&'a str| (l.split_once('=').and_then(|(_, v)| id(v)).unwrap_or_else(|| l.to_string()), *l);
    Some(lines.iter().map(entry).collect())
}

fn place(list: &[Entry], id: &str) -> Option<usize> {
    list.iter().position(|e| e.0 == id)
}

/// Запис став вище за якийсь із тих, що були перед ним: в останніх файлах це означає «щойно відкрили».
fn risen(base: &[Entry], list: &[Entry], id: &str) -> bool {
    let (Some(was), Some(now)) = (place(base, id), place(list, id)) else { return false };
    list[now..].iter().any(|e| place(base, &e.0).is_some_and(|p| p < was))
}

/// Зводить список поелементно: що це вікно додало, змінило чи видалило — як у нього, решта — як у файлі.
fn merge_list<'a>(name: &str, base: &[Entry], ours: &[Entry<'a>], disk: &[Entry<'a>]) -> Vec<&'a str> {
    let by_time = name == recent::KEY;
    let lines = |list: &[Entry<'a>], id: &str| list.iter().filter(|e| e.0 == id).map(|e| e.1).collect::<Vec<_>>();
    let pick = |id: &str| {
        let (mine, theirs) = (lines(ours, id), lines(disk, id));
        let changed = !mine.iter().eq(base.iter().filter(|e| e.0 == id).map(|e| &e.1));
        // витіснений нашим новим файлом, але щойно відкритий в іншому вікні — не видалений
        let revived = by_time && mine.is_empty() && risen(base, disk, id);
        if (changed && !revived) || (by_time && risen(base, ours, id)) { mine } else { theirs }
    };
    // з останніх файлів уперед іде лише відкрите тут: повний список обрізається знизу, і свіже з файла випало б раніше за старе
    let first = ours.iter().filter(|e| !by_time || place(base, &e.0).is_none() || risen(base, ours, &e.0));
    let (mut done, mut out) = (Vec::new(), Vec::new());
    for (id, _) in first.chain(disk) {
        if !done.contains(&id) {
            done.push(id);
            out.extend(pick(id));
        }
    }
    out
}

/// Зводить зміни вікна (`base` → `ours`) з тим, що лежить у файлі. Рядки без `=` переходять у кінець.
pub fn merge(base: &str, ours: &str, disk: &str) -> Merged {
    let mut order = keys(ours);
    order.extend(keys(disk).into_iter().filter(|k| group(ours, k).is_empty()));
    let (mut lines, mut foreign) = (Vec::new(), false);
    for name in order {
        let (old, mine, theirs) = (group(base, name), group(ours, name), group(disk, name));
        if mine != old {
            let lists = (entries(name, &old), entries(name, &mine), entries(name, &theirs));
            let (Some(old), Some(own), Some(other)) = lists else {
                lines.extend(mine);
                continue;
            };
            let both = merge_list(name, &old, &own, &other);
            foreign |= both != mine;
            lines.extend(both);
            continue;
        }
        // порожня незмінена група — ключ, якого це вікно не знає
        foreign |= !mine.is_empty() && mine != theirs;
        lines.extend(theirs);
    }
    lines.extend(disk.lines().filter(|l| key(l).is_none()));
    Merged { text: lines.iter().flat_map(|l| [l, "\n"]).collect(), foreign }
}

/// У файлі з'явилися чи змінилися рядки, яких вікно в себе не має, — скажімо, перший чужий матеріал.
fn has_new(ours: &str, seen: &str, text: &str) -> bool {
    keys(text).into_iter().any(|k| group(ours, k).is_empty() && group(text, k) != group(seen, k))
}

/// Створює теку (і ті, що над нею) лише для її власника: у ній налаштування, журнал і копії креслень.
/// Теку, яка вже є, не чіпає: її права — справа людини.
pub fn private_dir(path: &Path) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path)
}

struct Found {
    text: String,
    /// Копія файла, якщо в ньому були зіпсовані знаки.
    copy: Option<PathBuf>,
}

/// None — файла немає. Зіпсований файл спершу копіюється, бо наступний запис зіпсоване вже не поверне.
fn read(path: &Path) -> Result<Option<Found>, String> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(tf!("Не вдалося прочитати налаштування «{}»: {}", path.display(), e)),
    };
    let found = match String::from_utf8(bytes) {
        Ok(text) => Found { text, copy: None },
        Err(e) => {
            let mut copy = path.as_os_str().to_owned();
            copy.push(".bak");
            let copy = PathBuf::from(copy);
            save_atomic(&copy, e.as_bytes())?;
            Found { text: String::from_utf8_lossy(e.as_bytes()).into_owned(), copy: Some(copy) }
        }
    };
    Ok(Some(found))
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    path.parent().map_or(Ok(()), private_dir).map_err(|e| e.to_string())?;
    save_atomic(path, text.as_bytes())
}

/// Файл налаштувань очима одного вікна.
pub struct Store {
    path: Option<PathBuf>,
    /// Файл не прочитався: запис затер би його типовими значеннями.
    locked: bool,
    /// Налаштування з пам'яті вікна, від яких рахуються його власні зміни.
    base: String,
    /// Файл, яким вікно його востаннє бачило. Від `base` може відрізнятися формою: «200.0» замість «200».
    seen: String,
}

impl Store {
    /// Сховище, прочитаний текст і повідомлення для людини, якщо щось не так. Без шляху нічого не читає й не пише.
    /// Розібравши текст, вікно має одразу викликати `settle`.
    pub fn open(path: Option<PathBuf>) -> (Store, String, Option<String>) {
        let (text, locked, trouble) = match path.as_deref().map_or(Ok(None), read) {
            Ok(None) => (String::new(), false, None),
            Ok(Some(Found { text, copy })) => {
                let trouble = copy.map(|c| tf!("У файлі налаштувань є зіпсовані знаки, тож прочиталося не все. Копія файла — «{}».", c.display()));
                (text, false, trouble)
            }
            Err(e) => (String::new(), true, Some(format!("{e}. {}", tr(LOCKED)))),
        };
        (Store { path, locked, base: text.clone(), seen: text.clone() }, text, trouble)
    }

    #[cfg(test)]
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Каже, як вікно саме записує щойно прочитане. Без цього типове значення чи інша форма числа
    /// здалися б зміною людини й затерли б чуже.
    pub fn settle(&mut self, ours: &str) {
        self.base = ours.to_owned();
    }

    /// Дописує у файл зміни цього вікна. Some — інше вікно теж щось змінило: перечитати налаштування з цього тексту
    /// й викликати `settle`. Після помилки зміни лишаються незаписаними й підуть у файл наступного разу.
    pub fn save(&mut self, ours: &str) -> Result<Option<String>, String> {
        let Some(path) = self.path.as_deref().filter(|_| !self.locked) else { return Ok(None) };
        let found = read(path)?.map(|f| f.text);
        // файл зник, поки вікно працювало, — відновлюємо його, а не скидаємо все до типового
        let disk = found.as_deref().unwrap_or(&self.seen);
        let merged = merge(&self.base, ours, disk);
        if found.as_deref().unwrap_or_default() != merged.text {
            write(path, &merged.text)?;
        }
        // сама лише інша форма запису — не новина, інакше вікно перечитувало б налаштування щоразу
        let news = disk != self.seen && (merged.foreign || has_new(ours, &self.seen, &merged.text));
        self.base = ours.to_owned();
        self.seen.clone_from(&merged.text);
        Ok(news.then_some(merged.text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Власна тека тесту; прибирається, навіть якщо тест упав.
    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Dir {
            let dir = std::env::temp_dir().join(format!("rizak-settings-{}-{name}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            Dir(dir)
        }
        fn file(&self) -> PathBuf {
            self.0.join("settings.txt")
        }
        fn put(&self, text: &str) {
            fs::write(self.file(), text).unwrap();
        }
        fn text(&self) -> String {
            fs::read_to_string(self.file()).unwrap()
        }
        /// Вікно, яке прочитало файл і має в пам'яті `ours`.
        fn window(&self, ours: &str) -> Store {
            let (mut s, _, trouble) = Store::open(Some(self.file()));
            assert_eq!(trouble, None);
            s.settle(ours);
            s
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn merged(base: &str, ours: &str, disk: &str) -> (String, bool) {
        let m = merge(base, ours, disk);
        (m.text, m.foreign)
    }

    #[test]
    fn merge_takes_own_changes_and_foreign_rest() {
        let yes = |text: &str| (text.to_owned(), true);
        let no = |text: &str| (text.to_owned(), false);
        assert_eq!(merged("", "", ""), no(""));
        assert_eq!(merged("a=1\nb=1\n", "a=2\nb=1\n", "a=1\nb=1\n"), no("a=2\nb=1\n"));
        assert_eq!(merged("a=1\nb=1\n", "a=2\nb=1\n", "b=3\na=1\n"), yes("a=2\nb=3\n"), "порядок — з ours");
        assert_eq!(merged("a=1\n", "a=2\n", "a=3\n"), no("a=2\n"), "ту саму групу виграє останній запис");
        assert_eq!(merged("m=1\nm=2\na=1\n", "a=1\n", "m=1\na=1\nm=2\n"), no("a=1\n"), "спорожнене зникає");
        assert_eq!(merged("m=1\nm=2\n", "m=2\nm=1\n", "m=1\nm=2\n"), no("m=2\nm=1\n"), "порядок рядків — теж зміна");
        assert_eq!(merged("m=1\na=1\n", "m=1\na=1\n", "a=1\n"), yes("a=1\n"), "чуже видалення діє");
    }

    #[test]
    fn merge_keeps_unknown_lines() {
        let disk = "# примітка\nnew=x = y\r\n\n a = 1\nnew=z";
        assert_eq!(merged("a=1\n", "a=2\n", disk), ("a=2\nnew=x = y\nnew=z\n# примітка\n\n".into(), false));
        assert_eq!(merged("a=1\n", "a=1\n", disk), (" a = 1\nnew=x = y\nnew=z\n# примітка\n\n".into(), true));
        let once = merge("a=1\n", "a=2\n", disk).text;
        assert_eq!(merge("a=2\n", "a=2\n", &once).text, once, "удруге нічого не рухається");
    }

    #[test]
    fn both_windows_keep_their_changes() {
        let dir = Dir::new("two");
        dir.put("desk=1\nkey=1\n");
        let (mut a, mut b) = (dir.window("desk=1\nkey=1\n"), dir.window("desk=1\nkey=1\n"));
        assert_eq!(a.save("desk=2\nkey=1\n"), Ok(None));
        let news = "desk=2\nkey=5\n";
        assert_eq!(b.save("desk=1\nkey=5\n"), Ok(Some(news.into())), "вікно дізнається про чуже поле");
        b.settle(news);
        assert_eq!(dir.text(), news);
        // а перечитавши, далі пише лише своє
        assert_eq!(a.save("desk=2\nkey=1\n"), Ok(Some(news.into())));
        a.settle(news);
        assert_eq!((a.save(news), b.save(news)), (Ok(None), Ok(None)));
        // ту саму групу змінили обидва — лишається останній запис
        assert_eq!((a.save("desk=3\nkey=5\n"), b.save("desk=4\nkey=5\n")), (Ok(None), Ok(None)));
        assert_eq!(dir.text(), "desk=4\nkey=5\n");
    }

    #[test]
    fn idle_window_changes_nothing() {
        let dir = Dir::new("idle");
        // інша форма, інший порядок, зіпсоване, незнайоме й пропущене (leads) значення
        let text = "key=zz\ndesk=200.0\nfuture=1\n";
        dir.put(text);
        let ours = "desk=200\nkey=88\nleads=0\n";
        let mut w = dir.window(ours);
        assert_eq!(w.save(ours), Ok(None), "інша форма — не чужа зміна");
        assert_eq!(dir.text(), "desk=200.0\nkey=zz\nfuture=1\n");
        dir.put("desk=300\nkey=zz\nfuture=2\n");
        assert_eq!(w.save(ours), Ok(Some("desk=300\nkey=zz\nfuture=2\n".into())));
        // навіть якщо вікно новин не перечитало, чужого воно не затирає
        assert_eq!(w.save(ours), Ok(None));
        assert_eq!(w.save("desk=200\nkey=88\nleads=7\n"), Ok(None));
        assert_eq!(dir.text(), "desk=300\nkey=zz\nleads=7\nfuture=2\n");
    }

    #[test]
    fn lists_grow_and_vanish() {
        let dir = Dir::new("lists");
        dir.put("desk=1\n");
        let (mut a, mut b) = (dir.window("desk=1\n"), dir.window("desk=1\n"));
        let both = "desk=1\nown=Дуб\nown=Бук\n";
        assert_eq!(a.save(both), Ok(None));
        assert_eq!(b.save("desk=1\n"), Ok(Some(both.into())), "перші чужі матеріали теж новина");
        b.settle(both);
        assert_eq!(b.save("desk=1\n"), Ok(None));
        assert_eq!(dir.text(), "desk=1\n", "видалені справді зникли");
        assert_eq!(a.save(both), Ok(Some("desk=1\n".into())));
    }

    #[test]
    fn missing_file_is_created_on_first_change() {
        let dir = Dir::new("missing");
        let file = dir.0.join("вкладена").join("settings.txt");
        let (mut s, text, trouble) = Store::open(Some(file.clone()));
        assert_eq!((text.as_str(), trouble, s.path()), ("", None, Some(file.as_path())));
        s.settle("desk=1\nkey=1\n");
        assert_eq!(s.save("desk=1\nkey=1\n"), Ok(None));
        assert!(!file.exists(), "нема змін — нема файла");
        assert_eq!(s.save("desk=2\nkey=1\n"), Ok(None));
        assert_eq!(fs::read_to_string(&file).unwrap(), "desk=2\n");
    }

    #[test]
    fn vanished_file_is_restored() {
        let dir = Dir::new("vanished");
        dir.put("desk=5\nkey=1\nfuture=1\n");
        let mut w = dir.window("desk=5\nkey=1\n");
        fs::remove_file(dir.file()).unwrap();
        assert_eq!(w.save("desk=5\nkey=2\n"), Ok(None));
        assert_eq!(dir.text(), "desk=5\nkey=2\nfuture=1\n");
    }

    #[test]
    fn unreadable_file_is_left_alone() {
        let dir = Dir::new("unreadable");
        fs::create_dir(dir.file()).unwrap();
        let (mut s, text, trouble) = Store::open(Some(dir.file()));
        assert!(text.is_empty() && trouble.is_some_and(|t| t.contains("settings.txt") && t.ends_with(LOCKED)));
        s.settle("desk=1\n");
        // навіть коли файл згодом ожив: що в ньому було, вікно не знає
        fs::remove_dir(dir.file()).unwrap();
        dir.put("desk=7\n");
        assert_eq!(s.save("desk=2\n"), Ok(None));
        assert_eq!(dir.text(), "desk=7\n");
    }

    #[test]
    fn failed_save_is_repeated_later() {
        let dir = Dir::new("failed");
        dir.put("desk=1\n");
        let mut w = dir.window("desk=1\n");
        fs::remove_file(dir.file()).unwrap();
        fs::create_dir(dir.file()).unwrap();
        assert!(w.save("desk=2\n").is_err_and(|e| e.contains("settings.txt")));
        fs::remove_dir(dir.file()).unwrap();
        dir.put("desk=1\n");
        assert_eq!(w.save("desk=2\n"), Ok(None));
        assert_eq!(dir.text(), "desk=2\n");
    }

    #[test]
    fn broken_bytes_are_copied_first() {
        let dir = Dir::new("bytes");
        let bytes = b"desk=5\nown=\xff\xfe\n";
        fs::write(dir.file(), bytes).unwrap();
        let (mut s, text, trouble) = Store::open(Some(dir.file()));
        assert!(text.starts_with("desk=5\nown=") && trouble.is_some_and(|t| t.contains("settings.txt.bak")));
        s.settle("desk=5\n");
        assert_eq!(s.save("desk=6\n"), Ok(None));
        assert!(dir.text().starts_with("desk=6\nown="));
        assert_eq!(fs::read(dir.0.join("settings.txt.bak")).unwrap(), bytes);
    }

    #[test]
    fn without_copy_broken_file_is_not_written() {
        let dir = Dir::new("nocopy");
        fs::write(dir.file(), b"desk=\xff\n").unwrap();
        fs::create_dir(dir.0.join("settings.txt.bak")).unwrap();
        let (mut s, text, trouble) = Store::open(Some(dir.file()));
        assert!(text.is_empty() && trouble.is_some_and(|t| t.ends_with(LOCKED)));
        assert_eq!(s.save("desk=6\n"), Ok(None));
        assert_eq!(fs::read(dir.file()).unwrap(), b"desk=\xff\n");
    }

    #[test]
    fn without_path_nothing_happens() {
        let (mut s, text, trouble) = Store::open(None);
        assert_eq!((text.as_str(), trouble, s.path()), ("", None, None));
        assert_eq!(s.save("desk=2\n"), Ok(None));
    }

    /// Два вікна з однаковим початком: A пише своє, за ним B своє. Віддає файл і те, що B має перечитати.
    fn race(name: &str, base: &str, a: &str, b: &str) -> (String, Option<String>) {
        let dir = Dir::new(name);
        dir.put(base);
        let (mut first, mut second) = (dir.window(base), dir.window(base));
        assert_eq!(first.save(a), Ok(None));
        let news = second.save(b).unwrap();
        (dir.text(), news)
    }

    #[test]
    fn both_windows_add_to_a_list() {
        let (oak, beech) = ("own_material=60/20/1 // // Дуб\n", "own_material=50/10/2 // // Бук\n");
        let (big, small) = ("own_machine=1350 1000 Великий\n", "own_machine=400 300 Малий\n");
        for (i, (base, a, b)) in [
            ("material=\n", oak, beech),
            ("material=\nown_material=// // // Акрил\n", oak, beech),
            ("machine=\n", big, small),
            ("job=ff0000 cut\n", "job=00ff00 score\n", "job=0000ff engrave\n"),
            ("turn=ff0000 1\n", "turn=00ff00 2\n", "turn=0000ff -\n"),
            ("skip=ff0000\n", "skip=00ff00\n", "skip=0000ff\n"),
        ]
        .into_iter()
        .enumerate()
        {
            let all = format!("{base}{b}{a}");
            assert_eq!(race(&format!("add{i}"), base, &format!("{base}{a}"), &format!("{base}{b}")), (all.clone(), Some(all)));
        }
    }

    #[test]
    fn added_entry_survives_in_both_windows() {
        let dir = Dir::new("memory");
        dir.put("material=\n");
        let (mut a, mut b) = (dir.window("material=\n"), dir.window("material=\n"));
        let oak = "material=\nown_material=60/20/1 // // Дуб\n";
        assert_eq!(a.save(oak), Ok(None));
        let both = "material=\nown_material=50/10/2 // // Бук\nown_material=60/20/1 // // Дуб\n";
        assert_eq!(b.save("material=\nown_material=50/10/2 // // Бук\n"), Ok(Some(both.into())));
        b.settle(both);
        assert_eq!(a.save(oak), Ok(Some(both.into())), "перше вікно дізнається про «Бук» і не губить «Дуб»");
        a.settle(both);
        assert_eq!((a.save(both), b.save(both)), (Ok(None), Ok(None)));
        // видалене одним вікном друге не повертає, навіть додаючи своє
        let beech = "material=\nown_material=50/10/2 // // Бук\n";
        assert_eq!(a.save(beech), Ok(None));
        let more = "material=\nown_material=50/10/2 // // Бук\nown_material=// // // Акрил\n";
        assert_eq!(b.save(&format!("{both}own_material=// // // Акрил\n")), Ok(Some(more.into())));
        assert_eq!(dir.text(), more);
    }

    #[test]
    fn list_entries_change_apart() {
        let list = |oak: &str, beech: &str| format!("own_material={oak} // // Дуб\nown_material={beech} // // Бук\n");
        let (base, both) = (list("1/1/1", "1/1/1"), list("2/2/2", "3/3/3"));
        assert_eq!(race("apart", &base, &list("2/2/2", "1/1/1"), &list("1/1/1", "3/3/3")), (both.clone(), Some(both)));
        let last = list("3/3/3", "1/1/1");
        assert_eq!(race("same", &base, &list("2/2/2", "1/1/1"), &last), (last, None), "змінений обома — останній запис");
        let beech = "own_material=1/1/1 // // Бук\n";
        assert_eq!(race("gone", &base, &list("2/2/2", "1/1/1"), beech), (beech.into(), None), "видалене зникає");
        assert_eq!(race("kept", &base, beech, &list("2/2/2", "1/1/1")).0, list("2/2/2", "1/1/1"), "змінене тут, видалене там — лишається");
        // назви матеріалів різняться не літерами, станків — і літерами
        assert_eq!(merged("", "own_material=1/1/1 // // дуб\n", "own_material=2/2/2 // // Дуб\n").0, "own_material=1/1/1 // // дуб\n");
        assert_eq!(merged("", "own_machine=1 1 а\n", "own_machine=2 2 А\n").0, "own_machine=1 1 а\nown_machine=2 2 А\n");
    }

    #[test]
    fn unreadable_entries_stay() {
        let disk = "own_material=зле\n own_material = 65.5/20/2 // //  Дуб \nown_machine=5\n";
        let base = "own_material=65,5/20/2 // // Дуб\n";
        let (text, _) = merged(base, &format!("{base}own_material=1/1/1 // // Бук\n"), disk);
        assert_eq!(text, " own_material = 65.5/20/2 // //  Дуб \nown_material=1/1/1 // // Бук\nown_material=зле\nown_machine=5\n");
        assert_eq!(merged(base, "", disk).0, "own_material=зле\nown_machine=5\n");
    }

    #[test]
    fn recent_files_of_both_windows() {
        let list = |names: &[&str]| names.iter().map(|n| format!("recent=/{n}\n")).collect::<String>();
        let base = list(&["1", "2", "3"]);
        // список повний: із трьох один випадає, тож свіже з іншого вікна має стояти перед старим
        let both = list(&["b", "a", "1", "2"]);
        assert_eq!(race("recent", &base, &list(&["a", "1", "2"]), &list(&["b", "1", "2"])), (both.clone(), Some(both)));
        assert_eq!(merged(&base, &list(&["3", "1", "2"]), &list(&["a", "1", "2"])).0, list(&["3", "a", "1", "2"]), "щойно відкритий не губиться");
        assert_eq!(merged(&base, &list(&["a", "1", "2"]), &list(&["3", "1", "2"])).0, list(&["a", "3", "1", "2"]), "і відкритий там — теж");
        assert_eq!(merged(&base, &list(&["1", "3"]), &list(&["a", "1", "2", "3"])).0, list(&["a", "1", "3"]), "забутий не повертається");
        assert_eq!(merged(&base, &list(&["2", "1", "3"]), &base), (list(&["2", "1", "3"]), false));
        assert_eq!(merged("", "recent=/a \n", "recent=/a\n").0, "recent=/a \nrecent=/a\n", "пробіл — частина назви");
    }
}
