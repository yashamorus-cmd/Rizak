use acadrust::entities::{Arc, Circle, Ellipse, EntityType, Line, LwPolyline, LwVertex, Spline as DxfSpline};
use acadrust::tables::{Layer as DxfLayer, normalize_name};
use acadrust::types::{Color, DxfVersion, Vector2, Vector3, aci_to_rgb, nearest_aci};
use acadrust::{CadDocument, DxfWriter};
use rizak_core::{Document, Pt, Shape, Spline, Vertex, tf, tr};
use std::collections::HashSet;
use std::f64::consts::{PI, TAU};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// Дугу з таким кутом і меншим DXF сплутає з повним обертом, тож це вже відрізок.
const TINY_SWEEP: f64 = 1e-8;
const FULL_SWEEP: f64 = TAU - 1e-9;
/// Найменше відношення осей еліпса, яке приймає AutoCAD.
const MIN_RATIO: f64 = 1e-6;

/// Документ (мм) → DXF R2010 з шарами.
pub fn write_dxf(doc: &Document) -> Result<Vec<u8>, String> {
    let mut out = CadDocument::with_version(DxfVersion::AC1024);
    out.header.insertion_units = 4;
    out.header.measurement = 1;
    let names = layers(doc, &mut out)?;
    let mut size: Option<rizak_core::Bounds> = None;
    out.reserve_entities(doc.objects.len());
    for (i, o) in doc.objects.iter().enumerate() {
        let layer = names.get(o.layer).ok_or_else(|| tf!("Об'єкт {} належить до шару, якого немає в документі.", i + 1))?;
        let fail = |what: &str| tf!("Об'єкт {} на шарі «{}»: {}.", i + 1, doc.layers[o.layer].name, what);
        if !o.shape.is_finite() {
            return Err(fail(tr("зіпсовані координати або розміри, зберегти його неможливо")));
        }
        let mut e = entity(&o.shape).map_err(|e| fail(tr(e)))?;
        e.common_mut().layer = layer.clone();
        out.add_entity(e).map_err(|e| fail(&e.to_string()))?;
        size = size.into_iter().chain(o.shape.bounds()).reduce(|a, b| a.union(b));
    }
    if let Some(b) = size {
        (out.header.model_space_extents_min, out.header.model_space_extents_max) = (xyz(b.min), xyz(b.max));
    }
    DxfWriter::new(&out).write_to_vec().map_err(|e| tf!("Не вдалося записати DXF: {}", e))
}

/// Шари, які у файлі матимуть іншу назву: (у документі, у файлі). Показати людині перед збереженням.
pub fn dxf_layer_renames(doc: &Document) -> Vec<(String, String)> {
    let names = layers(doc, &mut CadDocument::with_version(DxfVersion::AC1024)).unwrap_or_default();
    doc.layers.iter().zip(names).filter(|(l, n)| l.name != *n).map(|(l, n)| (l.name.clone(), n)).collect()
}

/// Додає шари й повертає їхні назви у файлі. DXF не розрізняє великі й малі літери та забороняє деякі знаки.
fn layers(doc: &Document, out: &mut CadDocument) -> Result<Vec<String>, String> {
    // шар «0» обов'язковий: якщо в документі його немає, він піде останнім
    let zero = out.layers.remove("0");
    let zero_handle = zero.as_ref().map(|l| l.handle).unwrap_or_default();
    // точні назви мають перевагу: перейменовуємо лише ті, що не можна записати як є
    let clean: Vec<String> = doc.layers.iter().map(|l| clean_name(&l.name)).collect();
    let taken: HashSet<String> = clean.iter().map(|n| normalize_name(n)).collect();
    let mut names = Vec::with_capacity(clean.len());
    for (l, base) in doc.layers.iter().zip(clean) {
        let mut name = base.clone();
        if out.layers.contains(&name) {
            let free = |s: &String| !taken.contains(&normalize_name(s)) && !out.layers.contains(s);
            name = (2..).map(|n| format!("{base}_{n}")).find(free).unwrap_or_default();
        }
        let [r, g, b] = l.color;
        let near = nearest_aci(r, g, b);
        let color = if aci_to_rgb(near) == Some((r, g, b)) { Color::Index(near) } else { Color::Rgb { r, g, b } };
        let mut layer = DxfLayer::with_color(name.clone(), color);
        layer.flags.off = !l.visible;
        if name == "0" {
            layer.handle = zero_handle;
        }
        out.layers.add(layer).map_err(|e| tf!("Шар «{}»: {}", l.name, e))?;
        names.push(name);
    }
    if let Some(zero) = zero.filter(|_| !out.layers.contains("0")) {
        out.layers.add_or_replace(zero);
    }
    Ok(names)
}

