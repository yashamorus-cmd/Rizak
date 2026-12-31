//! Вкладки бічної панелі. Нова — рядок у TABS і метод App, що її малює.
use crate::app::{App, Cmd};
use crate::canvas::Overlay;
use eframe::egui::Ui;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tab {
    Layers,
    Check,
    File,
    Parts,
    Nest,
    Cut,
}

pub struct Info {
    pub tab: Tab,
    pub name: &'static str,
    pub show: fn(&mut App, &mut Ui) -> Option<Cmd>,
    /// Що показує полотно, поки вкладка відкрита.
    pub overlay: Overlay,
    /// Потрібен свіжий поділ на деталі.
    pub parts: bool,
}

/// Вкладка без команд для програми.
macro_rules! quiet {
    ($method:ident) => {
        |app, ui| {
            app.$method(ui);
            None
        }
    };
}

/// По три в рядку.
pub const TABS: [Info; 6] = [
    Info { tab: Tab::Layers, name: "Шари", show: quiet!(layers), overlay: Overlay::None, parts: false },
    Info { tab: Tab::Check, name: "Перевірка", show: App::check, overlay: Overlay::Problems, parts: false },
    Info { tab: Tab::File, name: "Файл", show: App::file, overlay: Overlay::None, parts: false },
    Info { tab: Tab::Parts, name: "Деталі", show: quiet!(parts), overlay: Overlay::Parts, parts: true },
    Info { tab: Tab::Nest, name: "Розкладка", show: quiet!(nest_tab), overlay: Overlay::Parts, parts: true },
    Info { tab: Tab::Cut, name: "Відступ і різ", show: quiet!(cut_tab), overlay: Overlay::None, parts: true },
];

impl Tab {
    pub fn info(self) -> &'static Info {
        TABS.iter().find(|t| t.tab == self).unwrap_or(&TABS[0])
    }
}
