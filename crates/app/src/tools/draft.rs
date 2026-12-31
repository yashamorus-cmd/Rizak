//! Фігура, яку зараз малюють: точки, вписані числа й те, що з них виходить.
use super::{Setup, Tool, compass, every15};
use crate::text::{num, parse_num, size};
use rizak_core::{Pt, Shape, Vertex, pt};

#[derive(Default)]
pub struct Draft {
    pub points: Vec<Pt>,
    /// Розмір, який вписують просто під час малювання.
    pub typed: String,
}

const ZERO: f64 = 1e-9;

fn path(p: impl IntoIterator<Item = Pt>, closed: bool) -> Shape {
    Shape::Path { v: p.into_iter().map(|p| Vertex { p, bulge: 0.0 }).collect(), closed }
}

/// Середина ab, одиничний вектор від неї в бік p і відстань до центра кола радіуса r.
fn chord(a: Pt, b: Pt, p: Pt, r: f64) -> Option<(Pt, Pt, f64)> {
    let (d, mid) = (b - a, (a + b) * 0.5);
    let n = pt(-d.y, d.x) * (1.0 / d.len());
    let half = d.len() * 0.5;
    (half > ZERO && r >= half).then(|| (mid, if n.dot(p - mid) < 0.0 { n * -1.0 } else { n }, (r * r - half * half).sqrt()))
}

impl Draft {
    /// false — нічого не малювали.
    pub fn clear(&mut self) -> bool {
        let was = !self.points.is_empty();
        *self = Draft::default();
        was
    }

    /// Символ числа чи роздільник; false — не наш.
    pub fn input(&mut self, c: char) -> bool {
        // клавіші крапки й коми в українській розкладці
        let c = match c {
            'ю' => '.',
            'б' => ',',
            c => c,
        };
        let ours = c.is_ascii_digit() || matches!(c, '.' | ',' | '-') || !self.typed.is_empty() && matches!(c, ' ' | ';' | 'x' | 'х' | '×' | '*');
        if ours && self.typed.len() < 40 {
            self.typed.push(c);
        }
        ours
    }

    /// Вписані числа. boxed — «100,50» означає дві сторони, бо в довжині й радіусі кома — дробова.
    fn values(&self, boxed: bool) -> Option<(f64, Option<f64>)> {
        let mut text = self.typed.replace([';', 'x', 'х', '×', '*'], " ").trim().to_owned();
        if boxed && !text.contains(' ') && text.matches(',').count() == 1 {
            text = text.replace(',', " ");
        }
        let v: Option<Vec<f64>> = text.split_whitespace().map(parse_num).collect();
        match v?[..] {
            [a] => Some((a, None)),
            [a, b] => Some((a, Some(b))),
            _ => None,
        }
    }
    pub fn typed_well(&self, tool: Tool) -> bool {
        self.values(tool.boxed()).is_some()
    }

    /// Наступна точка: курсор або вписаний розмір у бік курсора.
    fn next(&self, tool: Tool, aim: Pt) -> Option<Pt> {
        let last = *self.points.last()?;
        let d = aim - last;
        Some(match self.values(tool.boxed()) {
            None => aim,
            Some((w, h)) if tool.boxed() => {
                let side = |v: f64, d: f64| if d < 0.0 { -v } else { v };
                last + pt(side(w, d.x), side(h.unwrap_or(w), d.y))
            }
            Some((len, angle)) => last + angle.map_or(if d.len() > ZERO { d * (1.0 / d.len()) } else { pt(1.0, 0.0) }, compass) * len,
        })
    }

    /// Shift: кут кратний 15°, а рамка — квадратна.
    pub fn constrain(&self, tool: Tool, p: Pt) -> Pt {
        let Some(&last) = self.points.last() else { return p };
        match tool {
            Tool::Circle => p,
            Tool::Circle3 | Tool::Arc if self.points.len() > 1 => p,
            _ if tool.boxed() => {
                let d = p - last;
                let side = d.x.abs().max(d.y.abs());
                last + pt(side.copysign(d.x), side.copysign(d.y))
            }
            _ => every15(last, p),
        }
    }

