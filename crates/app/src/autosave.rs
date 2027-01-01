//! Копія незбереженого креслення для відновлення після збою.
//!
//! Кожне вікно має в теці `recovery` власну підтеку: `lock` — файл, який вікно тримає заблокованим, поки живе,
//! і `copy` — сама копія. Вільний замок означає, що вікно зникло й не прибрало за собою.
//! Прибирання — лише явними викликами, а не в `Drop`: він виконується й під час паніки, коли копія найпотрібніша.
use crate::app::{App, Slot};
use crate::dialogs::modal;
use crate::opened::Opened;
use crate::text::{count, file_name};
use crate::theme;
use eframe::egui::{self, RichText};
use rizak_core::{Document, tf, tr};
use rizak_formats::native::{MAX_BYTES, escape, read_native, unescape, write_native};
use rizak_formats::{Report, save_atomic};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Тека копій; лежить поруч із файлом налаштувань.
const FOLDER: &str = "recovery";
const LOCK: &str = "lock";
const COPY: &str = "copy";
/// Недописані файли save_atomic.
const TEMP: &str = ".tmp";
/// Перший рядок копії: звідки креслення.
const NEW: &str = "new";
const FROM: &str = "file ";
/// Найдовший перший рядок разом із його кінцем, байтів.
const MAX_HEAD: u64 = 64 * 1024;
/// Найменше між копіями.
const INTERVAL: Duration = Duration::from_secs(60);
/// Як часто дивитися, чи копію вже записано.
const POLL: Duration = Duration::from_millis(250);
/// Скільки разів пробувати зайняти підтеку.
const CLAIMS: usize = 8;

/// Підтека одного вікна. Замок відпускає сама система, навіть якщо програму вбито.
struct Place {
    dir: PathBuf,
    lock: File,
}

impl Place {
    /// None — підтеку тримає живе вікно або її щойно прибрали.
    fn take(dir: PathBuf) -> io::Result<Option<Place>> {
        let path = dir.join(LOCK);
        let lock = OpenOptions::new().write(true).create(true).truncate(false).open(&path)?;
        match lock.try_lock() {
            // між відкриттям і блокуванням файл могло прибрати інше вікно: такий замок уже нічого не береже
            Ok(()) => Ok(path.exists().then_some(Place { dir, lock })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(e),
        }
    }

    fn claim(root: &Path) -> io::Result<Place> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        crate::settings::private_dir(root)?;
        for _ in 0..CLAIMS {
            // самого номера процесу замало: у Flatpak він у всіх вікон однаковий
            let time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
            let dir = root.join(format!("{}-{time}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            match fs::create_dir(&dir).and_then(|()| Place::take(dir.clone())) {
                Ok(Some(place)) => return Ok(place),
                Ok(None) => {}
                Err(e) if matches!(e.kind(), ErrorKind::AlreadyExists | ErrorKind::NotFound) => {}
                Err(e) => {
                    // інакше кожна невдала спроба лишала б по теці
                    let _ = fs::remove_file(dir.join(LOCK));
                    let _ = fs::remove_dir(&dir);
                    return Err(e);
                }
            }
        }
        Err(io::Error::other(tr("не вдалося зайняти теку")))
    }

    fn copy(&self) -> PathBuf {
        self.dir.join(COPY)
    }

    /// Замок — останнім: якщо щось завадить, копія лишиться цілою знахідкою для наступного запуску.
    fn erase(self) -> Result<(), String> {
        let fail = |e: io::Error| tf!("Не вдалося видалити копію «{}»: {}", self.dir.display(), e);
        for entry in fs::read_dir(&self.dir).map_err(fail)? {
            let entry = entry.map_err(fail)?;
            let name = entry.file_name();
            if name == COPY || name.to_string_lossy().ends_with(TEMP) {
                fs::remove_file(entry.path()).map_err(fail)?;
            }
        }
        fs::remove_file(self.dir.join(LOCK)).map_err(fail)?;
        drop(self.lock); // Windows прибирає файл лише після закриття
        let _ = fs::remove_dir(&self.dir); // порожня тека не заважає, її прибере наступний запуск
        Ok(())
    }
}

/// Копія вікна, якого вже немає. Поки про неї питаємо, замок тримаємо ми, щоб друге вікно не спитало про те саме.
struct Orphan {
    place: Place,
    /// None — нове креслення.
    path: Option<PathBuf>,
    made: SystemTime,
    /// Чому копію не вдалося прочитати.
    broken: Option<String>,
}

impl Orphan {
    /// None — копії там немає, сама підтека.
    fn find(place: Place) -> Result<Orphan, Place> {
        let Ok(about) = fs::symlink_metadata(place.copy()) else { return Err(place) };
        let (path, broken) = match read_head(&place.copy()) {
            Ok(path) => (path, None),
            Err(e) => (None, Some(e)),
        };
        Ok(Orphan { place, path, made: about.modified().unwrap_or(UNIX_EPOCH), broken })
    }

