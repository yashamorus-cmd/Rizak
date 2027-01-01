//! Запуск вікна: друга спроба без згладжування, журнал і зрозуміле повідомлення замість мовчазного «нічого не відкрилося».
use crate::{app, desk};
use eframe::egui;
use rizak_core::{tf, tr};
use std::any::Any;
use std::cell::Cell;
use std::ffi::OsString;
use std::io::{self, Write};
use std::panic::{AssertUnwindSafe, Location, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::SystemTime;

/// Згладжування для кожної спроби: 4× є не на всіх відеокартах, без нього лінії лише трохи зубчасті.
const SAMPLES: [u16; 2] = [4, 0];
/// Змінна середовища з номером спроби: перезапущена програма знає, що вона вже друга.
const ATTEMPT: &str = "RIZAK_START_ATTEMPT";
const ICON_SIDE: u32 = 128;
const LOG_NAME: &str = "rizak.log";
/// Більший журнал починається заново.
const LOG_LIMIT: u64 = 256 * 1024;
/// Довший запис обрізається, щоб одна помилка не зайняла весь журнал.
const MAX_ENTRY: usize = 2000;

/// Де зупинився запуск: від цього залежить і повтор, і порада людині.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Stage {
    /// Немає з'єднання з екраном: інше згладжування не допоможе.
    Session,
    /// Не створилося вікно або OpenGL.
    Window,
    /// Програма вже відкривалася: повтор показав би порожнє вікно замість роботи людини.
    Work,
}

struct Failure {
    stage: Stage,
    error: String,
}

pub fn run(file: Option<PathBuf>) -> ExitCode {
    install_panic_hook();
    crate::language::load();
    // мова системи — доки людина не вибрала свою: вибрану читає remember(). До вікна — бо воно може й не відкритися
    if let Some(lang) = crate::language::system() {
        rizak_core::set_lang(lang);
    }
    let now = attempt(std::env::var(ATTEMPT).ok().as_deref());
    let Err(failure) = launch(file, SAMPLES[now]) else { return ExitCode::SUCCESS };
    log(&format!("збій ({:?}, згладжування {}): {}", failure.stage, SAMPLES[now], failure.error));
    if let Some(next) = next_attempt(now, failure.stage) {
        log(&format!("повторний запуск, згладжування {}", SAMPLES[next]));
        match restart(next) {
            Ok(()) => return ExitCode::SUCCESS,
            Err(e) => log(&format!("повторний запуск не вдався: {e}")),
        }
    }
    report(&failure);
    ExitCode::FAILURE
}

/// Пише кожну паніку в журнал, зокрема з фонових задач, а далі працює попередній обробник.
pub fn install_panic_hook() {
    let old = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log(&panic_entry(info.payload_as_str(), info.location()));
        old(info);
    }));
}

fn launch(file: Option<PathBuf>, samples: u16) -> Result<(), Failure> {
    let opened = Cell::new(false);
    let create: eframe::AppCreator<'_> = Box::new(|cc| {
        opened.set(true);
        let mut app = app::App::new(&cc.egui_ctx, file).remember(desk::settings_file());
        // не в remember(): його кличуть і тести, а копії мають лежати лише поруч зі справжніми налаштуваннями
        app.autosave = crate::autosave::Autosave::beside(desk::settings_file());
        Ok(Box::new(app))
    });
    // коли немає жодного придатного формату пікселів, eframe не повертає помилку, а панікує
    let result = catch_unwind(AssertUnwindSafe(|| eframe::run_native("rizak", options(samples), create)));
    let (no_session, error) = match result {
        Ok(Ok(())) => return Ok(()),
        Ok(Err(e)) => (matches!(e, eframe::Error::WinitEventLoop(_)), e.to_string()),
        Err(payload) => (false, panic_text(&*payload)),
    };
    Err(Failure { stage: stage(opened.get(), no_session), error })
}

fn options(samples: u16) -> eframe::NativeOptions {
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        multisampling: samples,
        viewport: egui::ViewportBuilder::default()
            .with_title("Rizak")
            .with_app_id("rizak")
            .with_icon(icon())
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([760.0, 480.0])
            // креслення потребує місця: вікно одразу на весь екран; кнопки вікна — у верхній панелі (window.rs)
            .with_maximized(!scripted())
            .with_decorations(!crate::window::OWN_FRAME),
        ..Default::default()
    };
    // «Вийти» з готового меню winit обриває програму, не питаючи про незбережене; без нього Cmd+Q — наша команда
    #[cfg(target_os = "macos")]
    {
        use eframe::egui_glow::egui_winit::winit::platform::macos::EventLoopBuilderExtMacOS;
        options.event_loop_builder = Some(Box::new(|builder| {
            builder.with_default_menu(false);
        }));
    }
    #[cfg(debug_assertions)]
    if std::env::var_os("RIZAK_NO_VSYNC").is_some() {
        options.glow_options.vsync = false; // для вимірювання швидкості
    }
    options
}

