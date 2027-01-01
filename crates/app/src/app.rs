//! Стан програми: команди, фонова робота, розкладка вікна.
use crate::autosave::Autosave;
use crate::canvas::Canvas;
use crate::commands::Clip;
use crate::cutting::Cutting;
use crate::help::Help;
use crate::jobs::Jobs;
use crate::machine::Machines;
use crate::export::RdKey;
use crate::leads::LeadSet;
use crate::materials::Materials;
use crate::nesting::Nesting;
use crate::opened::{Opened, same_file};
use crate::pages::{self, Pages};
use crate::preview::Preview;
use crate::props::Props;
use crate::recent::Recent;
use crate::settings::Store;
use crate::tabs::Tab;
use crate::text::file_name;
use crate::textbox::TextBox;
use crate::theme;
use crate::tools::{NodeAct, TOOLS, Tool};
use eframe::egui::{self, Frame, Key, Modifiers, RichText, vec2};
use rizak_core::{Document, Order, Parts, Problem, Pt, Repaired, by_turn, check, repair, split_parts, tf, tr};
use rizak_formats::{Format, Import, Units, Written, save_atomic};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

const MAX_FILE: u64 = 1 << 30;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    New,
    Open,
    Save,
    SaveAs,
    Undo,
    Redo,
    All,
    Fit,
    /// Увійти в перегляд шляху або вийти.
    Preview,
    Escape,
    Tool(Tool),
    Units,
    Repair,
    Snaps,
    Delete,
    Duplicate,
    Copy,
    Cut,
    Paste,
    Group,
    /// Зовнішні групи вибраного.
    Ungroup,
    UngroupAll,
    /// Зсув вибраного на стільки кроків сітки.
    Nudge(i8, i8),
    Node(NodeAct),
    /// Місце вибраного в порядку різання.
    Order(Order),
    Help,
    Fullscreen,
    Quit,
}

const SHIFT_CTRL: Modifiers = Modifiers { shift: true, ..Modifiers::COMMAND };
/// consume_key не зважає на зайвий Shift, тому сполучення з ним — першими.
pub const KEYS: [(Modifiers, Key, Cmd); 34] = [
    (Modifiers::NONE, Key::F1, Cmd::Help),
    (Modifiers::NONE, Key::F11, Cmd::Fullscreen),
    (SHIFT_CTRL, Key::G, Cmd::Ungroup),
    (Modifiers::COMMAND, Key::G, Cmd::Group),
    (Modifiers::COMMAND, Key::U, Cmd::Ungroup),
    (SHIFT_CTRL, Key::S, Cmd::SaveAs),
    (SHIFT_CTRL, Key::Z, Cmd::Redo),
    (Modifiers::SHIFT, Key::ArrowLeft, Cmd::Nudge(-10, 0)),
    (Modifiers::SHIFT, Key::ArrowRight, Cmd::Nudge(10, 0)),
    (Modifiers::SHIFT, Key::ArrowDown, Cmd::Nudge(0, -10)),
    (Modifiers::SHIFT, Key::ArrowUp, Cmd::Nudge(0, 10)),
    (Modifiers::NONE, Key::ArrowLeft, Cmd::Nudge(-1, 0)),
    (Modifiers::NONE, Key::ArrowRight, Cmd::Nudge(1, 0)),
    (Modifiers::NONE, Key::ArrowDown, Cmd::Nudge(0, -1)),
    (Modifiers::NONE, Key::ArrowUp, Cmd::Nudge(0, 1)),
    (Modifiers::COMMAND, Key::S, Cmd::Save),
    (Modifiers::COMMAND, Key::N, Cmd::New),
    (Modifiers::COMMAND, Key::D, Cmd::Duplicate),
    (Modifiers::COMMAND, Key::Z, Cmd::Undo),
    (Modifiers::COMMAND, Key::Y, Cmd::Redo),
    (Modifiers::COMMAND, Key::O, Cmd::Open),
    (Modifiers::COMMAND, Key::Q, Cmd::Quit),
    (Modifiers::COMMAND, Key::A, Cmd::All),
    (Modifiers::NONE, Key::F, Cmd::Fit),
    (Modifiers::NONE, Key::Escape, Cmd::Escape),
    (Modifiers::NONE, Key::Delete, Cmd::Delete),
    // на клавіатурах Mac окремої Delete немає: «delete» там надсилає Backspace
    (Modifiers::NONE, Key::Backspace, Cmd::Delete),
    (Modifiers::NONE, Key::F3, Cmd::Snaps),
    (Modifiers::NONE, Key::F5, Cmd::Preview),
    (Modifiers::NONE, Key::B, Cmd::Node(NodeAct::Break)),
    (Modifiers::COMMAND, Key::Home, Cmd::Order(Order::Back)),
    (Modifiers::COMMAND, Key::PageUp, Cmd::Order(Order::Down)),
    (Modifiers::COMMAND, Key::PageDown, Cmd::Order(Order::Up)),
    (Modifiers::COMMAND, Key::End, Cmd::Order(Order::Front)),
];

/// Натиснута команда. У кириличній розкладці egui сам підставляє клавішу за її місцем («я» — це Z).
fn shortcut(ctx: &egui::Context, typing: bool) -> Option<Cmd> {
    // у полі вводу літери, стрілки, Ctrl+Z та Ctrl+A належать йому
    ctx.input_mut(|i| {
        // Ctrl+C, X і V egui надсилає не клавішами, а готовими подіями
        let clip = i.events.iter().filter(|_| !typing).find_map(|e| match e {
            egui::Event::Copy => Some(Cmd::Copy),
            egui::Event::Cut => Some(Cmd::Cut),
            egui::Event::Paste(_) => Some(Cmd::Paste),
            _ => None,
        });
        let key = KEYS.iter().filter(|k| !typing || matches!(k.2, Cmd::New | Cmd::Open | Cmd::Save | Cmd::SaveAs | Cmd::Help | Cmd::Fullscreen | Cmd::Quit)).find(|k| i.consume_key(k.0, k.1)).map(|k| k.2);
        let letters = !typing && !i.modifiers.any();
        clip.or(key).or_else(|| TOOLS.iter().find(|t| letters && i.consume_key(Modifiers::NONE, t.key)).map(|t| Cmd::Tool(t.tool)))
    })
}

/// Фонова робота: не більше однієї кожного виду.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Slot {
    File,
    Check,
    Parts,
    Repair,
    Nest,
    /// Шрифти й контури тексту.
    Text,
    /// Відступ, різ, дії над контурами.
    Cut,
    /// Шлях променя.
    Route,
}