    fn name(&self) -> String {
        self.path.as_deref().map_or(tr("Нове креслення").into(), file_name)
    }
}

fn read(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let mut bytes = vec![];
    File::open(path).and_then(|f| f.take(limit).read_to_end(&mut bytes)).map_err(|e| e.to_string())?;
    Ok(bytes)
}

fn head(path: Option<&Path>) -> String {
    let Some(path) = path else { return format!("{NEW}\n") };
    // після перезапуску поточна тека може бути іншою
    let path = std::path::absolute(path).unwrap_or(path.to_owned());
    format!("{FROM}{}\n", escape(&path.to_string_lossy()))
}

/// Звідки креслення і де в копії починається воно саме.
fn split_head(bytes: &[u8]) -> Result<(Option<PathBuf>, &[u8]), String> {
    let end = bytes.iter().take(MAX_HEAD as usize).position(|b| *b == b'\n');
    let line = end.and_then(|end| std::str::from_utf8(&bytes[..end]).ok());
    let path = match line {
        Some(NEW) => Some(None),
        Some(line) => line.strip_prefix(FROM).and_then(unescape).map(|p| Some(p.into())),
        None => None,
    };
    path.zip(end).map(|(path, end)| (path, &bytes[end + 1..])).ok_or(tr("Початок копії зіпсовано.").into())
}

fn read_head(copy: &Path) -> Result<Option<PathBuf>, String> {
    split_head(&read(copy, MAX_HEAD)?).map(|(path, _)| path)
}

fn write_copy(to: &Path, head: String, state: &State, report: &Report) -> Result<(), String> {
    let doc = write_native(&state.doc, &state.visible, report);
    if doc.len() > MAX_BYTES {
        return Err(tr("Креслення завелике.").into());
    }
    save_atomic(to, &[head.as_bytes(), &doc].concat())
}

/// Що людина бачить на полі. Видимість шарів живе поза документом, тож він сам про її зміну не скаже.
struct State {
    doc: Arc<Document>,
    visible: Vec<bool>,
}

struct Writing {
    state: Arc<State>,
    job: JoinHandle<Result<(), String>>,
    /// Поки писали, креслення зберегли або замінили іншим.
    unneeded: bool,
}

pub struct Restored {
    /// Файл, з якого було креслення; None — нове.
    pub path: Option<PathBuf>,
    pub doc: Document,
    /// Що не перенесено під час відкриття файла.
    pub report: Report,
}

/// Без теки (у тестах) нічого не читає й не пише.
#[derive(Default)]
pub struct Autosave {
    root: Option<PathBuf>,
    place: Option<Place>,
    writing: Option<Writing>,
    /// Стан креслення в останній копії.
    copied: Option<Arc<State>>,
    /// Коли почали останню копію; None — копії немає, і першу зміну пишемо одразу.
    started: Option<Instant>,
    /// Від найновішої.
    orphans: Vec<Orphan>,
    /// Вікно з запитанням відкрите.
    asking: bool,
    trouble: Option<String>,
    /// Про невдалий запис уже сказано: щохвилинне нагадування лише заважало б.
    complained: bool,
}

impl Autosave {
    /// Копії — поруч із файлом налаштувань.
    pub fn beside(settings: Option<PathBuf>) -> Autosave {
        Autosave::new(settings.map(|p| p.with_file_name(FOLDER)))
    }

    pub fn new(root: Option<PathBuf>) -> Autosave {
        let mut orphans = vec![];
        for entry in root.iter().filter_map(|r| fs::read_dir(r).ok()).flatten().flatten() {
            if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            // де замки не працюють, не відрізнити покинуту копію від живої, тож не чіпаємо
            let Ok(Some(place)) = Place::take(entry.path()) else { continue };
            match Orphan::find(place) {
                Ok(orphan) => orphans.push(orphan),
                Err(place) => drop(place.erase()),
            }
        }
        orphans.sort_by_key(|o| std::cmp::Reverse(o.made));
        Autosave { root, orphans, ..Default::default() }
    }