fn clean_name(name: &str) -> String {
    let s: String = name.trim().chars().map(|c| if c.is_control() || "<>/\\\":;?*|=`".contains(c) { '_' } else { c }).collect();
    if s.is_empty() { "_".into() } else { s }
}

fn xyz(p: Pt) -> Vector3 {
    Vector3::new(p.x, p.y, 0.0)
}

fn line(a: Pt, b: Pt) -> EntityType {
    EntityType::Line(Line { start: xyz(a), end: xyz(b), ..Line::new() })
}

fn path(v: impl Iterator<Item = Vertex>, closed: bool) -> EntityType {
    let vertices = v.map(|v| LwVertex::with_bulge(Vector2::new(v.p.x, v.p.y), v.bulge)).collect();
    EntityType::LwPolyline(LwPolyline { vertices, is_closed: closed, ..LwPolyline::new() })
}

/// Проміжок дуги проти годинникової: (початок, кінець) у межах одного оберту, як у DXF.
fn ccw(start: f64, sweep: f64) -> (f64, f64) {
    let from = if sweep < 0.0 { start + sweep } else { start }.rem_euclid(TAU);
    let to = from + sweep.abs();
    (from, if to > TAU { to - TAU } else { to })
}

fn entity(shape: &Shape) -> Result<EntityType, &'static str> {
    Ok(match shape {
        Shape::Line { a, b } => line(*a, *b),
        Shape::Circle { c, r } => EntityType::Circle(Circle { center: xyz(*c), radius: *r, ..Circle::new() }),
        Shape::Arc { c, r, sweep, .. } if sweep.abs() >= FULL_SWEEP => EntityType::Circle(Circle { center: xyz(*c), radius: *r, ..Circle::new() }),
        Shape::Arc { c, r, start, sweep } if sweep.abs() < TINY_SWEEP => line(*c + Pt::polar(*start) * *r, *c + Pt::polar(start + sweep) * *r),
        Shape::Arc { c, r, start, sweep } => {
            let (start_angle, end_angle) = ccw(*start, *sweep);
            EntityType::Arc(Arc { center: xyz(*c), radius: *r, start_angle, end_angle, ..Arc::new() })
        }
        Shape::Ellipse { c, u, v, start, sweep } => ellipse(*c, *u, *v, *start, *sweep),
        Shape::Path { v, closed } => path(v.iter().copied(), *closed),
        Shape::Spline(s) => spline(s)?,
    })
}

/// c + u·cos t + v·sin t → головні осі: c + a·cos s + b·sin s, де a ⟂ b, |a| ≥ |b|, s = t - t0.
fn ellipse(c: Pt, u: Pt, v: Pt, start: f64, sweep: f64) -> EntityType {
    let at = |t: f64| c + u * t.cos() + v * t.sin();
    if sweep.abs() < TINY_SWEEP {
        return line(at(start), at(start + sweep));
    }
    let t0 = 0.5 * (2.0 * u.dot(v)).atan2(u.dot(u) - v.dot(v));
    let a = u * t0.cos() + v * t0.sin();
    let cross = u.x * v.y - u.y * v.x;
    let ratio = (cross.abs() / a.dot(a)).min(1.0);
    if ratio.is_nan() || ratio < MIN_RATIO {
        // сплющений у відрізок: ламана через точки повороту, відхилення не більше малої осі
        let end = start + sweep.clamp(-TAU, TAU);
        let (lo, hi) = (start.min(end), start.max(end));
        let first = ((lo - t0) / PI).floor() as i64;
        let turns = (first..first + 4).map(|k| t0 + k as f64 * PI).filter(|t| *t > lo && *t < hi);
        return path([lo].into_iter().chain(turns).chain([hi]).map(|t| Vertex { p: at(t), bulge: 0.0 }), false);
    }
    // у DXF мала вісь — завжди велика, повернута проти годинникової; дзеркальний еліпс обходимо навпаки
    let flip = cross.signum();
    let (start_parameter, end_parameter) = if sweep.abs() >= FULL_SWEEP { (0.0, TAU) } else { ccw((start - t0) * flip, sweep * flip) };
    EntityType::Ellipse(Ellipse { center: xyz(c), major_axis: xyz(a), minor_axis_ratio: ratio, start_parameter, end_parameter, ..Ellipse::new() })
}