pub struct Question {
    pub path: PathBuf,
    pub import: Import,
    pub why: String,
    pub size: Option<(f64, f64)>,
    pub units: Option<Units>,
}

/// Що зробити, коли доля незбережених змін вирішена.
pub enum Next {
    Close,
    New,
    Load { path: PathBuf, ask: bool },
}

pub enum Ask {
    Unsaved(Next),
    /// Чим новий файл відрізнятиметься від креслення.
    Differs(Ready, Vec<String>),
    Overwrite(PathBuf),
}

/// Файл, готовий до запису на диск.
pub struct Ready {
    pub path: PathBuf,
    pub doc: Arc<Document>,
    pub written: Written,
}

pub struct Fix {
    pub doc: Arc<Document>,
    pub repaired: Repaired,
}

pub enum Event {
    Picked(Option<PathBuf>),
    Read {
        path: PathBuf,
        ask: bool,
        result: Result<Import, String>,
    },
    SaveTo(Option<PathBuf>),
    Written {
        path: PathBuf,
        doc: Arc<Document>,
        result: Result<Written, String>,
    },
    Saved {
        path: PathBuf,
        doc: Arc<Document>,
        notes: Vec<String>,
        result: Result<(), String>,
    },
    Checked {
        doc: Arc<Document>,
        tol: f64,
        problems: Vec<Problem>,
    },
    Split {
        doc: Arc<Document>,
        visible: Vec<bool>,
        parts: Parts,
    },
    Repaired(Fix),
    /// Результат панелі, яка сама знає, що з ним робити.
    Done(Box<dyn FnOnce(&mut App) + Send>),
    Crashed,
}

pub struct App {
    pub canvas: Canvas,
    pub opened: Option<Opened>,
    pub tool: Tool,
    pub tab: Tab,
    /// Допуск перевірки, мм.
    pub tol: f64,
    pub question: Option<Question>,
    pub ask: Option<Ask>,
    pub fix: Option<Fix>,
    pub error: Option<String>,
    pub cursor: Option<Pt>,
    pub props: Props,
    pub preview: Preview,
    /// Котру сторінку PDF відкрити.
    pub pages: Option<Pages>,
    pub clip: Clip,
    pub nesting: Nesting,
    pub cutting: Cutting,
    pub machines: Machines,
    pub materials: Materials,
    pub leads: LeadSet,
    pub rd_key: RdKey,
    pub textbox: TextBox,
    pub jobs: Jobs,
    pub autosave: Autosave,
    pub recent: Recent,
    pub help: Help,
    /// Мова, яку вибрала людина; None — мова системи, і у файл налаштувань вона не йде.
    pub language: Option<rizak_core::Lang>,
    /// Висота вмісту панелі властивостей у попередньому кадрі.
    pub picked_height: f32,
    /// Файл налаштувань; без шляху (у тестах) нічого не читає й не пише.
    pub settings: Store,
    /// Чи було активне поле вводу в попередньому кадрі.
    typing: bool,
    running: Vec<(Slot, String)>,
    events: Events,
    next: Option<Next>,
    writing: bool,
    may_close: bool,
    title: String,
    #[cfg(debug_assertions)]
    script: Option<crate::script::Script>,
}

/// Звістки від фонової роботи: хто їх шле і хто читає.
type Events = (Sender<(Slot, Event)>, Receiver<(Slot, Event)>);

fn load(path: &Path) -> Result<Vec<u8>, String> {
    let fail = |e: std::io::Error| tf!("Не вдалося відкрити «{}»: {}", file_name(path), e);
    if std::fs::metadata(path).map_err(fail)?.len() > MAX_FILE {
        return Err(tr("Файл більший за 1 ГБ.").into());
    }
    std::fs::read(path).map_err(fail)
}

impl App {
    pub fn new(ctx: &egui::Context, file: Option<PathBuf>) -> App {
        theme::install(ctx);
        let mut app = App {
            canvas: Canvas::default(),
            // з файлом — чекаємо на нього, без файла — одразу малюємо
            opened: file.is_none().then(Opened::blank),
            tool: Tool::Select,
            tab: Tab::Layers,
            tol: 0.1,
            question: None,
            ask: None,
            fix: None,
            error: None,
            cursor: None,
            props: Props::default(),
            preview: Preview::default(),
            pages: None,
            clip: Clip::default(),
            nesting: Nesting::default(),
            cutting: Cutting::default(),
            machines: Machines::default(),
            materials: Materials::default(),
            leads: LeadSet::default(),
            rd_key: RdKey::default(),
            textbox: TextBox::default(),
            jobs: Jobs::default(),
            autosave: Autosave::default(),
            recent: Recent::default(),
            help: Help::default(),
            language: None,
            picked_height: 250.0,
            settings: Store::open(None).0,
            typing: false,
            running: vec![],
            events: channel(),
            next: None,
            writing: false,
            may_close: false,
            title: String::new(),
            #[cfg(debug_assertions)]
            script: Some(Default::default()),
        };
        if let Some(path) = file {
            app.load(ctx, path, false);
        }
        app
    }

    pub fn background(&mut self, ctx: &egui::Context, slot: Slot, what: impl Into<String>, job: impl FnOnce() -> Event + Send + 'static) {
        let (tx, ctx, lang) = (self.events.0.clone(), ctx.clone(), rizak_core::lang());
        self.running.push((slot, what.into()));
        std::thread::spawn(move || {
            // повідомлення з фону — тією ж мовою, що й вікно
            rizak_core::set_lang(lang);
            // збій у фоні має стати повідомленням, а не вічним «зачекайте»
            let _ = tx.send((slot, catch_unwind(AssertUnwindSafe(job)).unwrap_or(Event::Crashed)));
            ctx.request_repaint();
        });
    }
    pub fn runs(&self, slot: Slot) -> bool {
        self.running.iter().any(|r| r.0 == slot)
    }
    pub fn work(&self) -> Option<&str> {
        self.running.first().map(|r| r.1.as_str())
    }
    fn dialog_open(&self) -> bool {
        self.question.is_some()
            || self.ask.is_some()
            || self.fix.is_some()
            || self.error.is_some()
            || self.machines.open()
            || self.materials.open()
            || self.help.is_open()
            || self.autosave.asking()
            || self.preview.recording.is_some()
            || self.pages.is_some()
            || self.textbox.open()
    }