    /// Стежить за кресленням: пише копію незбереженого, прибирає непотрібну. Кликати щокадру.
    /// Повертає, через скільки покликати знову.
    pub fn tick(&mut self, current: Option<&Opened>, now: Instant) -> Option<Duration> {
        self.root.as_ref()?;
        if self.writing.as_ref().is_some_and(|w| w.job.is_finished()) {
            self.collect();
        }
        let unsaved = current.filter(|o| o.dirty());
        if let Some(w) = &mut self.writing {
            w.unneeded |= unsaved.is_none();
            return Some(POLL);
        }
        let Some(o) = unsaved else {
            self.clear();
            return None;
        };
        if self.copied.as_ref().is_some_and(|c| Arc::ptr_eq(&c.doc, o.doc()) && c.visible == o.visible) {
            return None;
        }
        let wait = self.started.map_or(Duration::ZERO, |s| INTERVAL.saturating_sub(now.saturating_duration_since(s)));
        if !wait.is_zero() {
            return Some(wait);
        }
        self.started = Some(now);
        match self.write(o) {
            Ok(()) => Some(POLL),
            Err(e) => {
                self.complain(&e.to_string());
                Some(INTERVAL)
            }
        }
    }

    fn write(&mut self, o: &Opened) -> io::Result<()> {
        let place = match (self.place.take(), &self.root) {
            (Some(place), _) => place,
            (None, Some(root)) => Place::claim(root)?,
            (None, None) => return Ok(()),
        };
        let (to, head, report) = (place.copy(), head(o.saved_to.as_deref().or(o.path.as_deref())), o.report.clone());
        let state = Arc::new(State { doc: o.doc().clone(), visible: o.visible.clone() });
        let source = state.clone();
        self.place = Some(place);
        let lang = rizak_core::lang();
        let job = std::thread::Builder::new().spawn(move || {
            // повідомлення про невдалий запис — тією ж мовою, що й вікно
            rizak_core::set_lang(lang);
            write_copy(&to, head, &source, &report)
        })?;
        self.writing = Some(Writing { state, job, unneeded: false });
        Ok(())
    }

    /// Підсумок запису; якщо він ще триває — чекає.
    fn collect(&mut self) {
        let Some(w) = self.writing.take() else { return };
        match w.job.join().unwrap_or_else(|_| Err(tr("внутрішня помилка").into())) {
            Ok(()) => self.copied = Some(w.state),
            Err(e) => self.complain(&e),
        }
        if w.unneeded {
            self.clear();
        }
    }

    fn clear(&mut self) {
        (self.copied, self.started) = (None, None);
        if let Some(Err(e)) = self.place.take().map(Place::erase) {
            self.complain(&e);
        }
    }

    /// Копія більше не потрібна: вікно закривають зі згоди людини. Чекає на запис, щоб він не лишив копії по собі.
    pub fn finish(&mut self) {
        self.collect();
        self.clear();
    }

    fn complain(&mut self, e: &str) {
        if !std::mem::replace(&mut self.complained, true) {
            self.trouble = Some(tf!("Копія для відновлення після збою не працює: {}", e));
        }
    }

    /// Що сказати людині; кожне — один раз.
    pub fn trouble(&mut self) -> Option<String> {
        self.trouble.take()
    }

    pub fn asking(&self) -> bool {
        self.asking
    }

    /// Найновіша знайдена копія. Вона стає копією цього вікна, тож збій і до першого власного запису нічого не забере.
    fn restore(&mut self) -> Option<Restored> {
        let orphan = self.orphans.first_mut()?;
        let doc = read(&orphan.place.copy(), MAX_BYTES as u64 + MAX_HEAD).and_then(|bytes| split_head(&bytes).and_then(|(_, doc)| read_native(doc)));
        match doc {
            Ok((doc, report)) => {
                self.finish();
                let Orphan { place, path, .. } = self.orphans.remove(0);
                self.place = Some(place);
                self.asking = false;
                Some(Restored { path, doc, report })
            }
            Err(e) => {
                orphan.broken = Some(e);
                None
            }
        }
    }

    fn discard(&mut self) {
        if let Some(Err(e)) = self.skip().map(|o| o.place.erase()) {
            self.trouble = Some(e);
        }
    }

