use crate::model::Transform;

/// 2D affine matrix `[a, b, c, d, e, f]` mapping (x, y) to (a*x + c*y + e, b*x + d*y + f).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine(pub [f64; 6]);

impl Affine {
    pub const IDENTITY: Affine = Affine([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    pub fn translate(x: f64, y: f64) -> Self {
        Affine([1.0, 0.0, 0.0, 1.0, x, y])
    }

    pub fn rotate_deg(deg: f64) -> Self {
        let (s, c) = deg.to_radians().sin_cos();
        Affine([c, s, -s, c, 0.0, 0.0])
    }

    /// `self * other`: apply `other` first, then `self`.
    pub fn then(self, other: Affine) -> Affine {
        let [a1, b1, c1, d1, e1, f1] = self.0;
        let [a2, b2, c2, d2, e2, f2] = other.0;
        Affine([
            a1 * a2 + c1 * b2,
            b1 * a2 + d1 * b2,
            a1 * c2 + c1 * d2,
            b1 * c2 + d1 * d2,
            a1 * e2 + c1 * f2 + e1,
            b1 * e2 + d1 * f2 + f1,
        ])
    }

    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        let [a, b, c, d, e, f] = self.0;
        (a * x + c * y + e, b * x + d * y + f)
    }

    /// Applies only the linear part (for deltas).
    pub fn apply_vector(&self, x: f64, y: f64) -> (f64, f64) {
        let [a, b, c, d, _, _] = self.0;
        (a * x + c * y, b * x + d * y)
    }

    pub fn inverse_vector(&self, x: f64, y: f64) -> (f64, f64) {
        let [a, b, c, d, _, _] = self.0;
        let det = a * d - b * c;
        ((d * x - c * y) / det, (-b * x + a * y) / det)
    }

    pub fn inverse(&self) -> Affine {
        let [a, b, c, d, e, f] = self.0;
        let det = a * d - b * c;
        let (ia, ib, ic, id) = (d / det, -b / det, -c / det, a / det);
        Affine([ia, ib, ic, id, -(ia * e + ic * f), -(ib * e + id * f)])
    }

    pub fn is_axis_aligned(&self) -> bool {
        self.0[1].abs() < 1e-12 && self.0[2].abs() < 1e-12
    }
}

/// The node's local-to-parent matrix.
pub fn local_matrix(t: &Transform) -> Affine {
    let base = Affine::translate(t.x, t.y);
    if t.rotation == 0.0 {
        return base;
    }
    let (cx, cy) = (t.width / 2.0, t.height / 2.0);
    base.then(Affine::translate(cx, cy))
        .then(Affine::rotate_deg(t.rotation))
        .then(Affine::translate(-cx, -cy))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IntBox {
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
}

fn snap(v: f64) -> f64 {
    let r = v.round();
    if (v - r).abs() < 1e-6 { r } else { v }
}

/// Float axis-aligned bounds of a `width x height` box under `world`.
pub fn world_bounds(world: &Affine, width: f64, height: f64) -> (f64, f64, f64, f64) {
    let pts =
        [(0.0, 0.0), (width, 0.0), (0.0, height), (width, height)].map(|(x, y)| world.apply(x, y));
    let min_x = pts.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let min_y = pts.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let max_x = pts.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
    let max_y = pts.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    (min_x, min_y, max_x, max_y)
}

/// The smallest integer box enclosing the node in canvas space: the JSON Canvas geometry.
pub fn int_box(world: &Affine, width: f64, height: f64) -> IntBox {
    let (min_x, min_y, max_x, max_y) = world_bounds(world, width, height);
    let x = snap(min_x).floor() as i64;
    let y = snap(min_y).floor() as i64;
    IntBox {
        x,
        y,
        width: snap(max_x).ceil() as i64 - x,
        height: snap(max_y).ceil() as i64 - y,
    }
}