    /// ask — перепитати одиниці, навіть якщо у файлі вони вказані.
    fn load(&mut self, ctx: &egui::Context, path: PathBuf, ask: bool) {
        self.background(ctx, Slot::File, tf!("Читаю «{}»…", file_name(&path)), move || {
            let bytes = load(&path);
            pages::read(path, ask, bytes)
        });
    }

    /// Піти від поточного креслення: спершу спитати про незбережене.
    fn leave(&mut self, ctx: &egui::Context, next: Next) {
        if self.opened.as_ref().is_some_and(Opened::dirty) {
            self.ask = Some(Ask::Unsaved(next));
        } else {
            self.go(ctx, next);
        }
    }
    pub fn go(&mut self, ctx: &egui::Context, next: Next) {
        match next {
            Next::Close => {
                self.may_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Next::New => {
                self.canvas.cancel();
                self.opened = Some(Opened::blank());
            }
            Next::Load { path, ask } => self.load(ctx, path, ask),
        }
    }
    pub fn save_then(&mut self, ctx: &egui::Context, next: Next) {
        if self.runs(Slot::File) {
            self.error = Some(tr("Спершу закрийте вікно вибору файла.").into());
            return;
        }
        self.next = Some(next);
        self.run(ctx, Cmd::Save);
    }

    pub fn choose_target(&mut self, ctx: &egui::Context) {
        let Some(o) = &self.opened else { return };
        let to = o.suggested();
        let mut dialog = rfd::AsyncFileDialog::new().set_title(tr("Зберегти креслення")).set_file_name(file_name(&to));
        // свій формат — першим; справжній вибір — розширення, яке впише людина
        for f in [o.format].into_iter().chain(Format::WRITE.into_iter().filter(|f| *f != o.format)).filter(|_| save_kinds()) {
            dialog = dialog.add_filter(f.name(), &endings(f.extensions()));
        }
        if let Some(dir) = to.parent().and_then(|d| std::path::absolute(d).ok()) {
            dialog = dialog.set_directory(dir);
        }
        let dialog = dialog.save_file();
        self.background(ctx, Slot::File, tr("Вибір файла…"), move || Event::SaveTo(pollster::block_on(dialog).map(|f| f.path().to_owned())));
    }
    pub fn write(&mut self, ctx: &egui::Context, path: PathBuf) {
        let Some(o) = &self.opened else { return };
        let file = o.to_write();
        // верстат іде за порядком об'єктів у файлі, тож номери черги мають діяти й без «Впорядкувати»
        let file = by_turn(&file, &(0..file.objects.len()).collect::<Vec<_>>(), &self.jobs.turns(&file)).doc;
        let (doc, format) = (o.doc().clone(), Format::for_writing(&path).unwrap_or(o.format));
        self.writing = true;
        self.background(ctx, Slot::File, tf!("Готую «{}»…", file_name(&path)), move || Event::Written { result: format.write(&file), path, doc });
    }
    /// Готовий файл — на диск.
    pub fn store(&mut self, ctx: &egui::Context, r: Ready) {
        self.writing = true;
        self.background(ctx, Slot::File, tf!("Зберігаю «{}»…", file_name(&r.path)), move || {
            let result = save_atomic(&r.path, &r.written.bytes);
            Event::Saved { path: r.path, doc: r.doc, notes: r.written.notes, result }
        });
    }
    /// Людина передумала або не вийшло: закривати чи відкривати далі не можна.
    pub fn stay(&mut self) {
        self.next = None;
    }
    /// Файл пишеться у фоні: вікно не закриється, поки запис не скінчиться.
    pub fn hold(&mut self) {
        self.writing = true;
    }
    /// Запис скінчився. Якщо вікно тим часом закривали — закриваємо тепер; після невдачі лишаємось.
    pub fn release(&mut self, ctx: &egui::Context, done: bool) {
        self.writing = false;
        if let Some(next) = self.next.take().filter(|_| done) {
            self.leave(ctx, next);
        }
    }

    pub fn run(&mut self, ctx: &egui::Context, cmd: Cmd) {
        let busy = self.runs(Slot::File);
        match (cmd, &mut self.opened) {
            (Cmd::Open, _) if !busy => {
                // діалог створюємо в головному потоці (вимога macOS), а чекаємо у фоні
                let all: Vec<&str> = Format::ALL.iter().flat_map(|f| f.extensions()).copied().collect();
                let mut dialog = rfd::AsyncFileDialog::new().set_title(tr("Відкрити креслення")).add_filter(tf!("Усі креслення ({})", all.join(", ")), &endings(&all));
                for f in Format::ALL {
                    dialog = dialog.add_filter(f.name(), &endings(f.extensions()));
                }
                let dialog = dialog.pick_file();
                self.background(ctx, Slot::File, tr("Вибір файла…"), move || Event::Picked(pollster::block_on(dialog).map(|f| f.path().to_owned())));
            }
            (Cmd::New, _) if !busy => self.leave(ctx, Next::New),
            (Cmd::Tool(t), _) => {
                self.canvas.cancel();
                self.tool = t;
            }
            (Cmd::Units, Some(o)) if !busy => {
                if let Some(path) = o.path.clone() {
                    self.leave(ctx, Next::Load { path, ask: true });
                }
            }
            (Cmd::Save | Cmd::SaveAs, Some(o)) if !busy => match &o.saved_to {
                Some(to) if cmd == Cmd::Save => {
                    let to = to.clone();
                    self.write(ctx, to);
                }
                _ => self.choose_target(ctx),
            },
            (Cmd::Undo, _) if self.canvas.back() => {}
            (Cmd::Undo, Some(o)) => o.undo(),
            (Cmd::Redo, Some(o)) => {
                self.canvas.stop();
                o.redo();
            }
            (Cmd::Snaps, _) => self.canvas.set.snaps = !self.canvas.set.snaps,
            (Cmd::Help, _) => self.help.open(crate::help::Page::Keys),
            (Cmd::Fullscreen, _) => crate::window::toggle_fullscreen(ctx),
            (Cmd::Quit, _) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            (Cmd::All, Some(o)) => o.select_all(),
            (Cmd::Fit, Some(o)) => o.view = None,
            (Cmd::Preview, Some(_)) => self.toggle_preview(),
            (Cmd::Escape, Some(_)) if self.preview.on => self.toggle_preview(),
            (Cmd::Escape, o) => {
                if !self.canvas.cancel() {
                    match o {
                        Some(o) if self.tool == Tool::Select => o.select(vec![]),
                        _ => self.tool = Tool::Select,
                    }
                }
            }
            (Cmd::Repair, Some(o)) if !self.running.iter().any(|r| r.0 == Slot::Repair) => {
                let (doc, problems) = (o.doc().clone(), o.chosen());
                self.background(ctx, Slot::Repair, tr("Готую виправлення…"), move || Event::Repaired(Fix { repaired: repair(&doc, &problems), doc }));
            }
            (Cmd::Node(act), Some(o)) if self.tool == Tool::Node => {
                self.canvas.nodes.sync(o);
                self.canvas.nodes.act(o, act, self.canvas.set.radius);
            }
            // у режимі вузлів клавіші правлять вибрані вузли, а не весь об'єкт
            (Cmd::Delete, Some(o)) if self.tool == Tool::Node && !self.canvas.nodes.ids.is_empty() => {
                self.canvas.nodes.sync(o);
                self.canvas.nodes.act(o, NodeAct::Delete, 0.0);
            }
            (Cmd::Nudge(x, y), Some(o)) if self.tool == Tool::Node && !self.canvas.nodes.ids.is_empty() => {
                self.canvas.nodes.sync(o);
                self.canvas.nodes.nudge(o, rizak_core::pt(x as f64, y as f64) * self.canvas.set.step);
            }
            (Cmd::Delete | Cmd::Duplicate | Cmd::Copy | Cmd::Cut | Cmd::Paste | Cmd::Nudge(..) | Cmd::Group | Cmd::Ungroup | Cmd::UngroupAll | Cmd::Order(_), Some(_)) => {
                self.change(ctx, cmd)
            }
            _ => {}
        }
    }

    fn event(&mut self, ctx: &egui::Context, slot: Slot, e: Event) {
        match e {
            Event::Picked(Some(path)) => self.leave(ctx, Next::Load { path, ask: false }),
            Event::Picked(None) => {}
            Event::Read { result: Err(e), .. } => self.error = Some(e),
            Event::Read { path, ask, result: Ok(import) } => {
                let why = import.doubt().or(ask.then(String::new));
                match (why, import.units) {
                    (None, Some(u)) => self.show_doc(path, import, u),
                    (why, units) => {
                        let size = import.doc.bounds().map(|b| (b.width(), b.height()));
                        self.question = Some(Question { path, import, why: why.unwrap_or_default(), size, units });
                    }
                }
            }
            Event::SaveTo(None) => self.stay(),
            Event::SaveTo(Some(mut path)) => {
                let Some(o) = &self.opened else { return };
                let named = path.extension().is_some();
                if !named {
                    path.as_mut_os_string().push(format!(".{}", o.format.extensions()[0]));
                }
                if Format::for_writing(&path).is_none() {
                    self.stay();
                    self.error = Some(tf!("У файл «{}» Rizak не записує. Змініть розширення на .dxf, .svg або .plt.", file_name(&path)));
                    return;
                }
                let ours = o.saved_to.as_ref().is_some_and(|s| same_file(s, &path));
                // про дописане нами розширення діалог не питав, тож могли влучити в чужий файл
                if !ours && (o.path.as_ref().is_some_and(|p| same_file(p, &path)) || !named && path.exists()) {
                    self.ask = Some(Ask::Overwrite(path));
                } else {
                    self.write(ctx, path);
                }
            }
            Event::Written { path, result: Err(e), .. } => {
                self.writing = false;
                self.stay();
                self.error = Some(tf!("Не вдалося зберегти «{}»: {}", file_name(&path), e));
            }
            Event::Written { path, doc, result: Ok(written) } => {
                self.writing = false;
                let Some(o) = &self.opened else { return };
                let ours = o.saved_to.as_ref().is_some_and(|s| same_file(s, &path));
                let mut list = if ours { vec![] } else { Format::from_path(&path).map_or(vec![], |f| o.differences(f)) };
                // у свій файл пишемо без запитань, поки не з'явиться нове зауваження
                list.extend(written.notes.iter().filter(|n| !ours || !o.agreed.iter().any(|a| gist(a) == gist(n))).cloned());
                let ready = Ready { path, doc, written };
                if list.is_empty() {
                    self.store(ctx, ready);
                } else {
                    self.ask = Some(Ask::Differs(ready, list));
                }
            }
            Event::Saved { path, doc, notes, result } => {
                self.writing = false;
                if result.is_ok() {
                    self.remember_file(&path);
                }
                match (result, &mut self.opened) {
                    (Ok(()), Some(o)) => {
                        o.saved = doc;
                        o.format = Format::from_path(&path).unwrap_or(o.format);
                        o.saved_to = Some(path);
                        o.agreed = notes;
                        if let Some(n) = self.next.take() {
                            self.leave(ctx, n);
                        }
                    }
                    (Err(e), _) => {
                        self.stay();
                        self.error = Some(tf!("Не вдалося зберегти «{}»: {}", file_name(&path), e));
                    }
                    _ => {}
                }
            }
            Event::Checked { doc, tol, problems } => {
                if let Some(o) = &mut self.opened {
                    o.set_check(doc, tol, problems);
                }
            }
            Event::Split { doc, visible, parts } => {
                if let Some(o) = &mut self.opened {
                    o.set_split(doc, visible, parts);
                }
            }
            Event::Repaired(fix) => self.fix = Some(fix).filter(|f| self.opened.as_ref().is_some_and(|o| Arc::ptr_eq(&f.doc, o.doc()))),
            Event::Done(finish) => finish(self),
            Event::Crashed => {
                self.stay();
                self.writing = false;
                if let Some(o) = &mut self.opened {
                    o.want_check &= slot != Slot::Check;
                    o.want_split &= slot != Slot::Parts;
                }
                self.error = Some(tr("Сталася внутрішня помилка. Креслення не змінилося.").into());
            }
        }
    }

    pub fn show_doc(&mut self, path: PathBuf, import: Import, units: Units) {
        let (doc, report) = import.into_mm(units);
        self.canvas.cancel();
        self.remember_file(&path);
        self.opened = Some(Opened::new(Some(path), units, doc, report));
    }

    /// Відкритий чи збережений файл — перший у списку останніх.
    fn remember_file(&mut self, path: &Path) {
        self.recent.push(path);
        self.save_settings();
    }
    /// Файл зі списку останніх. Зі списку прибираємо лише той, якого справді немає у своїй теці:
    /// файл на вийнятій флешці чи відключеному диску ще повернеться.
    pub fn open_recent(&mut self, ctx: &egui::Context, path: PathBuf) {
        if path.exists() {
            return self.leave(ctx, Next::Load { path, ask: false });
        }
        self.error = Some(tf!("Файла «{}» вже немає.", file_name(&path)));
        if path.parent().is_some_and(Path::is_dir) {
            self.recent.forget(&path);
            self.save_settings();
        }
    }

    /// Запускає перевірку й поділ, якщо їх показано, а результат застарів.
    fn refresh(&mut self, ctx: &egui::Context) {
        let Some(o) = &self.opened else { return };
        let (doc, tol) = (o.doc().clone(), self.tol);
        // поки допуск змінюють, не починаємо
        let settled = !ctx.input(|i| i.pointer.any_down());
        if self.tab == Tab::Check && settled && o.needs_check(tol) && !self.runs(Slot::Check) {
            self.background(ctx, Slot::Check, tr("Перевіряю…"), move || Event::Checked { problems: check(&doc, tol), doc, tol });
        } else if self.tab.info().parts && o.want_split && !o.split_ready() && !self.runs(Slot::Parts) {
            let visible = o.visible.clone();
            self.background(ctx, Slot::Parts, tr("Шукаю деталі…"), move || Event::Split { parts: split_parts(&doc, &visible), doc, visible });
        }
    }

    fn closing(&mut self, ctx: &egui::Context) {
        let dirty = self.opened.as_ref().is_some_and(Opened::dirty);
        if self.may_close || !(dirty || self.writing) || !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        if self.writing {
            self.next = Some(Next::Close); // закриємося, щойно допишемо файл
        } else {
            self.ask = Some(Ask::Unsaved(Next::Close));
            // згорнуте вікно запиту не покаже
            if ctx.input(|i| i.viewport().minimized) == Some(true) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
        }
    }

    /// Те, що має йти й у згорнутому вікні: eframe тоді кличе лише `logic`, без `ui`,
    /// і без цього закрив би вікно з незбереженим чи посеред запису файла.
    pub fn tick(&mut self, ctx: &egui::Context) {
        while let Ok((slot, e)) = self.events.1.try_recv() {
            self.running.retain(|r| r.0 != slot);
            self.event(ctx, slot, e);
        }
        self.closing(ctx);
        self.keep_copy(ctx);
    }

    pub fn frame(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.tick(&ctx);
        if !self.dialog_open() {
            self.offer_recovery();
        }
        let calm = !self.dialog_open();
        if let Some(path) = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_owned())).filter(|_| calm && !self.runs(Slot::File)) {
            self.leave(&ctx, Next::Load { path, ask: false });
        }
        // Esc знімає фокус ще до кадру, тому зважаємо й на попередній: він має закрити поле, а не скинути вибір
        let typing = ctx.egui_wants_keyboard_input() || self.typing;
        let watching = self.preview.on;
        if watching && calm && !typing && !egui::Popup::is_any_open(&ctx) {
            self.preview_keys(&ctx);
        }
        if let Some(o) = self.opened.as_mut().filter(|_| calm && !typing && !watching) {
            self.canvas.keys(&ctx, o, self.tool);
        }
        // Esc та інші клавіші відкритого списку чи меню належать йому
        let mut cmd = if calm && !egui::Popup::is_any_open(&ctx) { shortcut(&ctx, typing) } else { None };

