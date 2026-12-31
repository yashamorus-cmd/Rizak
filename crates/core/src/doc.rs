use crate::{Affine, Bounds, Shape};

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub name: String,
    pub color: [u8; 3],
    pub visible: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    /// Номер шару в Document::layers.
    pub layer: usize,
    pub shape: Shape,
    /// Номери груп, до яких належить об'єкт: від внутрішньої до зовнішньої. Порожньо — сам по собі.
    pub groups: Vec<u32>,
}

impl Object {
    /// Об'єкт поза групами.
    pub fn new(layer: usize, shape: Shape) -> Object {
        Object { layer, shape, groups: vec![] }
    }
}

/// Креслення. Усі розміри — у міліметрах.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Document {
    pub layers: Vec<Layer>,
    pub objects: Vec<Object>,
}

impl Document {
    /// Номер шару за назвою; нового — додає.
    pub fn layer(&mut self, name: &str) -> usize {
        self.layers.iter().position(|l| l.name == name).unwrap_or_else(|| {
            self.layers.push(Layer { name: name.to_owned(), color: [255; 3], visible: true });
            self.layers.len() - 1
        })
    }
    pub fn bounds(&self) -> Option<Bounds> {
        self.objects.iter().filter_map(|o| o.shape.bounds()).reduce(Bounds::union)
    }
    /// Однаковий масштаб усього креслення (одиниці файла → мм).
    pub fn scale(&mut self, k: f64) {
        if k != 1.0 {
            let m = Affine::scale(k, k);
            self.objects =
                self.objects.drain(..).flat_map(|o| o.shape.transform(&m).into_iter().map(move |shape| Object { layer: o.layer, shape, groups: o.groups.clone() })).collect();
        }
    }
}