/// Знімки для розробки (script.rs) розраховані на вікно сталого розміру.
fn scripted() -> bool {
    cfg!(debug_assertions) && ["RIZAK_DO", "RIZAK_SHOT"].iter().any(|name| std::env::var_os(name).is_some())
}

/// Значок вікна — готові пікселі з assets (їх робить tools/make_icons.py), щоб не розпаковувати картинку під час запуску.
fn icon() -> egui::IconData {
    egui::IconData { rgba: include_bytes!("../../../assets/rizak-128.rgba").to_vec(), width: ICON_SIDE, height: ICON_SIDE }
}

fn stage(opened: bool, no_session: bool) -> Stage {
    match (opened, no_session) {
        (true, _) => Stage::Work,
        (false, true) => Stage::Session,
        (false, false) => Stage::Window,
    }
}

/// Номер цієї спроби; незрозуміла позначка — перша.
fn attempt(mark: Option<&str>) -> usize {
    mark.and_then(|m| m.parse().ok()).filter(|n| *n < SAMPLES.len()).unwrap_or(0)
}

fn next_attempt(now: usize, stage: Stage) -> Option<usize> {
    (stage == Stage::Window).then_some(now + 1).filter(|n| *n < SAMPLES.len())
}

/// Повтор — новим запуском: після паніки цикл подій winit на Linux вважає себе запущеним і вікна вже не створить.
fn restart(next: usize) -> io::Result<()> {
    let mut command = again(std::env::current_exe()?, std::env::args_os().skip(1), next);
    // на Linux процес замінює сам себе: AppImage і Flatpak закриваються разом із першим процесом
    #[cfg(all(unix, not(target_os = "macos")))]
    return Err(std::os::unix::process::CommandExt::exec(&mut command));
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    return command.spawn().map(drop);
}

fn again(exe: PathBuf, args: impl Iterator<Item = OsString>, next: usize) -> Command {
    let mut command = Command::new(exe);
    command.args(args).env(ATTEMPT, next.to_string());
    command
}

fn report(failure: &Failure) {
    let text = message(failure, log_file().as_deref());
    // не eprintln!: він панікує, якщо stderr закрито
    let _ = writeln!(io::stderr(), "{text}");
    // на Linux вікно показує zenity; якщо її немає, лишаються журнал і stderr
    rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("Rizak").set_description(text).show();
}

fn message(failure: &Failure, log: Option<&Path>) -> String {
    let what = match failure.stage {
        Stage::Session => tr("Не вдалося відкрити вікно: немає з'єднання з графічним сеансом системи."),
        // шейдери egui_glow і полотна (gpu.rs) написано мовою OpenGL 2.1
        Stage::Window => {
            tr("Не вдалося відкрити вікно: для нього потрібен OpenGL 2.1 або новіший.\n\
             Оновіть драйвер відеокарти. У віртуальній машині ввімкніть 3D-прискорення, а замість віддаленого стола запустіть програму на самому комп'ютері.")
        }
        Stage::Work => tr("Програма несподівано зупинилася. Незбережені зміни могли втратитися."),
    };
    let log = log.map_or(String::new(), |p| tf!("\nЖурнал: {}", p.display()));
    tf!("{}\n\nТехнічна помилка: {}{}", what, one_line(tr(&failure.error)), log)
}

fn panic_text(payload: &(dyn Any + Send)) -> String {
    let text = payload.downcast_ref::<String>().map(String::as_str).or_else(|| payload.downcast_ref::<&str>().copied());
    text.unwrap_or("невідомий збій").into()
}

fn panic_entry(text: Option<&str>, place: Option<&Location>) -> String {
    let place = place.map_or(String::new(), |p| format!(" ({p})"));
    format!("паніка: {}{place}", one_line(text.unwrap_or("без опису")))
}

fn one_line(text: &str) -> String {
    text.lines().collect::<Vec<_>>().join(" / ").chars().take(MAX_ENTRY).collect()
}

fn log_file() -> Option<PathBuf> {
    desk::settings_file().map(|p| p.with_file_name(LOG_NAME))
}

/// Журнал — лише допомога: якщо він не пишеться, програма працює далі.
fn log(text: &str) {
    if let Some(path) = log_file() {
        let _ = append(&path, text);
    }
}

