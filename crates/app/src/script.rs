//! Лише для перевірки під час розробки, у release цього немає. RIZAK_SHOT=файл.ppm зберігає знімок вікна й закриває програму.
//! RIZAK_DO="check shot:/шлях/a.ppm light parts click:1100,500 shot:/шлях/b.ppm" — кілька кроків в одному вікні.
use crate::app::{App, Cmd, Next, Slot};
use crate::scene::View;
use crate::tabs::Tab;
use crate::tools::Tool;
use eframe::egui::{Context, Event, PointerButton, Theme, ViewportCommand, pos2};
use rizak_core::pt;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub struct Script {
    steps: VecDeque<String>,
    /// Скільки кадрів почекати до наступного кроку.
    wait: u32,
    bench: Option<Bench>,
    /// Скільки тривала наша частина кадру.
    pub cpu: Duration,
    /// Події миші для наступних кадрів, по одній на кадр.
    pub input: VecDeque<Event>,
}

struct Bench {
    zoom: bool,
    frame: u32,
    home: View,
    last: Instant,
    times: Vec<f64>,
    cpu: Vec<f64>,
}

impl Default for Script {
    fn default() -> Script {
        let env = |name| std::env::var(name).ok();
        let steps = env("RIZAK_DO").or(env("RIZAK_SHOT").map(|p| format!("shot:{p}"))).unwrap_or_default();
        Script { steps: steps.split_whitespace().map(Into::into).collect(), wait: 40, bench: None, cpu: Duration::ZERO, input: VecDeque::new() }
    }
}

impl Script {
    pub fn step(&mut self, ctx: &Context, app: &mut App) {
        if self.bench.is_some() {
            return self.measure(ctx, app);
        }
        if self.steps.is_empty() {
            return;
        }
        ctx.request_repaint();
        if app.work().is_some() {
            self.wait = 12;
        }
        if self.wait > 0 {
            self.wait -= 1;
            return;
        }
        self.wait = 12;
        let step = self.steps.pop_front().unwrap();
        let (name, value) = step.split_once(':').unwrap_or((&step, ""));
        let numbers: Vec<f64> = value.split(',').filter_map(|v| v.parse().ok()).collect();
        match (name, &mut app.opened) {
            ("shot", _) => {
                let (path, last, done) = (value.to_owned(), self.steps.is_empty(), ctx.clone());
                ctx.request_screenshot(move |img| {
                    let mut out = format!("P6 {} {} 255\n", img.width(), img.height()).into_bytes();
                    out.extend(img.pixels().iter().flat_map(|p| [p.r(), p.g(), p.b()]));
                    std::fs::write(path, out).unwrap();
                    if last {
                        done.send_viewport_cmd(ViewportCommand::Close);
                    }
                });
            }
            ("light", _) => ctx.set_theme(Theme::Light),
            ("dark", _) => ctx.set_theme(Theme::Dark),
            ("layers", _) => app.tab = Tab::Layers,
            ("check", _) => app.tab = Tab::Check,
            ("file", _) => app.tab = Tab::File,
            ("cut", _) => app.tab = Tab::Cut,
            // click:x,y — клік мишею в цій точці вікна
            ("click", _) => {
                let (pos, button, modifiers) = (pos2(numbers[0] as f32, numbers[1] as f32), PointerButton::Primary, Default::default());
                self.input.extend([
                    Event::PointerMoved(pos),
                    Event::PointerButton { pos, button, pressed: true, modifiers },
                    Event::PointerButton { pos, button, pressed: false, modifiers },
                ]);
            }
            // type:Слово — набрати в полі, де стоїть курсор
            ("type", _) => self.input.push_back(Event::Text(value.into())),
            ("parts", Some(o)) => {
                o.want_split = true;
                app.tab = Tab::Parts;
            }
            ("hide", Some(o)) => o.show_layers(|i, on| on && i != numbers[0] as usize),
            ("select", Some(o)) => o.select(numbers.iter().map(|n| *n as usize).collect()),
            ("problem", Some(o)) => o.focus_problem(numbers[0] as usize),
            ("part", Some(o)) => o.focus_part(Some(numbers[0] as usize)),
            ("ruler", _) => {
                app.tool = Tool::Ruler;
                app.canvas.ruler = Some((pt(numbers[0], numbers[1]), Some(pt(numbers[2], numbers[3]))));
            }
            ("tool", _) => app.tool = crate::tools::TOOLS.iter().find(|t| t.key.name() == value).expect("клавіша інструмента").tool,
            ("all", _) => app.run(ctx, Cmd::All),
            ("preview", _) => app.run(ctx, Cmd::Preview),
            ("fit", _) => app.run(ctx, Cmd::Fit),
            ("save", _) => app.run(ctx, Cmd::Save),
            ("undo", _) => app.run(ctx, Cmd::Undo),
            ("repair", _) => app.run(ctx, Cmd::Repair),
            ("apply", Some(o)) => {
                if let Some(f) = app.fix.take() {
                    o.apply(f.repaired.doc);
                }
            }
            ("write", _) => app.write(ctx, value.into()),
            ("quit", _) => app.go(ctx, Next::Close),
            ("pan" | "zoom", Some(o)) => {
                let home = o.view.unwrap();
                self.bench = Some(Bench { zoom: name == "zoom", frame: 0, home, last: Instant::now(), times: vec![], cpu: vec![] });
            }
            _ => panic!("невідомий крок {step}"),
        }
        assert!(!app.runs(Slot::File) || name != "quit");
    }

    /// 200 кадрів руху чи наближення в 64 рази й назад; друкує кадри за секунду й найдовший кадр.
    fn measure(&mut self, ctx: &Context, app: &mut App) {
        ctx.request_repaint();
        let (Some(b), Some(o)) = (&mut self.bench, &mut app.opened) else { return };
        if b.frame > 1 {
            b.times.push(b.last.elapsed().as_secs_f64() * 1e3);
            b.cpu.push(self.cpu.as_secs_f64() * 1e3);
        }
        b.last = Instant::now();
        b.frame += 1;
        let t = b.frame as f64 / 200.0;
        let wave = (t * std::f64::consts::PI).sin();
        o.view =
            Some(if b.zoom { View { zoom: b.home.zoom * 64f64.powf(wave), ..b.home } } else { View { center: b.home.center + pt(300.0 / b.home.zoom * wave, 0.0), ..b.home } });
        if b.frame > 200 {
            b.times.sort_by(f64::total_cmp);
            b.cpu.sort_by(f64::total_cmp);
            let (n, sum) = (b.times.len(), b.times.iter().sum::<f64>());
            let name = if b.zoom { "масштаб" } else { "рух" };
            println!("{name}: {:.0} кадрів/с, кадр: медіана {:.1} мс, 95% {:.1}, найдовший {:.1}", n as f64 / sum * 1e3, b.times[n / 2], b.times[n * 95 / 100], b.times[n - 1]);
            println!("  з них процесор: медіана {:.1} мс, 95% {:.1}, найдовший {:.1}", b.cpu[n / 2], b.cpu[n * 95 / 100], b.cpu[n - 1]);
            o.view = Some(b.home);
            self.bench = None;
        }
    }
}
