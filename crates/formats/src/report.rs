#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Об'єкт не потрапив у документ.
    Skipped,
    /// Потрапив, але зміненим.
    Changed,
    Note,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub level: Level,
    pub text: String,
    /// Порожньо, якщо стосується всього файла.
    pub layer: String,
    pub count: usize,
}

/// Що сталося з кожним об'єктом файла. Завжди seen == imported + skipped.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub items: Vec<Item>,
    /// Об'єктів у файлі, якщо розкрити всі блоки.
    pub seen: usize,
    pub imported: usize,
    pub skipped: usize,
}

impl Report {
    pub fn add(&mut self, level: Level, text: impl Into<String>, layer: &str) {
        self.add_many(level, text, layer, 1);
    }
    pub fn add_many(&mut self, level: Level, text: impl Into<String>, layer: &str, count: usize) {
        let text = text.into();
        match self.items.iter_mut().find(|i| i.level == level && i.layer == layer && i.text == text) {
            Some(i) => i.count += count,
            None => self.items.push(Item { level, text, layer: layer.to_owned(), count }),
        }
    }
    pub fn of(&self, level: Level) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(move |i| i.level == level)
    }
}