        let p = theme::of(ui);
        let bar = Frame::new().fill(p.panel).inner_margin(egui::Margin::symmetric(8, 6));
        let top = egui::Panel::top("toolbar").frame(bar).show(ui, |ui| cmd = self.toolbar(ui).or(cmd));
        crate::window::remember_bar(&ctx, top.response.rect);
        egui::Panel::bottom("status").frame(bar.inner_margin(egui::Margin::symmetric(12, 5))).show(ui, |ui| self.status(ui));
        if watching {
            egui::Panel::bottom("preview").frame(bar.inner_margin(egui::Margin::symmetric(12, 6))).show(ui, |ui| self.preview_bar(ui));
        }
        if self.opened.is_some() {
            egui::Panel::left("tools").frame(bar.inner_margin(6)).resizable(false).exact_size(46.0).show(ui, |ui| {
                ui.add_enabled_ui(!watching, |ui| cmd = self.tools(ui).or(cmd));
            });
            egui::Panel::right("side").frame(bar.inner_margin(0)).default_size(330.0).size_range(270.0..=520.0).show(ui, |ui| cmd = self.side(ui).or(cmd));
        }
        // у перегляді креслення не правлять: невидима зміна пішла б у різ
        if let Some(c) = cmd.filter(|c| !watching || matches!(c, Cmd::New | Cmd::Open | Cmd::Save | Cmd::SaveAs | Cmd::Fit | Cmd::Preview | Cmd::Escape | Cmd::Help | Cmd::Fullscreen | Cmd::Quit)) {
            self.run(&ctx, c);
        }
        self.refresh_route(&ctx);
        self.refresh(&ctx);
        self.watch_nest();
        egui::CentralPanel::no_frame().show(ui, |ui| match &mut self.opened {
            Some(_) if self.preview.on => self.preview_canvas(ui),
            Some(o) => {
                let (cursor, resp) = self.canvas.show(ui, o, self.tool, self.tab.info().overlay);
                self.cursor = cursor;
                if let Some(at) = self.canvas.text_at.take() {
                    self.textbox.start(at);
                }
                let mut picked = None;
                if self.canvas.draft.points.is_empty() {
                    resp.context_menu(|ui| picked = self.menu(ui));
                }
                if let Some(c) = picked {
                    self.run(&ctx, c);
                }
            }
            None => {
                ui.painter().rect_filled(ui.max_rect(), 0.0, p.canvas);
                let work = self.work().map(str::to_owned);
                ui.vertical_centered(|ui| {
                    ui.add_space((ui.available_height() * 0.5 - 90.0).max(0.0));
                    ui.label(RichText::new("Rizak").size(34.0).strong().color(p.accent));
                    ui.add_space(14.0);
                    if let Some(w) = work {
                        ui.spinner();
                        ui.label(w);
                    } else {
                        if self.primary(ui, tr("Відкрити файл…"), true) {
                            self.run(&ctx, Cmd::Open);
                        }
                        ui.add_space(4.0);
                        if ui.button(tr("Нове креслення")).clicked() {
                            self.run(&ctx, Cmd::New);
                        }
                        if takes_drops() {
                            ui.add_space(4.0);
                            ui.label(RichText::new(tr("або перетягніть файл сюди")).color(p.weak));
                        }
                        ui.add_space(8.0);
                        if let Some(path) = self.recent_list(ui) {
                            self.open_recent(&ctx, path);
                        }
                    }
                });
            }
        });
        if let Some(e) = self.canvas.error() {
            self.error.get_or_insert(tf!("Відеокарта не змогла показати креслення: {}", e));
        }
        if let Some(e) = self.opened.as_mut().and_then(|o| o.failed.take()) {
            self.error = Some(e);
        }
        self.dialogs(&ctx);
        self.window_edges(&ctx);
        self.typing = ctx.egui_wants_keyboard_input();
        let title = self.opened.as_ref().map_or("Rizak".into(), Opened::title);
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    /// Головна дія — акцентним кольором.
    pub fn primary(&self, ui: &mut egui::Ui, text: &str, enabled: bool) -> bool {
        let p = theme::of(ui);
        let button = egui::Button::new(RichText::new(text).color(p.on_accent).strong()).fill(p.accent).min_size(vec2(0.0, 32.0));
        ui.add_enabled(enabled, button).clicked()
    }
}

