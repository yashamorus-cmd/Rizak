use crate::{Bounds, Pt, pt};

/// Найбільше точок у ламаній однієї кривої: інакше файл на 100 КБ розгортається в десятки гігабайтів.
const MAX_POINTS: usize = 1 << 20;

/// NURBS-крива. Створюється лише правильною, тож обчислення не може вийти за межі масивів.
#[derive(Clone, Debug, PartialEq)]
pub struct Spline {
    degree: usize,
    knots: Vec<f64>,
    ctrl: Vec<Pt>,
    /// Порожньо, якщо всі ваги однакові.
    weights: Vec<f64>,
}

impl Spline {
    pub fn new(degree: usize, knots: Vec<f64>, ctrl: Vec<Pt>, weights: Vec<f64>) -> Option<Spline> {
        let ok = (1..=25).contains(&degree)
            && ctrl.len() > degree
            && knots.len() == ctrl.len() + degree + 1
            && knots.windows(2).all(|w| w[0] <= w[1])
            && knots[degree] < knots[ctrl.len()]
            && (weights.is_empty() || (weights.len() == ctrl.len() && weights.iter().all(|w| (1e-100..1e100).contains(w))))
            && knots.iter().all(|k| k.abs() < 1e300)
            && ctrl.iter().all(|p| p.x.is_finite() && p.y.is_finite());
        ok.then_some(Spline { degree, knots, ctrl, weights })
    }

    /// Плавна кубічна крива через точки (для SPLINE, де записано лише точки проходження).
    pub fn through(points: &[Pt], start: Option<Pt>, end: Option<Pt>) -> Option<Spline> {
        let mut p: Vec<Pt> = Vec::with_capacity(points.len());
        for &q in points {
            if p.last().is_none_or(|l| l.dist(q) > 1e-9) {
                p.push(q);
            }
        }
        let n = p.len();
        if n < 2 {
            return None;
        }
        let h: Vec<f64> = p.windows(2).map(|w| w[0].dist(w[1])).collect();
        // похідні m[i] у точках: тридіагональна система неперервної кривини
        let (mut diag, mut up, mut low, mut rhs) = (vec![2.0; n], vec![0.0; n], vec![0.0; n], vec![pt(0.0, 0.0); n]);
        let unit = |v: Option<Pt>| v.filter(|v| v.len() > 1e-12).map(|v| v * (1.0 / v.len()));
        match unit(start) {
            Some(t) => (diag[0], rhs[0]) = (1.0, t),
            None => (up[0], rhs[0]) = (1.0, (p[1] - p[0]) * (3.0 / h[0])),
        }
        match unit(end) {
            Some(t) => (diag[n - 1], rhs[n - 1]) = (1.0, t),
            None => (low[n - 1], rhs[n - 1]) = (1.0, (p[n - 1] - p[n - 2]) * (3.0 / h[n - 2])),
        }
        for i in 1..n - 1 {
            (low[i], diag[i], up[i]) = (h[i], 2.0 * (h[i - 1] + h[i]), h[i - 1]);
            rhs[i] = (p[i] - p[i - 1]) * (3.0 * h[i] / h[i - 1]) + (p[i + 1] - p[i]) * (3.0 * h[i - 1] / h[i]);
        }
        for i in 1..n {
            let k = low[i] / diag[i - 1];
            diag[i] -= k * up[i - 1];
            rhs[i] = rhs[i] - rhs[i - 1] * k;
        }
        let mut m = rhs;
        m[n - 1] = m[n - 1] * (1.0 / diag[n - 1]);
        for i in (0..n - 1).rev() {
            m[i] = (m[i] - m[i + 1] * up[i]) * (1.0 / diag[i]);
        }
        let (mut ctrl, mut knots, mut t) = (vec![p[0]], vec![0.0; 4], 0.0);
        for i in 0..n - 1 {
            ctrl.extend([p[i] + m[i] * (h[i] / 3.0), p[i + 1] - m[i + 1] * (h[i] / 3.0), p[i + 1]]);
            t += h[i];
            knots.extend([t; 3]);
        }
        knots.push(t);
        Spline::new(3, knots, ctrl, vec![])
    }