    /// Лишає копію наступному запуску: замок відпускається разом із нею.
    fn skip(&mut self) -> Option<Orphan> {
        let orphan = (!self.orphans.is_empty()).then(|| self.orphans.remove(0));
        self.asking = !self.orphans.is_empty();
        orphan
    }
}

/// Скільки часу минуло, приблизно.
fn ago(passed: Duration) -> String {
    let minutes = passed.as_secs() / 60;
    match minutes {
        0 => tr("щойно").into(),
        1..60 => tf!("{} хв тому", minutes),
        60..1440 => tf!("{} год тому", minutes / 60),
        _ => tf!("{} тому", count((minutes / 1440) as usize, ["день", "дні", "днів"])),
    }
}

enum Answer {
    Restore,
    Discard,
    Later,
}

impl App {
    /// Щокадру: копія незбереженого.
    pub fn keep_copy(&mut self, ctx: &egui::Context) {
        if let Some(wait) = self.autosave.tick(self.opened.as_ref(), Instant::now()) {
            ctx.request_repaint_after(wait);
        }
        if self.error.is_none() {
            self.error = self.autosave.trouble();
        }
    }

    /// Вікно закривається. agreed — людина погодилася втратити незбережене; без цього (обірвався сеанс) копія лишається.
    pub fn end_copy(&mut self, agreed: bool) {
        if agreed || !self.opened.as_ref().is_some_and(Opened::dirty) {
            self.autosave.finish();
        }
    }

    /// Запитати про знайдені копії, коли це нікому не заважає: відновлення замінює відкрите креслення,
    /// а файл, що саме читається, замінив би відновлене. Кликати, коли інших вікон немає.
    pub fn offer_recovery(&mut self) {
        let free = !self.runs(Slot::File) && !self.opened.as_ref().is_some_and(Opened::dirty);
        self.autosave.asking = free && !self.autosave.orphans.is_empty();
    }