/// На Wayland winit не передає перетягнутих файлів, тож там цього й не обіцяємо.
fn takes_drops() -> bool {
    let wayland = || ["WAYLAND_DISPLAY", "WAYLAND_SOCKET"].iter().any(|v| std::env::var_os(v).is_some_and(|v| !v.is_empty()));
    !(cfg!(all(unix, not(target_os = "macos"))) && wayland())
}

/// Розширення для діалогу файлів: він розрізняє великі й малі літери.
fn endings(ext: &[&str]) -> Vec<String> {
    ext.iter().flat_map(|e| [e.to_string(), e.to_uppercase()]).collect()
}

/// Чи давати вікну збереження перелік видів файла. На macOS до 11 — ні: там він потребує системної бібліотеки,
/// якої ще немає, і програма впала б. Вид файла однаково визначає розширення в назві.
pub fn save_kinds() -> bool {
    !cfg!(target_os = "macos") || Path::new("/System/Library/Frameworks/UniformTypeIdentifiers.framework").exists()
}

/// Зауваження без кількості наприкінці: «…: 5» і «…: 6» — те саме.
fn gist(note: &str) -> &str {
    note.rsplit_once(": ").filter(|(_, n)| n.bytes().all(|b| b.is_ascii_digit())).map_or(note, |x| x.0)
}