    pub fn degree(&self) -> usize {
        self.degree
    }
    pub fn knots(&self) -> &[f64] {
        &self.knots
    }
    pub fn ctrl(&self) -> &[Pt] {
        &self.ctrl
    }
    pub fn weights(&self) -> &[f64] {
        &self.weights
    }
    pub fn map(&self, f: impl Fn(Pt) -> Pt) -> Spline {
        Spline { ctrl: self.ctrl.iter().map(|&p| f(p)).collect(), ..self.clone() }
    }

    fn eval_in(&self, span: usize, t: f64) -> Pt {
        let p = self.degree;
        let mut d = [(0.0, 0.0, 0.0); 26];
        for (j, d) in d.iter_mut().enumerate().take(p + 1) {
            let i = span - p + j;
            let w = self.weights.get(i).copied().unwrap_or(1.0);
            *d = (self.ctrl[i].x * w, self.ctrl[i].y * w, w);
        }
        for r in 1..=p {
            for j in (r..=p).rev() {
                let i = span - p + j;
                let (k0, k1) = (self.knots[i], self.knots[i + p + 1 - r]);
                let a = if k1 > k0 { (t - k0) / (k1 - k0) } else { 0.0 };
                let mix = |u: f64, v: f64| u * (1.0 - a) + v * a;
                d[j] = (mix(d[j - 1].0, d[j].0), mix(d[j - 1].1, d[j].1), mix(d[j - 1].2, d[j].2));
            }
        }
        pt(d[p].0 / d[p].2, d[p].1 / d[p].2)
    }

    /// Початок і кінець кривої — без побудови ламаної.
    pub fn ends(&self) -> (Pt, Pt) {
        let mut spans = (self.degree..self.ctrl.len()).filter(|&s| self.knots[s] < self.knots[s + 1]);
        let first = spans.next().unwrap_or(self.degree);
        let last = spans.next_back().unwrap_or(first);
        (self.eval_in(first, self.knots[first]), self.eval_in(last, self.knots[last + 1]))
    }

    /// Ламана, що відхиляється від кривої не більше ніж на tol (або на 1e-7 її розміру: точніше не дає й найменший крок дуг).
    pub fn flatten(&self, tol: f64) -> Vec<Pt> {
        let size = Bounds::of(self.ctrl.iter().copied()).map_or(0.0, |b| b.width().max(b.height()));
        let tol = tol.max(size * 1e-7);
        let steps = self.degree.max(2);
        let depth = (MAX_POINTS / (steps * (self.ctrl.len() - self.degree))).max(1).ilog2().min(14);
        let mut out = Vec::new();
        for s in self.degree..self.ctrl.len() {
            let (a, b) = (self.knots[s], self.knots[s + 1]);
            if b <= a {
                continue;
            }
            let at = |i: usize| a + (b - a) * i as f64 / steps as f64;
            let mut p0 = self.eval_in(s, a);
            if out.is_empty() {
                out.push(p0);
            }
            for i in 0..steps {
                let p1 = self.eval_in(s, at(i + 1));
                self.subdivide(s, (at(i), p0), (at(i + 1), p1), tol, depth, &mut out);
                p0 = p1;
            }
        }
        out
    }

    fn subdivide(&self, s: usize, a: (f64, Pt), b: (f64, Pt), tol: f64, depth: u32, out: &mut Vec<Pt>) {
        let at = |k: f64| {
            let t = a.0 + (b.0 - a.0) * k;
            (t, self.eval_in(s, t))
        };
        let mid = at(0.5);
        let flat = [at(0.25).1, mid.1, at(0.75).1].iter().all(|p| p.dist_to_segment(a.1, b.1) <= tol);
        if flat || depth == 0 {
            out.push(b.1);
        } else {
            self.subdivide(s, a, mid, tol, depth - 1, out);
            self.subdivide(s, mid, b, tol, depth - 1, out);
        }
    }
}