fn append(path: &Path, text: &str) -> io::Result<()> {
    path.parent().map_or(Ok(()), crate::settings::private_dir)?;
    let full = std::fs::metadata(path).is_ok_and(|m| m.len() > LOG_LIMIT);
    let mut file = std::fs::OpenOptions::new().create(true).append(!full).write(true).truncate(full).open(path)?;
    let time = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs();
    // один запис одним викликом, щоб рядки з різних потоків не перемішалися
    file.write_all(format!("{time} {} {}\n", env!("CARGO_PKG_VERSION"), one_line(text)).as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_has_every_pixel() {
        let i = icon();
        assert_eq!(i.rgba.len(), (i.width * i.height * 4) as usize);
        assert!(i.rgba.chunks(4).any(|p| p[3] == 0) && i.rgba.chunks(4).any(|p| p[3] == 255), "кути прозорі, середина — ні");
    }

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("rizak-startup-{}-{name}", std::process::id()))
    }

    #[test]
    fn second_attempt_goes_without_smoothing_and_is_the_last() {
        assert_eq!(attempt(None), 0);
        let next = next_attempt(0, Stage::Window).unwrap();
        assert_eq!(SAMPLES[next], 0);
        assert_eq!(attempt(Some(&next.to_string())), next, "перезапущена програма впізнає свою спробу");
        assert_eq!(next_attempt(next, Stage::Window), None);
    }

    #[test]
    fn strange_mark_means_first_attempt() {
        for mark in ["", "так", "-1", "2", "99999999999999999999999"] {
            assert_eq!(attempt(Some(mark)), 0, "{mark}");
        }
    }

    #[test]
    fn only_a_window_failure_is_repeated() {
        assert_eq!(stage(false, false), Stage::Window);
        assert_eq!(stage(false, true), Stage::Session);
        assert_eq!(stage(true, false), Stage::Work);
        assert_eq!(stage(true, true), Stage::Work);
        assert_eq!(next_attempt(0, Stage::Session), None);
        assert_eq!(next_attempt(0, Stage::Work), None);
    }

    #[test]
    fn restart_keeps_arguments_and_marks_the_attempt() {
        let args = ["деталь 1.dxf", "--x"].map(OsString::from);
        let command = again("/opt/rizak".into(), args.clone().into_iter(), 1);
        assert_eq!(command.get_program(), "/opt/rizak");
        assert_eq!(command.get_args().collect::<Vec<_>>(), args);
        assert_eq!(command.get_envs().collect::<Vec<_>>(), [(ATTEMPT.as_ref(), Some("1".as_ref()))]);
    }

    #[test]
    fn options_take_the_given_smoothing() {
        for samples in SAMPLES {
            assert_eq!(options(samples).multisampling, samples);
        }
    }

    #[test]
    fn log_appends_one_line_per_entry() {
        let dir = temp("append");
        let path = dir.join("нова тека").join(LOG_NAME);
        append(&path, "перший").unwrap();
        append(&path, "другий\nз двох рядків").unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].ends_with(&format!(" {} перший", env!("CARGO_PKG_VERSION"))));
        assert!(lines[1].ends_with(" другий / з двох рядків"));
        assert!(lines[0].split(' ').next().unwrap().parse::<u64>().unwrap() > 0);
    }

    #[test]
    fn full_log_starts_again() {
        let dir = temp("limit");
        let path = dir.join(LOG_NAME);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, vec![b'x'; LOG_LIMIT as usize + 1]).unwrap();
        append(&path, &"ї".repeat(MAX_ENTRY * 2)).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(!text.contains('x'));
        assert_eq!(text.matches('ї').count(), MAX_ENTRY);
    }

    #[test]
    fn unreachable_log_is_an_error_not_a_panic() {
        let file = temp("file");
        std::fs::write(&file, "").unwrap();
        let result = append(&file.join("тека").join(LOG_NAME), "запис");
        std::fs::remove_file(&file).unwrap();
        assert!(result.is_err());
    }

    #[test]
    fn panic_entry_names_the_place() {
        let place = Location::caller();
        assert_eq!(panic_entry(Some("лихо"), Some(place)), format!("паніка: лихо ({}:{}:{})", place.file(), place.line(), place.column()));
        assert_eq!(panic_entry(None, None), "паніка: без опису");
        assert_eq!(panic_text(&"рядок"), "рядок");
        assert_eq!(panic_text(&String::from("текст")), "текст");
        assert_eq!(panic_text(&5), "невідомий збій");
    }

    #[test]
    fn message_says_what_to_do_and_where_the_log_is() {
        let text = |stage, log| message(&Failure { stage, error: "no\nconfig".into() }, log);
        let window = text(Stage::Window, Some(Path::new("/тека/rizak.log")));
        for part in ["Не вдалося відкрити вікно", "OpenGL 2.1", "драйвер", "\nТехнічна помилка: no / config\n", "Журнал: /тека/rizak.log"] {
            assert!(window.contains(part), "{part}: {window}");
        }
        assert!(!text(Stage::Session, None).contains("OpenGL"), "порада про драйвер тут завела б не туди");
        assert!(!text(Stage::Session, None).contains("Журнал"));
        assert!(text(Stage::Work, None).contains("зупинилася"));
    }
}
