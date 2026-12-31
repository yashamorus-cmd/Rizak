use crate::Document;
use std::sync::Arc;

/// Скільки об'єктів разом можуть тримати старі стани, щоб велике креслення не з'їло пам'ять.
const MAX_KEPT: usize = 5_000_000;

/// Скасування й повернення змін. Стани зберігаються цілими, тож undo завжди точне.
pub struct History {
    now: Arc<Document>,
    past: Vec<Arc<Document>>,
    future: Vec<Arc<Document>>,
}

impl History {
    pub fn new(doc: Document) -> History {
        History { now: Arc::new(doc), past: vec![], future: vec![] }
    }
    pub fn doc(&self) -> &Arc<Document> {
        &self.now
    }
    pub fn apply(&mut self, doc: Document) {
        self.past.push(std::mem::replace(&mut self.now, Arc::new(doc)));
        self.future.clear();
        // останній крок назад лишаємо завжди
        while self.past.len() > 1 && self.past.iter().map(|d| d.objects.len()).sum::<usize>() > MAX_KEPT {
            self.past.remove(0);
        }
    }
    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
    pub fn undo(&mut self) -> bool {
        self.past.pop().map(|d| self.future.push(std::mem::replace(&mut self.now, d))).is_some()
    }
    pub fn redo(&mut self) -> bool {
        self.future.pop().map(|d| self.past.push(std::mem::replace(&mut self.now, d))).is_some()
    }
}
