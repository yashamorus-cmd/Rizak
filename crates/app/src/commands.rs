//! Команди правки вибраного: видалити, дублювати, буфер, зсув стрілками.
use crate::app::{App, Cmd};
use crate::opened::Opened;
use crate::text::{OBJECTS, count};
use eframe::egui;
use rizak_core::{Document, Object, Shape, duplicate, group, move_by, pt, remove, renew_groups, reorder, split_parts, tr, ungroup, ungroup_all, units, with_groups};
use std::collections::HashMap;

/// Буфер усередині програми.
#[derive(Default)]
pub struct Clip {
    pub doc: Document,
    /// Скільки разів уже вставили: кожна вставка зсувається далі.
    pasted: usize,
}

/// Копія лягає поряд з оригіналом: на стільки кроків сітки праворуч і вниз.
const ASIDE: f64 = 10.0;

impl App {
    pub fn change(&mut self, ctx: &egui::Context, cmd: Cmd) {
        self.canvas.stop();
        let step = self.canvas.set.step;
        let aside = pt(ASIDE * step, -ASIDE * step);
        let Some(o) = &mut self.opened else { return };
        if cmd == Cmd::Paste {
            self.clip.pasted += 1;
            return paste(o, &self.clip.doc, aside * self.clip.pasted as f64);
        }
        if o.selected.is_empty() {
            return;
        }
        if matches!(cmd, Cmd::Copy | Cmd::Cut) {
            let doc = o.doc();
            self.clip = Clip { doc: Document { layers: doc.layers.clone(), objects: whole_groups(doc, &o.selected) }, pasted: 0 };
            // без тексту в системному буфері Ctrl+V до програми не доходить
            ctx.copy_text(format!("Rizak: {}", count(o.selected.len(), OBJECTS)));
        }
        let edited = match cmd {
            Cmd::Delete | Cmd::Cut => Ok(remove(o.doc(), &o.selected)),
            Cmd::Group => group(o.doc(), &o.selected),
            Cmd::Ungroup => ungroup(o.doc(), &o.selected),
            Cmd::UngroupAll => ungroup_all(o.doc(), &o.selected),
            Cmd::Duplicate => duplicate(o.doc(), &o.selected, aside),
            Cmd::Nudge(x, y) => move_by(o.doc(), &o.selected, pt(x as f64 * step, y as f64 * step)),
            Cmd::Order(to) => reorder(o.doc(), &o.selected, to),
            _ => return,
        };
        o.edit(edited);
    }
}

/// Копії вибраного; групи, вибрані лише частково, копія не успадковує.
fn whole_groups(doc: &Document, sel: &[usize]) -> Vec<Object> {
    let tally = |ids: &mut dyn Iterator<Item = usize>| {
        let mut n: HashMap<u32, usize> = HashMap::new();
        ids.flat_map(|i| &doc.objects[i].groups).for_each(|g| *n.entry(*g).or_default() += 1);
        n
    };
    let (all, mine) = (tally(&mut (0..doc.objects.len())), tally(&mut sel.iter().copied()));
    let mut out: Vec<Object> = sel.iter().map(|&i| doc.objects[i].clone()).collect();
    out.iter_mut().for_each(|o| o.groups.retain(|g| all[g] == mine[g]));
    out
}

/// Шари шукаємо за назвою, бо вставляти можна і в інше креслення.
fn paste(o: &mut Opened, clip: &Document, by: rizak_core::Pt) {
    if clip.objects.is_empty() {
        return;
    }
    let mut doc = (**o.doc()).clone();
    let mut place = vec![None; clip.layers.len()];
    let first = doc.objects.len();
    let mut new = clip.objects.clone();
    renew_groups(&doc, &mut new);
    for c in new {
        let layer = *place[c.layer].get_or_insert_with(|| {
            let layer = &clip.layers[c.layer];
            doc.layers.iter().position(|l| l.name == layer.name).unwrap_or_else(|| {
                doc.layers.push(layer.clone());
                doc.layers.len() - 1
            })
        });
        doc.objects.push(Object { layer, ..c });
    }
    let new: Vec<usize> = (first..doc.objects.len()).collect();
    match move_by(&doc, &new, by) {
        Ok(e) => o.insert(e.doc, e.sel),
        Err(e) => o.failed = Some(e),
    }
}

/// Що вирівнювати як одне ціле: групи, а решту — за деталями. Кілька об'єктів усередині однієї групи — кожен сам.
pub fn groups(doc: &Document, sel: &[usize]) -> Vec<Vec<usize>> {
    let part = Document { layers: doc.layers.clone(), objects: sel.iter().map(|&i| doc.objects[i].clone()).collect() };
    let (tied, free): (Vec<usize>, Vec<usize>) = (0..sel.len()).partition(|&i| !part.objects[i].groups.is_empty());
    if tied.is_empty() {
        return pieces(doc, sel, false);
    }
    let mut out = units(&part, &tied);
    if out.len() == 1 && free.is_empty() && with_groups(doc, sel).len() > sel.len() {
        return sel.iter().map(|&i| vec![i]).collect();
    }
    out.iter_mut().flatten().for_each(|i| *i = sel[*i]);
    out.extend(pieces(doc, &free.iter().map(|&i| sel[i]).collect::<Vec<_>>(), true));
    out
}

/// Кілька деталей — кожна зі своїми отворами; якщо вибрано одну —
/// її зовнішній контур і кожен отвір окремо, щоб отвір можна було поставити посередині.
fn pieces(doc: &Document, sel: &[usize], whole: bool) -> Vec<Vec<usize>> {
    let part = Document { layers: doc.layers.clone(), objects: sel.iter().map(|&i| doc.objects[i].clone()).collect() };
    let parts = split_parts(&part, &vec![true; doc.layers.len()]);
    let single = |ids: &[usize]| ids.iter().map(|&i| vec![i]).collect::<Vec<_>>();
    let mut out: Vec<Vec<usize>> = parts.parts.iter().map(|p| p.outline.iter().chain(p.holes.iter().flatten()).chain(&p.inner).copied().collect()).collect();
    out.extend(single(&parts.loose));
    if let ([p], [], false) = (&parts.parts[..], &parts.loose[..], whole) {
        out = [p.outline.clone()].into_iter().chain(p.holes.iter().cloned()).chain(single(&p.inner)).collect();
    }
    out.iter_mut().flatten().for_each(|i| *i = sel[*i]);
    out
}

/// Коло чи відрізок із новими розмірами: міняється лише одна фігура.
pub fn replace(doc: &Document, i: usize, shape: Shape) -> Result<rizak_core::Edited, String> {
    if !shape.is_finite() {
        return Err(tr("Неправильний розмір").into());
    }
    let mut doc = doc.clone();
    doc.objects[i].shape = shape;
    Ok(rizak_core::Edited { doc, sel: vec![i] })
}
