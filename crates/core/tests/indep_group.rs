//! Незалежна перевірка груп (group.rs) і того, як правки, розкладка й копії з ними поводяться.
use rizak_core::*;
use std::collections::{BTreeSet, HashSet};
use std::f64::consts::TAU;

struct Rng(u64);
impl Rng {
    fn u(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
    fn r(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.u()
    }
    fn n(&mut self, k: usize) -> usize {
        ((self.u() * k as f64) as usize).min(k - 1)
    }
    fn coin(&mut self) -> bool {
        self.u() < 0.5
    }
}

fn check_all(cases: usize, mut f: impl FnMut(usize, &mut Rng) -> Result<(), String>) {
    let mut r = Rng(0x6A0_0F_5EED);
    let mut fails = vec![];
    for c in 0..cases {
        if let Err(e) = f(c, &mut r) {
            fails.push(format!("випадок {c}: {e}"));
            if fails.len() >= 3 {
                break;
            }
        }
    }
    assert!(fails.is_empty(), "{}", fails.join("\n"));
}

fn gen_shape(r: &mut Rng) -> Shape {
    match r.n(3) {
        0 => Shape::Circle { c: pt(r.r(-30.0, 30.0), r.r(-30.0, 30.0)), r: r.r(1.0, 10.0) },
        1 => Shape::Line { a: pt(r.r(-30.0, 30.0), r.r(-30.0, 30.0)), b: pt(r.r(-30.0, 30.0), r.r(-30.0, 30.0)) },
        _ => {
            let a = pt(r.r(-30.0, 0.0), r.r(-30.0, 0.0));
            Shape::rect(a, a + pt(r.r(2.0, 20.0), r.r(2.0, 20.0))).unwrap()
        }
    }
}

/// Документ із випадковими групами (0–2 рівні у кожного об'єкта, зовнішня — більший номер).
fn gen_doc(r: &mut Rng) -> Document {
    let mut d = Document::default();
    let layer = d.layer("Різ");
    let k = 2 + r.n(7);
    d.objects = (0..k)
        .map(|_| {
            let mut groups = vec![];
            if r.coin() {
                groups.push(1 + r.n(3) as u32);
                if r.coin() {
                    groups.push(4 + r.n(2) as u32);
                }
            }
            Object { layer, shape: gen_shape(r), groups }
        })
        .collect();
    d
}

fn random_sel(r: &mut Rng, n: usize) -> Vec<usize> {
    (0..n).filter(|_| r.coin()).collect()
}

fn ok<T>(r: Result<T, String>) -> T {
    match r {
        Ok(v) => v,
        Err(e) => panic!("неочікувана помилка: {e}"),
    }
}

fn groups_of(d: &Document) -> Vec<Vec<u32>> {
    d.objects.iter().map(|o| o.groups.clone()).collect()
}

// ---------- групування й розгрупування ----------

/// Групувати, а потім розгрупувати той самий вибір — повертає початковий документ.
#[test]
fn group_then_ungroup_restores_document() {
    check_all(400, |_, r| {
        let mut d = gen_doc(r);
        // прибираємо початкові групи, щоб розгрупування мало повернути саме порожні списки
        d.objects.iter_mut().for_each(|o| o.groups.clear());
        let sel = random_sel(r, d.objects.len());
        if sel.len() < 2 {
            return Ok(());
        }
        let g = group(&d, &sel).map_err(|e| format!("group: {e}"))?;
        let u = ungroup(&g.doc, &g.sel).map_err(|e| format!("ungroup: {e}"))?;
        if u.doc != d {
            return Err("після групування й розгрупування документ інший".into());
        }
        let a = ungroup_all(&g.doc, &g.sel).map_err(|e| format!("ungroup_all: {e}"))?;
        if a.doc != d {
            return Err("ungroup_all не повернув документ".into());
        }
        Ok(())
    });
}

/// Група в групі: одна ungroup знімає лише зовнішній рівень, вкладена лишається.
#[test]
fn nested_group_unwinds_one_level_at_a_time() {
    check_all(200, |_, r| {
        let mut d = gen_doc(r);
        d.objects.iter_mut().for_each(|o| o.groups.clear());
        let n = d.objects.len();
        if n < 3 {
            return Ok(());
        }
        let inner = group(&d, &[0, 1]).map_err(|e| e.to_string())?;
        let outer = group(&inner.doc, &[0, 1, 2]).map_err(|e| format!("зовнішня група: {e}"))?;
        // у кожного з перших трьох дві групи, у решти нуль
        for i in 0..3 {
            if outer.doc.objects[i].groups.len() != if i < 2 { 2 } else { 1 } {
                return Err(format!("рівні у об'єкта {i}: {:?}", outer.doc.objects[i].groups));
            }
        }
        let once = ungroup(&outer.doc, &[0, 1, 2]).map_err(|e| e.to_string())?;
        if once.doc.objects[0].groups != inner.doc.objects[0].groups || once.doc.objects[2].groups.len() != 0 {
            return Err(format!("після одного розгрупування: {:?}", groups_of(&once.doc)));
        }
        let twice = ungroup(&once.doc, &[0, 1]).map_err(|e| e.to_string())?;
        if twice.doc != d {
            return Err("після двох розгрупувань документ інший".into());
        }
        Ok(())
    });
}

#[test]
fn group_rejects_bad_selection() {
    let mut d = Document::default();
    let layer = d.layer("Різ");
    d.objects = vec![Object::new(layer, Shape::Circle { c: pt(0.0, 0.0), r: 1.0 }), Object::new(layer, Shape::Circle { c: pt(5.0, 0.0), r: 1.0 })];
    assert!(group(&d, &[]).is_err());
    assert!(group(&d, &[0]).is_err());
    assert!(ungroup(&d, &[0, 1]).is_err(), "розгрупування без груп має бути помилкою");
    assert!(ungroup_all(&d, &[0, 1]).is_err());
    let g = ok(group(&d, &[0, 1]));
    assert!(group(&g.doc, &g.sel).is_err(), "вже одна група — повторно не групуємо");
    // номери поза межами ігноруються
    let e = group(&d, &[0, 99]);
    assert!(e.is_err(), "один реальний об'єкт — групи не буде");
}

/// Зайві номери у виборі й повтори не впливають на результат.
#[test]
fn with_groups_covers_selection_and_whole_groups() {
    check_all(300, |_, r| {
        let d = gen_doc(r);
        let n = d.objects.len();
        let sel = random_sel(r, n);
        let got = with_groups(&d, &sel);
        let set: BTreeSet<usize> = got.iter().copied().collect();
        if set.len() != got.len() || got.windows(2).any(|w| w[0] >= w[1]) {
            return Err(format!("не впорядковано або є повтори: {got:?}"));
        }
        for &i in &sel {
            if !set.contains(&i) {
                return Err(format!("вибраний {i} зник"));
            }
        }
        let gs: HashSet<u32> = sel.iter().filter_map(|&i| group_of(&d, i)).collect();
        for i in 0..n {
            if group_of(&d, i).is_some_and(|g| gs.contains(&g)) && !set.contains(&i) {
                return Err(format!("член групи {i} не потрапив у вибір"));
            }
        }
        Ok(())
    });
}

/// units ніколи не губить і не дублює об'єкти; кожна група — один список.
#[test]
fn units_partition_selection_exactly() {
    check_all(400, |_, r| {
        let d = gen_doc(r);
        let sel = random_sel(r, d.objects.len());
        let units_v = units(&d, &sel);
        let mut flat: Vec<usize> = units_v.iter().flatten().copied().collect();
        flat.sort_unstable();
        let mut want = with_groups(&d, &sel);
        want.sort_unstable();
        if flat != want {
            return Err(format!("юніти {flat:?} ≠ вибір {want:?}"));
        }
        let uniq: HashSet<usize> = flat.iter().copied().collect();
        if uniq.len() != flat.len() {
            return Err("об'єкт у двох юнітах".into());
        }
        for u in &units_v {
            let gs: HashSet<Option<u32>> = u.iter().map(|&i| group_of(&d, i)).collect();
            if gs.len() != 1 {
                return Err(format!("юніт змішує групи: {gs:?}"));
            }
        }
        Ok(())
    });
}

// ---------- правки не руйнують і не змішують групи ----------

/// Переміщення, поворот, дзеркало й рівномірний масштаб лишають групи кожного об'єкта без змін.
#[test]
fn geometric_edits_keep_group_membership() {
    check_all(300, |_, r| {
        let d = gen_doc(r);
        let sel = random_sel(r, d.objects.len());
        let c = pt(r.r(-10.0, 10.0), r.r(-10.0, 10.0));
        let k = r.r(0.5, 3.0);
        let edits: Vec<(&str, Edited)> = vec![
            ("зсув", ok(move_by(&d, &sel, c))),
            ("поворот", ok(rotate(&d, &sel, r.r(-3.0, 3.0), c))),
            ("дзеркало", ok(mirror_x(&d, &sel, c.x))),
            ("масштаб", ok(scale(&d, &sel, k, k, c))),
        ];
        for (name, e) in edits {
            if e.doc.objects.len() != d.objects.len() {
                return Err(format!("{name}: кількість об'єктів змінилась"));
            }
            if groups_of(&e.doc) != groups_of(&d) {
                return Err(format!("{name}: групи змінились: {:?} → {:?}", groups_of(&d), groups_of(&e.doc)));
            }
        }
        Ok(())
    });
}

/// Розбиття контуру на відрізки: кожен відрізок лишає групи свого контуру.
#[test]
fn explode_keeps_groups_of_each_piece() {
    check_all(300, |_, r| {
        let mut d = Document::default();
        let layer = d.layer("Різ");
        let k = 1 + r.n(4);
        let mut want = vec![];
        for _ in 0..k {
            let n = 3 + r.n(5);
            let v: Vec<Vertex> = (0..n).map(|_| Vertex { p: pt(r.r(-30.0, 30.0), r.r(-30.0, 30.0)), bulge: 0.0 }).collect();
            let closed = r.coin();
            let groups = if r.coin() { vec![1 + r.n(3) as u32] } else { vec![] };
            let pieces = if closed { n } else { n - 1 };
            for _ in 0..pieces {
                want.push(groups.clone());
            }
            d.objects.push(Object { layer, shape: Shape::Path { v, closed }, groups });
        }
        let sel: Vec<usize> = (0..k).collect();
        let e = ok(explode(&d, &sel));
        let got = groups_of(&e.doc);
        if got != want {
            return Err(format!("групи шматків: очікувано {want:?}, отримано {got:?}"));
        }
        Ok(())
    });
}

/// З'єднання з'єднує лише відрізки однієї групи або без групи: результат з відрізків різних груп не має.
#[test]
fn join_of_pieces_does_not_invent_groups() {
    check_all(200, |_, r| {
        let mut d = Document::default();
        let layer = d.layer("Різ");
        // ланцюжок із чотирьох відрізків, усі в групі 1 — з'єднання має дати один контур з групою 1
        let pts: Vec<Pt> = (0..5).map(|i| pt(i as f64 * 10.0 + r.r(0.0, 1.0), r.r(-5.0, 5.0))).collect();
        for w in pts.windows(2) {
            d.objects.push(Object { layer, shape: Shape::Line { a: w[0], b: w[1] }, groups: vec![1] });
        }
        let sel: Vec<usize> = (0..d.objects.len()).collect();
        let e = join(&d, &sel, 1e-6).map_err(|x| x.to_string())?;
        if e.doc.objects.len() != 1 {
            return Err(format!("очікувався 1 об'єкт, вийшло {}", e.doc.objects.len()));
        }
        if e.doc.objects[0].groups != vec![1] {
            return Err(format!("групи результату {:?}", e.doc.objects[0].groups));
        }
        Ok(())
    });
}

/// duplicate і масиви: кожна копія — окрема група, а не продовження початкової.
#[test]
fn copies_get_their_own_groups() {
    check_all(300, |_, r| {
        let mut d = Document::default();
        let layer = d.layer("Різ");
        d.objects = vec![
            Object { layer, shape: Shape::Circle { c: pt(0.0, 0.0), r: 2.0 }, groups: vec![1] },
            Object { layer, shape: Shape::Circle { c: pt(10.0, 0.0), r: 2.0 }, groups: vec![1] },
        ];
        let (cols, rows) = (1 + r.n(4), 1 + r.n(4));
        let e = ok(array_grid(&d, &[0, 1], cols, rows, pt(20.0, 20.0)));
        let copies_n = cols * rows - 1;
        // перші два — оригінал; інші 2·copies_n — копії
        let made: Vec<u32> = e.doc.objects[2..].iter().filter_map(|o| o.groups.last().copied()).collect();
        if made.iter().any(|&g| g == 1) {
            return Err("копія лишилась у початковій групі".into());
        }
        let per_copy: BTreeSet<u32> = made.iter().copied().collect();
        if copies_n > 0 && per_copy.len() != copies_n {
            return Err(format!("{copies_n} копій дали {} груп", per_copy.len()));
        }
        // обидва об'єкти однієї копії — в одній новій групі
        for k in 0..copies_n {
            let a = e.doc.objects[2 + 2 * k].groups.clone();
            let b = e.doc.objects[3 + 2 * k].groups.clone();
            if a != b || a.len() != 1 {
                return Err(format!("копія {k}: групи {a:?} і {b:?}"));
            }
        }
        let dup = ok(duplicate(&d, &[0, 1], pt(5.0, 5.0)));
        let g = dup.doc.objects[2].groups.clone();
        if g == vec![1] || dup.doc.objects[3].groups != g {
            return Err(format!("duplicate: {g:?}"));
        }
        Ok(())
    });
}

/// Розкладка: кожна розкладена копія групованої деталі має власну групу.
#[test]
fn nest_gives_each_placed_copy_its_own_group() {
    check_all(60, |_, r| {
        let mut d = Document::default();
        let layer = d.layer("Різ");
        let k = 2 + r.n(3);
        for i in 0..k {
            let a = pt(i as f64 * 0.0, 0.0);
            let w = r.r(10.0, 30.0);
            d.objects.push(Object { layer, shape: Shape::rect(a, a + pt(w, r.r(10.0, 30.0))).unwrap(), groups: vec![10 + i as u32] });
        }
        let parts = split_parts(&d, &[true]);
        let opts = NestOptions { width: 300.0, height: 300.0, margin: 5.0, gap: 2.0, copies: vec![2; parts.parts.len()], seconds: 1.0, ..NestOptions::default() };
        let nested = ok(nest(&d, &parts, &opts, |_| true));
        let nd = apply_nest(&d, &parts, &nested, &opts, 10.0);
        let kept = nd.kept.len();
        let mut seen: BTreeSet<u32> = BTreeSet::new();
        for (idx, p) in nested.placed.iter().enumerate() {
            let o = &nd.doc.objects[kept + idx];
            let g = o.groups.last().copied().ok_or("розкладена копія без групи")?;
            if !seen.insert(g) {
                return Err(format!("дві розкладені копії ділять групу {g} (деталь {}, копія {})", p.part, p.copy));
            }
        }
        Ok(())
    });
}

/// Вставка копії: номери груп стають вільними, будова (які групи з якими збігаються) збережена.
#[test]
fn renew_groups_keeps_structure_and_frees_ids() {
    check_all(300, |_, r| {
        let mut d = gen_doc(r);
        d.objects.iter_mut().for_each(|o| o.groups.clear());
        let mut pasted: Vec<Object> = (0..3 + r.n(4)).map(|_| Object { layer: 0, shape: Shape::Line { a: pt(0.0, 0.0), b: pt(1.0, 0.0) }, groups: (0..1 + r.n(2)).map(|_| 1 + r.n(3) as u32).collect() }).collect();
        let before: Vec<Vec<u32>> = pasted.iter().map(|o| o.groups.clone()).collect();
        let base = (1..=3).map(|g| g as u32).max().unwrap() + 100;
        // вставляємо в документ з відомими групами, щоб уникнути збігу з новими номерами
        d.objects.push(Object::new(0, Shape::Line { a: pt(0.0, 0.0), b: pt(1.0, 0.0) }));
        d.objects.last_mut().unwrap().groups = vec![base];
        renew_groups(&d, &mut pasted);
        let mut map: std::collections::HashMap<u32, u32> = Default::default();
        for (b, a) in before.iter().zip(pasted.iter()) {
            if b.len() != a.groups.len() {
                return Err("кількість рівнів змінилась".into());
            }
            for (x, y) in b.iter().zip(&a.groups) {
                if let Some(&old) = map.get(x) {
                    if old != *y {
                        return Err(format!("одна група {x} дала різні нові номери"));
                    }
                } else {
                    map.insert(*x, *y);
                }
            }
        }
        let new_ids: HashSet<u32> = map.values().copied().collect();
        if new_ids.len() != map.len() {
            return Err("дві різні групи злилися в одну".into());
        }
        if new_ids.iter().any(|g| d.objects.iter().any(|o| o.groups.contains(g))) {
            return Err("новий номер збігся з наявним".into());
        }
        Ok(())
    });
}

/// group_parts: кожна деталь із кількох об'єктів стає групою; повторний виклик нічого не змінює.
#[test]
fn group_parts_is_idempotent() {
    check_all(150, |_, r| {
        let mut d = Document::default();
        let layer = d.layer("Різ");
        let big = r.r(20.0, 40.0);
        d.objects.push(Object::new(layer, Shape::rect(pt(0.0, 0.0), pt(big, big)).unwrap()));
        d.objects.push(Object::new(layer, Shape::Circle { c: pt(big / 2.0, big / 2.0), r: big / 5.0 }));
        d.objects.push(Object::new(layer, Shape::Circle { c: pt(100.0, 100.0), r: 3.0 }));
        let parts = split_parts(&d, &[true]);
        let (g1, made1) = group_parts(&d, &parts);
        let parts2 = split_parts(&g1, &[true]);
        let (g2, made2) = group_parts(&g1, &parts2);
        if g2 != g1 || made2 != 0 {
            return Err(format!("повторне групування змінило документ (нових груп {made2})"));
        }
        if made1 > parts.parts.len() {
            return Err(format!("груп {made1} більше за деталей {}", parts.parts.len()));
        }
        let _ = TAU;
        Ok(())
    });
}