impl eframe::App for App {
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.end_copy(self.may_close);
    }

    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.tick(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        #[cfg(debug_assertions)]
        let start = std::time::Instant::now();
        self.frame(ui);
        #[cfg(debug_assertions)]
        if let Some(mut script) = self.script.take() {
            script.cpu = start.elapsed();
            script.step(ui.ctx(), self);
            self.script = Some(script);
        }
    }

    #[cfg(debug_assertions)]
    fn raw_input_hook(&mut self, _: &egui::Context, input: &mut egui::RawInput) {
        // без фокуса вікна поля не беруть тексту, а знімок робимо й у тлі
        input.focused |= self.script.is_some();
        input.events.extend(self.script.as_mut().and_then(|s| s.input.pop_front()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::opened::tests::opened;
    use crate::testing::{CTRL, CTRL_SHIFT, Window};

    fn read(path: &Path) -> Result<Import, String> {
        rizak_formats::read_any(path, load(path)?)
    }

    #[test]
    fn cyrillic_has_no_logical_key() {
        // на цьому тримається підстановка клавіші за її місцем
        assert!("йцукенгшщзхїфівапролджєячсмитьбюґЯФІ".chars().all(|c| Key::from_name(&c.to_string()).is_none()));
    }

    #[test]
    fn shortcuts() {
        let mut w = Window::with(opened());
        w.key(CTRL, Key::A);
        assert_eq!(w.opened().selected.len(), 3);
        w.key(Modifiers::NONE, Key::Escape);
        assert!(w.opened().selected.is_empty());
        w.key(Modifiers::NONE, Key::M);
        assert_eq!(w.app.tool, Tool::Ruler);
        w.key(Modifiers::NONE, Key::Escape);
        assert_eq!(w.app.tool, Tool::Select);
        let less = Document { objects: vec![], ..(**w.opened().doc()).clone() };
        w.opened().apply(less);
        for (m, k, n) in [(CTRL, Key::Z, 3), (CTRL_SHIFT, Key::Z, 0), (CTRL, Key::Z, 3), (CTRL, Key::Y, 0)] {
            w.key(m, k);
            assert_eq!(w.opened().doc().objects.len(), n, "{m:?} {k:?}");
        }
        w.opened().view = Some(crate::scene::View { center: rizak_core::pt(9.0, 9.0), zoom: 9.0 });
        w.key(Modifiers::NONE, Key::F);
        assert!(w.opened().view.unwrap().zoom != 9.0);
    }

    #[test]
    fn backspace_deletes_but_not_while_typing_a_size() {
        let mut w = Window::with(opened());
        let all = w.opened().doc().objects.len();
        w.key(CTRL, Key::A);
        w.key(Modifiers::NONE, Key::Backspace);
        assert!(all > 0 && w.opened().doc().objects.is_empty(), "на Mac «delete» — це Backspace");
        w.key(CTRL, Key::Z);
        assert_eq!(w.opened().doc().objects.len(), all);
    }

    #[test]
    fn quit_goes_through_the_same_question() {
        let mut w = Window::with(opened());
        let quit = egui::Event::Key { key: Key::Q, physical_key: Some(Key::Q), pressed: true, repeat: false, modifiers: CTRL };
        let out = w.frame(vec![egui::Event::ModifiersChanged(CTRL), quit]);
        // саме Close, а не вихід із процесу: його перехоплює `closing`
        assert!(out.viewport_output.values().any(|v| v.commands.contains(&egui::ViewportCommand::Close)));
    }

    #[test]
    fn close_and_open_ask_about_unsaved() {
        let mut w = Window::with(opened());
        let same = (**w.opened().doc()).clone();
        w.opened().apply(same);
        let mut input = egui::RawInput::default();
        input.viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
        let mut out = w.ctx.run_ui(input, |ui| w.app.frame(ui));
        out.textures_delta.clear();
        let sent = |out: &egui::FullOutput, c| out.viewport_output.values().any(|v| v.commands.contains(&c));
        assert!(sent(&out, egui::ViewportCommand::CancelClose) && matches!(w.app.ask, Some(Ask::Unsaved(Next::Close))));
        w.app.ask = None;
        w.app.event(&w.ctx.clone(), Slot::File, Event::Picked(Some("інший.dxf".into())));
        assert!(matches!(w.app.ask, Some(Ask::Unsaved(Next::Load { .. }))) && !w.app.runs(Slot::File));
    }

    /// Відкритий файл стає першим у списку останніх і переживає перезапуск; зниклий зі списку прибирається.
    #[test]
    fn opened_files_are_remembered() {
        let dir = std::env::temp_dir().join(format!("rizak-recent-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (settings, file) = (dir.join("settings.txt"), dir.join("рамка.svg"));
        std::fs::write(&file, r#"<svg xmlns="http://www.w3.org/2000/svg" width="10mm" height="10mm" viewBox="0 0 10 10"><path d="M0 0H10V10Z"/></svg>"#).unwrap();
        let mut w = Window::new();
        w.app = App::new(&w.ctx, None).remember(Some(settings.clone()));
        let ctx = w.ctx.clone();
        w.app.open_recent(&ctx, file.clone());
        w.settle();
        assert_eq!((w.app.error.take(), w.app.recent.files()), (None, std::slice::from_ref(&file)));
        assert_eq!(App::new(&ctx, None).remember(Some(settings.clone())).recent.files(), std::slice::from_ref(&file));
        std::fs::remove_file(&file).unwrap();
        w.app.open_recent(&ctx, file);
        assert!(w.app.error.take().is_some_and(|e| e.contains("вже немає")) && w.app.recent.files().is_empty());
        assert!(App::new(&ctx, None).remember(Some(settings)).recent.files().is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// F1 відкриває довідку й закриває її; діє й тоді, коли курсор у полі вводу.
    #[test]
    fn f1_opens_help() {
        let mut w = Window::with(opened());
        w.key(Modifiers::NONE, Key::F1);
        assert!(w.app.help.is_open() && w.find("Перші кроки").is_some());
        w.key(Modifiers::NONE, Key::F1);
        assert!(!w.app.help.is_open());
        w.press("?");
        assert!(w.app.help.is_open());
        w.key(Modifiers::NONE, Key::Escape);
        assert!(!w.app.help.is_open());
    }

    /// Файл станка на повільній флешці: вікно чекає на нього, а не обриває запис.
    #[test]
    fn window_waits_for_the_machine_file() {
        let mut w = Window::new();
        w.opened().create(rizak_core::Shape::rect(rizak_core::pt(10.0, 10.0), rizak_core::pt(60.0, 60.0)).unwrap());
        w.app.materials = Materials::parse("material=Проба\nown_material=60/20/1/air=on // // Проба\n");
        w.key(Modifiers::NONE, Key::F5);
        w.settle();
        let (route, ctx) = (w.app.drawn().unwrap(), w.ctx.clone());
        let dir = std::env::temp_dir().join(format!("rizak-wait-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        w.app.record(&ctx, &dir.join("a.rd"), route.clone());
        assert!(w.app.writing, "поки файл пишеться, вікно не закривається");
        w.app.next = Some(Next::Close); // так лишає closing(), коли вікно закривають під час запису
        w.settle();
        // креслення ще не збережене, тож після запису питаємо про нього
        assert!(dir.join("a.rd").exists() && !w.app.writing && !w.app.may_close && matches!(w.app.ask.take(), Some(Ask::Unsaved(Next::Close))));
        // запис не вдався: мовчки не закриваємось
        w.app.record(&ctx, &dir.join("немає").join("b.rd"), route);
        w.app.next = Some(Next::Close);
        w.settle();
        assert!(w.app.error.take().is_some() && !w.app.writing && w.app.next.is_none() && w.app.ask.is_none() && !w.app.may_close);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Згорнуте вікно: eframe кличе лише `logic`. Закрити його з панелі завдань — не втратити роботу.
    #[test]
    fn minimized_window_still_asks_before_closing() {
        let closing = |w: &mut Window| {
            let info = egui::ViewportInfo { minimized: Some(true), events: vec![egui::ViewportEvent::Close], ..Default::default() };
            let input = egui::RawInput { viewports: [(egui::ViewportId::ROOT, info)].into_iter().collect(), ..Default::default() };
            let out = w.ctx.run_logic(&input, |ctx| eframe::App::logic(&mut w.app, ctx, &mut eframe::Frame::_new_kittest()));
            out.viewport_commands.get(&egui::ViewportId::ROOT).cloned().unwrap_or_default()
        };
        let mut w = Window::new();
        assert!(closing(&mut w).is_empty() && w.app.ask.is_none(), "порожнє закривається без питань");
        w.opened().create(rizak_core::Shape::rect(rizak_core::pt(10.0, 10.0), rizak_core::pt(60.0, 60.0)).unwrap());
        let commands = closing(&mut w);
        assert!(commands.contains(&egui::ViewportCommand::CancelClose) && commands.contains(&egui::ViewportCommand::Minimized(false)), "{commands:?}");
        assert!(matches!(w.app.ask.take(), Some(Ask::Unsaved(Next::Close))));
        // посеред запису файла станка: чекаємо на нього, а не обриваємо
        w.app.writing = true;
        assert!(closing(&mut w).contains(&egui::ViewportCommand::CancelClose) && matches!(w.app.next, Some(Next::Close)));
    }

    /// Файл на вийнятій флешці лишається у списку останніх; зниклий зі своєї теки — ні.
    #[test]
    fn recent_file_on_a_missing_disk_is_kept() {
        let mut w = Window::new();
        let dir = std::env::temp_dir().join(format!("rizak-unplugged-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (gone, unplugged) = (dir.join("gone.dxf"), dir.join("немає теки").join("a.dxf"));
        w.app.recent.push(&gone);
        w.app.recent.push(&unplugged);
        let ctx = w.ctx.clone();
        w.app.open_recent(&ctx, unplugged.clone());
        assert!(w.app.error.take().is_some() && w.app.recent.files().len() == 2);
        w.app.open_recent(&ctx, gone);
        assert!(w.app.error.take().is_some() && w.app.recent.files() == [unplugged]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn original_is_not_overwritten_silently() {
        let mut w = Window::with(opened());
        let ctx = w.ctx.clone();
        w.app.event(&ctx, Slot::File, Event::SaveTo(Some("/тека/рамка.dxf".into())));
        assert!(matches!(w.app.ask, Some(Ask::Overwrite(_))) && !w.app.writing);
        w.app.ask = None;
        w.app.event(&ctx, Slot::File, Event::SaveTo(Some("/тека/рамка".into())));
        assert!(matches!(w.app.ask, Some(Ask::Overwrite(_))), "без розширення — той самий файл");
        w.app.ask = None;
        w.app.event(&ctx, Slot::File, Event::SaveTo(Some("/тека/рамка.cdr".into())));
        assert!(w.app.error.take().is_some_and(|e| e.contains(".svg")) && !w.app.runs(Slot::File), "невідомий формат");
    }

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("rizak-app-{}-{name}", std::process::id()))
    }

    #[test]
    fn differences_are_shown_before_writing() {
        let mut w = Window::with(opened());
        let ctx = w.ctx.clone();
        w.opened().report.skipped = 2;
        let mut d = (**w.opened().doc()).clone();
        d.layers[0].name = "різ/1".into();
        w.opened().apply(d);
        let path = temp("differs.dxf");
        w.app.event(&ctx, Slot::File, Event::SaveTo(Some(path.clone())));
        w.settle();
        let Some(Ask::Differs(ready, list)) = w.app.ask.take() else { panic!("не спитали") };
        assert!(list.len() == 2 && list[0].contains("2 об'єкти") && list[1].contains("«різ/1»"), "{list:?}");
        assert!(!path.exists() && w.opened().dirty(), "до підтвердження файла немає");
        w.app.store(&ctx, ready);
        w.settle();
        assert!(path.exists() && !w.opened().dirty());
        // те саме зауваження вдруге не питаємо, нове — питаємо
        w.app.run(&ctx, Cmd::Nudge(1, 0));
        w.app.run(&ctx, Cmd::All);
        w.app.run(&ctx, Cmd::Nudge(1, 0));
        w.app.run(&ctx, Cmd::Save);
        w.settle();
        assert!(w.app.ask.is_none() && !w.opened().dirty(), "{:?}", w.app.error);
        let mut d = (**w.opened().doc()).clone();
        d.layers[1].name = "a:b".into();
        w.opened().apply(d);
        w.app.run(&ctx, Cmd::Save);
        w.settle();
        let _ = std::fs::remove_file(&path);
        assert!(matches!(&w.app.ask, Some(Ask::Differs(_, l)) if l.len() == 1), "нова назва");
    }

    #[test]
    fn svg_to_plt_and_dxf_keeps_size() {
        let source = temp("рамка.svg");
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="120mm" height="80mm" viewBox="0 0 120 80"><rect x="10" y="10" width="100" height="50" stroke="red" fill="none"/><circle cx="60" cy="35" r="12.5" stroke="blue" fill="none"/></svg>"#;
        std::fs::write(&source, svg).unwrap();
        let ctx = egui::Context::default();
        let app = App::new(&ctx, Some(source.clone()));
        let mut w = Window::with(opened());
        (w.ctx, w.app) = (ctx, app);
        assert!(w.app.opened.is_none(), "чекаємо на файл");
        w.settle();
        let size = |d: &Document| d.bounds().map(|b| (b.width(), b.height())).unwrap();
        let near = |a: (f64, f64)| assert!((a.0 - 100.0).abs() < 0.03 && (a.1 - 50.0).abs() < 0.03, "{a:?}");
        assert!(w.app.question.is_none() && w.app.error.is_none(), "{:?}", w.app.error);
        near(size(w.doc()));
        let ctx = w.ctx.clone();
        assert_eq!(w.opened().format, Format::Svg);
        assert!(w.opened().suggested().extension().is_some_and(|e| e == "svg"), "пропонуємо формат відкритого файла");
        for ext in ["plt", "dxf", "svg"] {
            let to = temp(&format!("вихід.{ext}"));
            w.app.event(&ctx, Slot::File, Event::SaveTo(Some(to.clone())));
            w.settle();
            if let Some(Ask::Differs(ready, _)) = w.app.ask.take() {
                w.app.store(&ctx, ready);
                w.settle();
            }
            assert!(w.app.error.is_none() && !w.opened().dirty(), "{ext}: {:?}", w.app.error);
            let import = read(&to).unwrap();
            let units = import.units.unwrap_or(Units::Mm);
            let doc = import.into_mm(units).0;
            let _ = std::fs::remove_file(&to);
            near(size(&doc));
            assert_eq!(w.opened().format, Format::from_path(&to).unwrap());
        }
        let _ = std::fs::remove_file(&source);
    }

    #[test]
    fn hidden_layers_are_not_cut() {
        let mut w = Window::with(opened());
        w.opened().show_layers(|i, _| i == 0);
        let written = Format::Plt.write(&w.opened().to_write()).unwrap();
        let doc = Format::Plt.read(written.bytes).unwrap().into_mm(Units::Mm).0;
        assert!((doc.bounds().unwrap().width() - 20.0).abs() < 0.1 && written.notes[0].contains("Сховані"), "{:?}", written.notes);
    }

    #[test]
    fn save_check_repair_split_round_trip() {
        let mut w = Window::with(opened());
        let ctx = w.ctx.clone();
        let mut d = (**w.opened().doc()).clone();
        d.objects.push(d.objects[0].clone());
        w.opened().apply(d);
        w.app.tab = Tab::Check;
        w.settle();
        assert_eq!(w.opened().chosen().len(), 1, "повтор");
        w.app.run(&ctx, Cmd::Repair);
        w.settle();
        assert_eq!(w.opened().doc().objects.len(), 4, "без підтвердження нічого не змінилося");
        let fix = w.app.fix.take().unwrap();
        assert_eq!(fix.repaired.removed, 1);
        w.opened().apply(fix.repaired.doc);
        w.app.tab = Tab::Parts;
        w.opened().want_split = true;
        w.settle();
        assert_eq!(w.opened().split.as_ref().unwrap().parts.parts.len(), 3);
        let path = temp("save.dxf");
        w.app.event(&ctx, Slot::File, Event::SaveTo(Some(path.clone())));
        assert!(w.opened().dirty());
        w.settle();
        let saved = read(&path);
        let _ = std::fs::remove_file(&path);
        assert!(!w.opened().dirty() && w.app.error.is_none(), "{:?}", w.app.error);
        assert_eq!(saved.unwrap().doc.objects.len(), 3);
    }
}