    /// Те, що вийде, якщо клікнути в aim; для недомальованої фігури — її частина.
    pub fn figure(&self, tool: Tool, set: &Setup, aim: Pt) -> Option<Shape> {
        let (a, next) = (*self.points.first()?, self.next(tool, aim)?);
        let radius = self.values(false).map(|v| v.0);
        let line = |b: Pt| (a.dist(b) > ZERO).then_some(Shape::Line { a, b });
        match tool {
            Tool::Line => line(next),
            Tool::Polyline => Some(path(self.points.iter().copied().chain([next]), false)),
            Tool::Rect => Shape::rect(a, next),
            Tool::Rounded => Shape::rounded_rect(a, next, set.radius),
            Tool::Ellipse => {
                let (rx, ry) = ((next.x - a.x).abs() * 0.5, (next.y - a.y).abs() * 0.5);
                // рівні півосі мають дати справжнє коло попри округлення
                Shape::ellipse((a + next) * 0.5, rx, if (rx - ry).abs() < ZERO { rx } else { ry }, 0.0)
            }
            Tool::Circle => Shape::circle(a, radius.unwrap_or(a.dist(aim))),
            Tool::Polygon | Tool::Star => {
                let (r, angle) = (radius.unwrap_or(a.dist(aim)), (next - a).angle());
                if tool == Tool::Star { Shape::star(a, r, r * set.inner, set.rays, angle) } else { Shape::polygon(a, r, set.corners, angle) }
            }
            Tool::Circle3 | Tool::Arc if self.points.len() < 2 => line(next),
            Tool::Circle3 => match radius {
                Some(r) => chord(a, self.points[1], aim, r).and_then(|(mid, n, h)| Shape::circle(mid + n * h, r)),
                None => Shape::circle3(a, self.points[1], aim),
            },
            Tool::Arc => match radius {
                Some(r) => {
                    let (mid, n, h) = chord(a, self.points[1], aim, r)?;
                    // курсор далі за радіус — беремо більшу частину кола
                    let h = if n.dot(aim - mid) > r { h } else { -h };
                    let Shape::Arc { c, start, sweep, .. } = Shape::arc3(a, mid + n * (h + r), self.points[1])? else { return None };
                    Some(Shape::Arc { c, r, start, sweep })
                }
                None => Shape::arc3(a, aim, self.points[1]),
            },
            Tool::Select | Tool::Node | Tool::Hand | Tool::Ruler | Tool::Text | Tool::Knife | Tool::Trim => None,
        }
    }

    /// Ставить точку; Some — фігура готова. reach — як близько до початку ламана замикається.
    pub fn place(&mut self, tool: Tool, set: &Setup, p: Pt, reach: f64) -> Option<Shape> {
        let Some(&last) = self.points.last() else {
            self.points.push(p);
            return None;
        };
        if tool == Tool::Polyline && self.points.len() > 2 && self.typed.is_empty() && p.dist(self.points[0]) <= reach {
            return self.finish(true);
        }
        if self.points.len() + 1 == tool.points() {
            let done = self.figure(tool, set, p)?;
            self.clear();
            return Some(done);
        }
        let next = self.next(tool, p)?;
        self.typed.clear();
        if next.dist(last) > ZERO {
            self.points.push(next);
        }
        None
    }

    /// Закінчує ламану; None — точок замало.
    pub fn finish(&mut self, closed: bool) -> Option<Shape> {
        let p = std::mem::take(self).points;
        (p.len() >= if closed { 3 } else { 2 }).then(|| path(p, closed))
    }