fn spline(s: &Spline) -> Result<EntityType, &'static str> {
    if s.knots().len() > i16::MAX as usize {
        return Err("крива має забагато вузлів для DXF (понад 32767), розділіть її");
    }
    let mut d = DxfSpline::new();
    d.degree = s.degree() as i32;
    d.knots = s.knots().to_vec();
    d.control_points = s.ctrl().iter().copied().map(xyz).collect();
    d.weights = s.weights().to_vec();
    d.flags.rational = !d.weights.is_empty();
    d.flags.planar = true;
    // «замкнена» не позначаємо: деякі програми тоді ігнорують вузли, а форму й так задано точно
    (d.knot_tolerance, d.control_tolerance) = (1e-9, 1e-9);
    Ok(EntityType::Spline(d))
}

/// Запис, після якого файл або новий цілком, або старий цілком.
pub fn save_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    replace(path, bytes).map_err(|e| tf!("Не вдалося зберегти «{}»: {}", path.display(), e))
}

/// Куди справді писати: символьне посилання лишається, міняється файл, на який воно вказує.
fn follow(path: &Path) -> io::Result<PathBuf> {
    let mut path = path.to_owned();
    for _ in 0..40 {
        if !fs::symlink_metadata(&path).is_ok_and(|m| m.is_symlink()) {
            return Ok(path);
        }
        path = path.parent().unwrap_or(Path::new("")).join(fs::read_link(&path)?);
    }
    Err(io::Error::other(tr("посилання вказують одне на одне")))
}

fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let path = follow(path)?;
    let old = match fs::metadata(&path) {
        Ok(m) if !m.is_file() => return Err(io::Error::other(tr("це не файл"))),
        Ok(m) => {
            // перейменування обійшло б заборону запису, тому перевіряємо її самі
            OpenOptions::new().write(true).open(&path)?;
            Some(m)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let (file, temp) = match temp_file(dir) {
        // macOS може дозволити лише вибраний файл, а не сусідні в тій самій теці («Робочий стіл», «Документи»)
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => return overwrite(&path, bytes, old.is_some()),
        made => made?,
    };
    let done = fill(file, bytes, old.as_ref()).and_then(|()| fs::rename(&temp, &path));
    if done.is_err() {
        let _ = fs::remove_file(&temp);
    }
    done?;
    // щоб і саме перейменування пережило вимкнення світла; файл уже на місці, тож збій тут не помилка
    #[cfg(unix)]
    let _ = File::open(dir).and_then(|d| d.sync_all());
    Ok(())
}

/// Запис просто у файл, коли поруч нічого створити не можна. Не вдалося — повертаємо, що було.
fn overwrite(path: &Path, bytes: &[u8], exists: bool) -> io::Result<()> {
    let before = if exists { Some(fs::read(path)?) } else { None };
    let mut file = OpenOptions::new().write(true).create(true).truncate(true).open(path)?;
    let done = file.write_all(bytes).and_then(|()| settle(&file));
    if done.is_err() {
        let _ = match before {
            Some(old) => fs::write(path, old),
            None => fs::remove_file(path),
        };
    }
    done
}

/// Дочекатися, поки файл справді ляже на диск. Деякі флешки й мережеві теки на macOS такого запиту
/// не знають (EINVAL, ENOTTY, ENOTSUP) — файл там уже записано, тож це не помилка.
fn settle(file: &File) -> io::Result<()> {
    match file.sync_all() {
        Err(e) if cfg!(target_os = "macos") && matches!(e.raw_os_error(), Some(22 | 25 | 45)) => Ok(()),
        done => done,
    }
}

fn temp_file(dir: &Path) -> io::Result<(File, PathBuf)> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    loop {
        let temp = dir.join(format!(".rizak-{}-{}.tmp", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        match OpenOptions::new().write(true).create_new(true).open(&temp) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            r => return r.map(|f| (f, temp)),
        }
    }
}

fn fill(mut file: File, bytes: &[u8], old: Option<&fs::Metadata>) -> io::Result<()> {
    if let Some(old) = old {
        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, fchown};
            if file.metadata()?.gid() != old.gid() {
                let _ = fchown(&file, None, Some(old.gid())); // чужу групу система може й не дозволити
            }
        }
        // зайвий виклик на флешках із FAT закінчився б помилкою
        if file.metadata()?.permissions() != old.permissions() {
            file.set_permissions(old.permissions())?;
        }
    }
    file.write_all(bytes)?;
    settle(&file)
}