    pub fn ask_recover(&mut self, ctx: &egui::Context) {
        let Some(orphan) = self.autosave.orphans.first().filter(|_| self.autosave.asking) else { return };
        let passed = SystemTime::now().duration_since(orphan.made).unwrap_or_default();
        let title = if orphan.broken.is_some() { tr("Копію не вдалося прочитати") } else { tr("Відновити незбережене?") };
        let (answer, close) = modal(ctx, "recover", title, |ui| {
            ui.label(RichText::new(orphan.name()).strong());
            ui.label(RichText::new(tf!("Копія: {}", ago(passed))).color(theme::of(ui).weak));
            if let Some(e) = &orphan.broken {
                ui.label(e);
            }
            ui.horizontal(|ui| {
                let restore = orphan.broken.is_none() && self.primary(ui, tr("Відновити"), true);
                let discard = ui.button(tr("Видалити копію")).clicked();
                let later = ui.button(tr("Пізніше")).clicked();
                [(restore, Answer::Restore), (discard, Answer::Discard), (later, Answer::Later)].into_iter().find(|a| a.0).map(|a| a.1)
            })
            .inner
        });
        match answer {
            Some(Answer::Restore) => {
                if let Some(r) = self.autosave.restore() {
                    self.canvas.cancel();
                    self.opened = Some(Opened::recovered(r.path, r.doc, r.report));
                }
            }
            Some(Answer::Discard) => self.autosave.discard(),
            Some(Answer::Later) => drop(self.autosave.skip()),
            None if close => drop(self.autosave.skip()),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{Ask, Cmd, Next};
    use crate::opened::tests::opened;
    use crate::testing::{CTRL, NONE, Window};
    use eframe::egui::Key;
    use rizak_core::{Object, Shape, pt};
    use rizak_formats::{Format, Level};
    use std::panic::{AssertUnwindSafe, catch_unwind};

    /// Тимчасова тека копій; прибирає за собою й тоді, коли тест не пройшов.
    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Temp {
            let root = std::env::temp_dir().join(format!("rizak-autosave-{}-{name}", std::process::id()));
            fs::create_dir_all(&root).unwrap();
            Temp(root)
        }
        fn start(&self) -> Autosave {
            Autosave::new(Some(self.0.clone()))
        }
        /// Вікно, яке знайшло копії.
        fn window(&self, o: Opened) -> Window {
            let mut w = Window::with(o);
            w.app.autosave = self.start();
            w.frame(vec![]);
            w
        }
        fn folders(&self) -> usize {
            fs::read_dir(&self.0).unwrap().count()
        }
        /// Копія вікна, що зникло.
        fn leave(&self, o: &Opened) {
            let mut a = self.start();
            a.orphans.clear();
            write(&mut a, o, Instant::now());
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn write(a: &mut Autosave, o: &Opened, now: Instant) {
        assert_eq!(a.tick(Some(o), now), Some(POLL));
        a.collect();
        assert_eq!(a.tick(Some(o), now), None, "{:?}", a.trouble);
    }

    fn grouped(x: f64) -> Document {
        let mut d = Document::default();
        let layer = d.layer("Різ = 1");
        d.objects = (0..3).map(|i| Object { layer, shape: Shape::Circle { c: pt(x, 50.0 * i as f64), r: 10.0 }, groups: vec![1, 7] }).collect();
        d
    }

    /// Незбережене креслення з кіл.
    fn unsaved(x: f64, path: Option<&str>) -> Opened {
        Opened::recovered(path.map(Into::into), grouped(x), Report::default())
    }

    #[test]
    fn nothing_happens_without_a_folder() {
        let mut a = Autosave::default();
        assert_eq!(a.tick(Some(&unsaved(0.0, None)), Instant::now()), None);
        a.finish();
        assert!(a.place.is_none() && a.writing.is_none() && a.trouble().is_none());
    }

    #[test]
    fn copy_waits_for_the_interval() {
        let t = Temp::new("interval");
        let (mut a, now) = (t.start(), Instant::now());
        let (first, mut second) = (unsaved(0.0, None), unsaved(1.0, None));
        assert_eq!(a.tick(Some(&opened()), now), None);
        assert_eq!(t.folders(), 0, "збережене не копіюємо");
        write(&mut a, &first, now);
        let copy = a.place.as_ref().unwrap().copy();
        let old = fs::read(&copy).unwrap();
        let later = now + INTERVAL / 3;
        assert_eq!(a.tick(Some(&second), later), Some(INTERVAL - INTERVAL / 3));
        assert!(a.writing.is_none());
        write(&mut a, &second, now + INTERVAL);
        assert_ne!(fs::read(&copy).unwrap(), old);
        assert_eq!(a.tick(Some(&second), now + INTERVAL * 9), None, "те саме вдруге не пишемо");
        second.show_layers(|_, _| false);
        write(&mut a, &second, now + INTERVAL * 9);
        second.saved = second.doc().clone();
        assert_eq!(a.tick(Some(&second), now + INTERVAL * 9), None);
        assert_eq!(t.folders(), 0, "збережене прибираємо");
    }

    #[test]
    fn saved_while_copying() {
        let t = Temp::new("busy");
        let (mut a, now, doc) = (t.start(), Instant::now(), unsaved(0.0, None));
        a.tick(Some(&doc), now);
        a.writing.as_mut().unwrap().unneeded = true;
        a.collect();
        assert!(t.folders() == 0 && a.copied.is_none());
        // закриття чекає на запис
        a.tick(Some(&doc), now);
        assert!(a.writing.is_some(), "після збереження — одразу");
        a.finish();
        assert_eq!(t.folders(), 0);
    }

    #[test]
    fn only_dead_windows_leave_orphans() {
        let t = Temp::new("orphans");
        let (mut alive, doc) = (t.start(), unsaved(0.0, Some("/тека/два\nрядки.dxf")));
        write(&mut alive, &doc, Instant::now());
        assert!(t.start().orphans.is_empty(), "живе вікно не чіпаємо");
        drop(alive);
        let mut next = t.start();
        // на Windows до шляху додається диск
        assert_eq!(next.orphans[0].path, std::path::absolute("/тека/два\nрядки.dxf").ok());
        assert!(t.start().orphans.is_empty(), "двоє не питають про те саме");
        next.skip();
        let mut next = t.start();
        let r = next.restore().unwrap();
        assert_eq!(r.doc, **doc.doc());
        assert!(t.start().orphans.is_empty());
        drop(next);
        assert_eq!(t.start().orphans.len(), 1, "збій після відновлення, до нової копії");
        t.start().discard();
        assert_eq!(t.folders(), 0);
    }

    #[test]
    fn panic_keeps_the_copy() {
        let t = Temp::new("panic");
        let mut a = t.start();
        write(&mut a, &unsaved(0.0, None), Instant::now());
        let crash = catch_unwind(AssertUnwindSafe(move || {
            let _a = a;
            std::panic::resume_unwind(Box::new("збій"));
        }));
        assert!(crash.is_err() && t.start().orphans.len() == 1);
    }

    #[test]
    fn leftovers_and_broken_copies() {
        let t = Temp::new("broken");
        let put = |name: &str, files: &[(&str, &[u8])]| {
            fs::create_dir(t.0.join(name)).unwrap();
            for (file, bytes) in files {
                fs::write(t.0.join(name).join(file), bytes).unwrap();
            }
        };
        put("порожня", &[]);
        put("замок", &[(LOCK, b""), (".rizak-1-0.tmp", b"x")]);
        fs::write(t.0.join("чужий файл"), "x").unwrap();
        assert!(t.start().orphans.is_empty() && t.folders() == 1, "лишився тільки чужий файл");
        for (i, bytes) in [&b""[..], b"\xff\n", b"file \\x\n", b"new", b"new\nrizak-native 1\nlayer", &[b'a'; 100_000]].into_iter().enumerate() {
            put(&i.to_string(), &[(LOCK, b""), (COPY, bytes)]);
            let mut a = t.start();
            assert!(a.orphans.len() == 1 && a.restore().is_none() && a.orphans[0].broken.is_some(), "{i}");
            assert_eq!(t.folders(), 2, "зіпсоване мовчки не зникає");
            a.discard();
            assert!(a.trouble().is_none() && t.folders() == 1);
        }
    }

    #[test]
    fn failure_is_told_once() {
        let t = Temp::new("failure");
        fs::write(t.0.join("файл"), "x").unwrap();
        let (mut a, now) = (Autosave::new(Some(t.0.join("файл"))), Instant::now());
        assert_eq!(a.tick(Some(&unsaved(0.0, None)), now), Some(INTERVAL));
        assert!(a.trouble().is_some());
        assert_eq!(a.tick(Some(&unsaved(1.0, None)), now + INTERVAL), Some(INTERVAL));
        assert!(a.trouble().is_none());
    }

    #[test]
    fn time_in_words() {
        let words = [0, 59, 60, 59 * 60, 3600, 23 * 3600, 24 * 3600, 3 * 24 * 3600, 11 * 24 * 3600].map(|s| ago(Duration::from_secs(s)));
        assert_eq!(words, ["щойно", "щойно", "1 хв тому", "59 хв тому", "1 год тому", "23 год тому", "1 день тому", "3 дні тому", "11 днів тому"]);
    }

    #[test]
    fn window_restores_the_drawing() {
        let t = Temp::new("window");
        t.leave(&unsaved(5.0, Some("/тека/рамка.dxf")));
        let mut w = t.window(Opened::blank());
        assert!(w.app.autosave.asking());
        w.key(CTRL, Key::A);
        w.press("Відновити");
        assert!(!w.app.autosave.asking() && *w.doc() == grouped(5.0) && w.opened().dirty());
        assert_eq!(w.opened().title(), "● рамка.dxf — Rizak");
        // оригінал мовчки не замінюється
        assert!(w.opened().saved_to.is_none());
        assert_eq!(w.opened().suggested(), std::path::absolute("/тека/рамка — Rizak.dxf").unwrap());
        w.opened().undo();
        assert!(w.opened().dirty(), "скасувати до «збереженого» нічого");
        w.frame(vec![]);
        w.app.autosave.collect();
        assert_eq!(t.folders(), 1, "та сама підтека");
        w.app.end_copy(false);
        drop(w);
        assert_eq!(t.start().orphans.len(), 1, "сеанс обірвався — копія лишилася");
    }

    #[test]
    fn window_deletes_or_postpones() {
        let t = Temp::new("answers");
        t.leave(&unsaved(1.0, None));
        t.leave(&unsaved(2.0, None));
        let mut w = t.window(Opened::blank());
        w.press("Пізніше");
        assert!(w.app.autosave.asking(), "є ще одна");
        w.press("Видалити копію");
        assert!(!w.app.autosave.asking() && w.doc().objects.is_empty());
        assert_eq!(t.folders(), 1);
        drop(w);
        let mut w = t.window(Opened::blank());
        w.key(NONE, Key::Escape);
        assert!(!w.app.autosave.asking() && t.folders() == 1, "Esc — пізніше");
    }

    #[test]
    fn question_waits_for_its_turn() {
        let t = Temp::new("turn");
        t.leave(&unsaved(1.0, None));
        let mut w = Window::with(opened());
        w.app.autosave = t.start();
        w.app.error = Some("Помилка".into());
        w.frame(vec![]);
        assert!(!w.app.autosave.asking(), "спершу інше вікно");
        w.app.error = None;
        let same = (**w.opened().doc()).clone();
        w.opened().apply(same);
        w.frame(vec![]);
        assert!(!w.app.autosave.asking(), "незбережене не замінюємо");
        w.opened().undo();
        w.frame(vec![]);
        assert!(w.app.autosave.asking());
    }

    #[test]
    fn broken_copy_is_shown() {
        let t = Temp::new("shown");
        t.leave(&unsaved(1.0, None));
        let copy = fs::read_dir(&t.0).unwrap().next().unwrap().unwrap().path().join(COPY);
        fs::write(copy, "new\nсміття").unwrap();
        let mut w = t.window(Opened::blank());
        w.press("Відновити");
        assert!(w.app.autosave.asking() && !w.opened().dirty() && w.find("Відновити").is_none());
        w.press("Видалити копію");
        assert_eq!(t.folders(), 0);
    }

    #[test]
    fn window_keeps_and_clears_its_copy() {
        let t = Temp::new("close");
        let mut w = t.window(opened());
        let ctx = w.ctx.clone();
        let change = |w: &mut Window| {
            w.opened().create(Shape::Circle { c: pt(1.0, 1.0), r: 5.0 });
            w.frame(vec![]);
            w.app.autosave.collect();
            assert_eq!(t.folders(), 1);
        };
        change(&mut w);
        w.app.run(&ctx, Cmd::New);
        assert!(matches!(w.app.ask.take(), Some(Ask::Unsaved(Next::New))));
        w.app.go(&ctx, Next::New);
        w.frame(vec![]);
        assert_eq!(t.folders(), 0, "«Не зберігати» й нове креслення");
        change(&mut w);
        w.app.end_copy(true);
        assert_eq!(t.folders(), 0, "звичайне закриття");
        change(&mut w);
        drop(w);
        assert_eq!(t.start().orphans.len(), 1, "збій");
    }

    #[test]
    fn hidden_layers_and_losses_come_back() {
        let t = Temp::new("hidden");
        let mut w = t.window(opened());
        w.opened().report.add_many(Level::Skipped, "Текст", "B", 2);
        w.opened().report.skipped = 2;
        w.opened().show_layers(|i, _| i == 0);
        w.opened().create(Shape::Circle { c: pt(1.0, 1.0), r: 5.0 });
        w.frame(vec![]);
        w.app.autosave.collect();
        let report = w.opened().report.clone();
        drop(w);
        let mut w = t.window(Opened::blank());
        w.press("Відновити");
        let o = w.opened();
        assert!(o.visible == [true, false] && o.doc().objects.len() == 4, "схований шар лишився в кресленні, але схованим");
        assert!(!o.to_write().layers[1].visible, "і у файл піде схованим");
        assert!(o.report == report && o.differences(Format::Dxf)[0].contains("2 об'єкти"), "пропущене не забуто");
    }

    #[test]
    fn hiding_alone_renews_the_copy() {
        let t = Temp::new("hiding");
        let mut w = t.window(opened());
        w.opened().create(Shape::Circle { c: pt(1.0, 1.0), r: 5.0 });
        w.frame(vec![]);
        w.app.autosave.collect();
        w.opened().show_layers(|i, _| i == 0);
        w.app.autosave.started = None;
        w.frame(vec![]);
        w.app.autosave.collect();
        drop(w);
        let mut w = t.window(Opened::blank());
        w.press("Відновити");
        assert_eq!(w.opened().visible, [true, false]);
    }

    #[test]
    fn change_after_saving_is_copied_at_once() {
        let t = Temp::new("saved");
        let mut w = t.window(opened());
        for _ in 0..2 {
            w.opened().create(Shape::Circle { c: pt(1.0, 1.0), r: 5.0 });
            w.frame(vec![]);
            w.app.autosave.collect();
            assert_eq!(t.folders(), 1);
            w.opened().saved = w.opened().doc().clone();
            w.frame(vec![]);
            assert_eq!(t.folders(), 0, "збережене прибираємо");
        }
    }
}