    /// Розміри для напису біля курсора.
    pub fn label(&self, tool: Tool, set: &Setup, aim: Pt) -> Option<String> {
        let way = |a: Pt, b: Pt| {
            let deg = (b - a).angle().to_degrees();
            format!("{} мм, кут {}°", num(a.dist(b)), num(if deg < -5e-4 { deg + 360.0 } else { deg }))
        };
        match (self.figure(tool, set, aim)?, tool) {
            (Shape::Line { a, b }, _) => Some(way(a, b)),
            (_, Tool::Polyline) => Some(way(*self.points.last()?, self.next(tool, aim)?)),
            (Shape::Path { v, .. }, Tool::Polygon | Tool::Star) => Some(format!("R {}", way(self.points[0], v[0].p))),
            (Shape::Circle { r, .. }, _) => Some(format!("R {} мм, Ø {}", num(r), num(r * 2.0))),
            (Shape::Arc { r, .. }, _) => Some(format!("R {} мм", num(r))),
            (s, _) => s.bounds().map(|b| size(b.width(), b.height())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(points: &[Pt], text: &str) -> Draft {
        let mut d = Draft { points: points.to_vec(), typed: String::new() };
        text.chars().for_each(|c| assert!(d.input(c), "{c}"));
        d
    }

    #[test]
    fn typed_numbers() {
        let v = |text: &str, boxed| typed(&[], text).values(boxed);
        assert_eq!(v("12,5", false), Some((12.5, None)));
        assert_eq!(v("12.5", true), Some((12.5, None)));
        assert_eq!(v("12ю5", true), Some((12.5, None)), "крапка в українській розкладці");
        assert_eq!(v("100,50", true), Some((100.0, Some(50.0))));
        assert_eq!(v("100,5 50,5", true), Some((100.5, Some(50.5))));
        assert_eq!(v("100.5,50", true), Some((100.5, Some(50.0))));
        assert_eq!(v("100х50", true), Some((100.0, Some(50.0))));
        assert_eq!(v("50 -30", false), Some((50.0, Some(-30.0))));
        for bad in ["", ",", "1 2 3", "1,2,3", "-", "1..2"] {
            assert_eq!(v(bad, true), None, "{bad}");
        }
        assert!(!Draft::default().input(' ') && !Draft::default().input('ї'));
    }

    #[test]
    fn arc_and_circle_by_radius() {
        let (a, b, set) = (pt(0.0, 0.0), pt(6.0, 0.0), Setup::default());
        let near = |p: Pt, q: Pt| assert!(p.dist(q) < 1e-9, "{p:?} {q:?}");
        let arc = |r: &str, y: f64| match typed(&[a, b], r).figure(Tool::Arc, &set, pt(3.0, y)) {
            Some(Shape::Arc { c, r, sweep, .. }) => (c, r, sweep),
            s => panic!("{s:?}"),
        };
        let (c, r, sweep) = arc("5", 1.0);
        near(c, pt(3.0, -4.0));
        assert!(r == 5.0 && (sweep.abs() - 2.0 * 0.6f64.asin()).abs() < 1e-9, "мала дуга вгору: {sweep}");
        near(arc("5", -1.0).0, pt(3.0, 4.0));
        let (c, _, sweep) = arc("5", 8.0);
        near(c, pt(3.0, 4.0));
        assert!(sweep.abs() > std::f64::consts::PI, "велика дуга вгору");
        near(arc("3", 1.0).0, pt(3.0, 0.0));
        assert!(typed(&[a, b], "2").figure(Tool::Arc, &set, pt(3.0, 1.0)).is_none(), "радіус менший за половину відстані");
        let Some(Shape::Circle { c, r }) = typed(&[a, b], "5").figure(Tool::Circle3, &set, pt(3.0, 1.0)) else { panic!() };
        near(c, pt(3.0, 4.0));
        assert_eq!(r, 5.0);
    }

    #[test]
    fn labels() {
        let set = Setup::default();
        let label = |tool, text| typed(&[pt(0.0, 0.0)], text).label(tool, &set, pt(0.0, -20.0)).unwrap_or_default();
        assert_eq!(label(Tool::Line, ""), "20 мм, кут 270°");
        assert_eq!(label(Tool::Rect, "100,5 50"), "100,5 × 50 мм");
        assert_eq!(label(Tool::Circle, "12,5"), "R 12,5 мм, Ø 25");
        assert_eq!(label(Tool::Polygon, ""), "R 20 мм, кут 270°");
        assert_eq!(label(Tool::Rect, ""), "", "плаского прямокутника немає");
    }
}
