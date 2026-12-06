//! Pure radial geometry for Board mode's Dither and Amoeba layouts.
//!
//! Coordinates live in a `REF_SIZE × REF_SIZE` (`900 × 900`) reference frame matching the visual
//! prototypes so rings, organic wobble contours, sector wedges, card slots, and throw targets are
//! completely deterministic and viewport-independent.

use std::f32::consts::TAU;

use crate::board::Layout;

/// Reference canvas side length matching both radial Kanban prototypes.
pub const REF_SIZE: f32 = 900.0;

const VIEWPORT_PAD: f32 = 16.0;
const AMOEBA_SECTOR_WEIGHTS: [f32; 5] = [80.0, 95.0, 55.0, 85.0, 45.0];

/// Which radial Board layout is active.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RadialKind {
    Dither,
    Amoeba,
}

impl RadialKind {
    pub fn from_layout(layout: Layout) -> Option<Self> {
        match layout {
            Layout::Columns => None,
            Layout::Dither => Some(Self::Dither),
            Layout::Amoeba => Some(Self::Amoeba),
        }
    }
}

/// Complete ring and sector geometry for a radial Kanban board in reference coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct RadialSpec {
    pub kind: RadialKind,
    pub cx: f32,
    pub cy: f32,
    /// Descending boundary radii (`num_rings + 1` entries): `rings[0]` is outermost,
    /// `rings[num_rings]` is the center core radius.
    pub rings: Vec<f32>,
    /// Ascending sector boundary angles in degrees (`num_sectors + 1` entries, spanning 360°).
    pub sector_edges_deg: Vec<f32>,
}

impl RadialSpec {
    pub fn new(kind: RadialKind, num_rings: usize, num_sectors: usize) -> Self {
        let n = num_rings.max(1);
        let s = num_sectors.max(1);
        match kind {
            RadialKind::Dither => {
                let rings = if n == 4 {
                    vec![400.0, 285.0, 200.0, 125.0, 55.0]
                } else {
                    ring_radii(n, 400.0, 55.0)
                };
                let sector_edges_deg = (0..=s)
                    .map(|i| -90.0 + 360.0 * (i as f32) / (s as f32))
                    .collect();
                Self { kind, cx: 450.0, cy: 450.0, rings, sector_edges_deg }
            }
            RadialKind::Amoeba => {
                let rings = if n == 4 {
                    vec![335.0, 245.0, 170.0, 102.0, 42.0]
                } else {
                    ring_radii(n, 335.0, 42.0)
                };
                let sector_edges_deg = if s <= 1 {
                    vec![-100.0, 260.0]
                } else if s == 5 {
                    vec![-100.0, -20.0, 75.0, 130.0, 215.0, 260.0]
                } else {
                    let weights: Vec<f32> = (0..s).map(|i| AMOEBA_SECTOR_WEIGHTS[i % AMOEBA_SECTOR_WEIGHTS.len()]).collect();
                    let total: f32 = weights.iter().sum();
                    let mut edges = Vec::with_capacity(s + 1);
                    let mut acc = -100.0_f32;
                    edges.push(acc);
                    for w in weights.iter().take(s - 1) {
                        acc += 360.0 * (*w / total);
                        edges.push(acc);
                    }
                    edges.push(260.0);
                    edges
                };
                Self { kind, cx: 450.0, cy: 455.0, rings, sector_edges_deg }
            }
        }
    }

    pub fn num_rings(&self) -> usize {
        self.rings.len().saturating_sub(1)
    }

    pub fn num_sectors(&self) -> usize {
        self.sector_edges_deg.len().saturating_sub(1)
    }

    /// Radial wobble multiplier at angle `angle_rad` (`1.0` for Dither, organic harmonic contour for Amoeba).
    pub fn wobble(&self, angle_rad: f32) -> f32 {
        match self.kind {
            RadialKind::Dither => 1.0,
            RadialKind::Amoeba => {
                1.0 + 0.09 * (3.0 * angle_rad + 0.6).sin()
                    + 0.05 * (5.0 * angle_rad - 1.2).sin()
                    + 0.03 * (2.0 * angle_rad + 2.0).sin()
            }
        }
    }

    /// Maps a point in reference coordinates to its `(ring, sector)` cell.
    pub fn cell_at(&self, x: f32, y: f32) -> (usize, usize) {
        let dx = x - self.cx;
        let dy = y - self.cy;
        let a = dy.atan2(dx);
        let r = dx.hypot(dy) / self.wobble(a);

        let num_rings = self.num_rings();
        let mut ring = num_rings.saturating_sub(1);
        for i in 0..num_rings {
            if r >= self.rings[i + 1] {
                ring = i;
                break;
            }
        }

        let num_sectors = self.num_sectors();
        let e0 = self.sector_edges_deg[0];
        let mut deg = a.to_degrees();
        while deg < e0 {
            deg += 360.0;
        }
        while deg >= e0 + 360.0 {
            deg -= 360.0;
        }
        let mut sector = num_sectors.saturating_sub(1);
        for i in 0..num_sectors {
            if deg < self.sector_edges_deg[i + 1] {
                sector = i;
                break;
            }
        }

        (ring, sector)
    }

    /// Projects a release point and pointer velocity (`ref_units / ms`) into a landing `(ring, sector)` cell.
    pub fn throw_target(&self, x: f32, y: f32, vx_per_ms: f32, vy_per_ms: f32, idle_ms: f64) -> (usize, usize) {
        let k = if idle_ms > 80.0 { 0.0 } else { 170.0 };
        let mut fx = vx_per_ms * k;
        let mut fy = vy_per_ms * k;
        let mag = fx.hypot(fy);
        if mag > 260.0 {
            fx *= 260.0 / mag;
            fy *= 260.0 / mag;
        }
        self.cell_at(x + fx, y + fy)
    }

    /// Center position in reference coordinates for the `idx`-th card of `count` in `(ring, sector)`.
    pub fn slot_pos(&self, ring: usize, sector: usize, idx: usize, count: usize) -> [f32; 2] {
        let l = ring.min(self.num_rings().saturating_sub(1));
        let s = sector.min(self.num_sectors().saturating_sub(1));
        let n = count.max(1);
        let e0 = self.sector_edges_deg[s];
        let e1 = self.sector_edges_deg[s + 1];
        let a = (e0 + (e1 - e0) * (idx + 1) as f32 / (n + 1) as f32).to_radians();
        let thickness = self.rings[l] - self.rings[l + 1];
        let stagger = if n > 1 {
            let sign = if idx % 2 == 1 { 1.0 } else { -1.0 };
            sign * (thickness * 0.5 - 22.0).clamp(0.0, 20.0)
        } else {
            0.0
        };
        let r = ((self.rings[l] + self.rings[l + 1]) * 0.5 + stagger) * self.wobble(a);
        [self.cx + r * a.cos(), self.cy + r * a.sin()]
    }

    /// Center position for a ring (column) label badge.
    pub fn level_label_pos(&self, ring: usize) -> [f32; 2] {
        let l = ring.min(self.num_rings().saturating_sub(1));
        match self.kind {
            RadialKind::Dither => [self.cx, self.cy - self.rings[l] + 16.0],
            RadialKind::Amoeba => {
                let la = self.sector_edges_deg[0].to_radians();
                let r = self.rings[l] * self.wobble(la) - 15.0;
                [self.cx + r * la.cos(), self.cy + r * la.sin()]
            }
        }
    }

    /// Center position for an outer sector (tag) label.
    pub fn sector_label_pos(&self, sector: usize) -> [f32; 2] {
        let s = sector.min(self.num_sectors().saturating_sub(1));
        let a = ((self.sector_edges_deg[s] + self.sector_edges_deg[s + 1]) * 0.5).to_radians();
        let r = match self.kind {
            RadialKind::Dither => self.rings[0] + 18.0,
            RadialKind::Amoeba => self.rings[0] * self.wobble(a) + 22.0,
        };
        [self.cx + r * a.cos(), self.cy + r * a.sin()]
    }

    /// Closed polygon sampling boundary `boundary_idx` (`0..=num_rings`) at `steps` angles.
    pub fn ring_contour(&self, boundary_idx: usize, steps: usize) -> Vec<[f32; 2]> {
        let base = self.rings[boundary_idx.min(self.rings.len() - 1)];
        let steps = steps.max(3);
        (0..steps)
            .map(|k| {
                let a = k as f32 / steps as f32 * TAU;
                let r = base * self.wobble(a);
                [self.cx + r * a.cos(), self.cy + r * a.sin()]
            })
            .collect()
    }

    /// Radial spoke segments from inner core boundary to outer boundary (empty when `num_sectors <= 1`).
    pub fn spokes(&self) -> Vec<([f32; 2], [f32; 2])> {
        let s = self.num_sectors();
        if s <= 1 {
            return Vec::new();
        }
        let r_in = *self.rings.last().unwrap_or(&0.0);
        let r_out = self.rings[0];
        (0..s)
            .map(|i| {
                let a = self.sector_edges_deg[i].to_radians();
                let k = self.wobble(a);
                let cos = a.cos();
                let sin = a.sin();
                (
                    [self.cx + r_in * k * cos, self.cy + r_in * k * sin],
                    [self.cx + r_out * k * cos, self.cy + r_out * k * sin],
                )
            })
            .collect()
    }

    /// Closed polygon for one `(ring, sector)` wedge cell (used for drag-target highlights).
    pub fn wedge_polygon(&self, ring: usize, sector: usize, arc_steps: usize) -> Vec<[f32; 2]> {
        let l = ring.min(self.num_rings().saturating_sub(1));
        let s = sector.min(self.num_sectors().saturating_sub(1));
        let e0 = self.sector_edges_deg[s].to_radians();
        let e1 = self.sector_edges_deg[s + 1].to_radians();
        let steps = arc_steps.max(4);
        let r_out = self.rings[l];
        let r_in = self.rings[l + 1];
        let mut pts = Vec::with_capacity((steps + 1) * 2);
        for i in 0..=steps {
            let a = e0 + (e1 - e0) * (i as f32 / steps as f32);
            let r = r_out * self.wobble(a);
            pts.push([self.cx + r * a.cos(), self.cy + r * a.sin()]);
        }
        for i in (0..=steps).rev() {
            let a = e0 + (e1 - e0) * (i as f32 / steps as f32);
            let r = r_in * self.wobble(a);
            pts.push([self.cx + r * a.cos(), self.cy + r * a.sin()]);
        }
        pts
    }
}

fn ring_radii(num_rings: usize, r_outer: f32, r_core: f32) -> Vec<f32> {
    (0..=num_rings)
        .map(|i| {
            let t = (num_rings - i) as f32 / num_rings as f32;
            r_core + (r_outer - r_core) * t.powf(1.28)
        })
        .collect()
}

/// Maps ring index `0..num_rings` to one of the 4 dither densities `0..4` (`0` sparsest, `3` densest).
pub fn dither_pattern_index(ring: usize, num_rings: usize) -> usize {
    if num_rings <= 1 {
        return 0;
    }
    let denom = num_rings - 1;
    ((ring.min(denom) * 3 + denom / 2) / denom).min(3)
}

/// Computes `(origin, scale)` centering the `REF_SIZE × REF_SIZE` radial canvas inside `(view_w, view_h)`
/// with outer padding so outer sector labels never clip.
pub fn viewport_transform(view_w: f32, view_h: f32) -> ([f32; 2], f32) {
    let avail_w = (view_w - VIEWPORT_PAD * 2.0).max(120.0);
    let avail_h = (view_h - VIEWPORT_PAD * 2.0).max(120.0);
    let side = avail_w.min(avail_h);
    let scale = side / REF_SIZE;
    let origin = [(view_w - side) * 0.5, (view_h - side) * 0.5];
    (origin, scale)
}

/// Maps a point from reference coordinates to viewport coordinates.
pub fn ref_to_view(pt: [f32; 2], origin: [f32; 2], scale: f32) -> [f32; 2] {
    [origin[0] + pt[0] * scale, origin[1] + pt[1] * scale]
}

/// Maps a point from viewport coordinates back into reference coordinates.
pub fn view_to_ref(pt: [f32; 2], origin: [f32; 2], scale: f32) -> [f32; 2] {
    let inv = if scale > 1e-6 { 1.0 / scale } else { 1.0 };
    [(pt[0] - origin[0]) * inv, (pt[1] - origin[1]) * inv]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dither_4x5_matches_prototype_constants_and_cell_mapping() {
        let spec = RadialSpec::new(RadialKind::Dither, 4, 5);
        assert_eq!(spec.cx, 450.0);
        assert_eq!(spec.cy, 450.0);
        assert_eq!(spec.rings, vec![400.0, 285.0, 200.0, 125.0, 55.0]);
        assert_eq!(spec.sector_edges_deg, vec![-90.0, -18.0, 54.0, 126.0, 198.0, 270.0]);
        assert!((spec.wobble(1.23) - 1.0).abs() < 1e-6);

        // Every cell's own slot maps back to that exact (ring, sector).
        for ring in 0..4 {
            for sector in 0..5 {
                let p = spec.slot_pos(ring, sector, 0, 1);
                assert_eq!(spec.cell_at(p[0], p[1]), (ring, sector));
            }
        }
        // Center core maps to innermost ring.
        assert_eq!(spec.cell_at(450.0, 450.0).0, 3);
        // Far outside maps to outermost ring.
        assert_eq!(spec.cell_at(450.0, 10.0).0, 0);
        assert_eq!(spec.spokes().len(), 5);
        assert_eq!(spec.level_label_pos(0), [450.0, 66.0]);
    }

    #[test]
    fn amoeba_4x5_matches_prototype_constants_and_wobble() {
        let spec = RadialSpec::new(RadialKind::Amoeba, 4, 5);
        assert_eq!(spec.cx, 450.0);
        assert_eq!(spec.cy, 455.0);
        assert_eq!(spec.rings, vec![335.0, 245.0, 170.0, 102.0, 42.0]);
        assert_eq!(spec.sector_edges_deg, vec![-100.0, -20.0, 75.0, 130.0, 215.0, 260.0]);
        assert!((spec.wobble(0.0) - (1.0 + 0.09 * 0.6_f32.sin() + 0.05 * (-1.2_f32).sin() + 0.03 * 2.0_f32.sin())).abs() < 1e-6);

        for ring in 0..4 {
            for sector in 0..5 {
                for count in [1usize, 3] {
                    for idx in 0..count {
                        let p = spec.slot_pos(ring, sector, idx, count);
                        assert_eq!(spec.cell_at(p[0], p[1]), (ring, sector));
                    }
                }
            }
        }
        assert_eq!(spec.ring_contour(0, 120).len(), 120);
        assert_eq!(spec.spokes().len(), 5);
    }

    #[test]
    fn throw_target_projects_velocity_clamps_and_honors_idle_cutoff() {
        let spec = RadialSpec::new(RadialKind::Dither, 4, 5);
        let start = spec.slot_pos(0, 0, 0, 1);
        // Idle > 80ms drops velocity to zero, landing where released.
        assert_eq!(spec.throw_target(start[0], start[1], -1.0, 2.0, 120.0), (0, 0));
        // Fast throw inward toward center from top-right outer ring lands deeper inside.
        let inward = spec.throw_target(450.0, 100.0, 0.0, 2.0, 10.0);
        assert!(inward.0 >= 2, "expected inward throw to reach inner rings, got {inward:?}");
        // Huge velocity clamps to 260 ref units rather than overshooting across the entire board.
        let clamped = spec.throw_target(450.0, 100.0, 0.0, 50.0, 5.0);
        assert_eq!(clamped.0, spec.cell_at(450.0, 360.0).0);
    }

    #[test]
    fn dynamic_ring_and_sector_counts_stay_monotonic_and_valid() {
        for kind in [RadialKind::Dither, RadialKind::Amoeba] {
            for rings in [1, 2, 3, 5, 7] {
                for sectors in [1, 2, 3, 6] {
                    let spec = RadialSpec::new(kind, rings, sectors);
                    assert_eq!(spec.num_rings(), rings);
                    assert_eq!(spec.num_sectors(), sectors);
                    assert!(spec.rings.windows(2).all(|w| w[0] > w[1]));
                    assert!(spec.sector_edges_deg.windows(2).all(|w| w[1] > w[0]));
                    assert!(((spec.sector_edges_deg.last().unwrap() - spec.sector_edges_deg[0]) - 360.0).abs() < 1e-3);
                    if sectors == 1 {
                        assert!(spec.spokes().is_empty());
                    } else {
                        assert_eq!(spec.spokes().len(), sectors);
                    }
                    let p = spec.slot_pos(rings - 1, sectors - 1, 0, 1);
                    assert_eq!(spec.cell_at(p[0], p[1]), (rings - 1, sectors - 1));
                }
            }
        }
    }

    #[test]
    fn dither_pattern_index_and_viewport_transform() {
        assert_eq!((0..4).map(|r| dither_pattern_index(r, 4)).collect::<Vec<_>>(), vec![0, 1, 2, 3]);
        assert_eq!(dither_pattern_index(0, 1), 0);
        assert_eq!(dither_pattern_index(0, 2), 0);
        assert_eq!(dither_pattern_index(1, 2), 3);

        let (origin, scale) = viewport_transform(1200.0, 800.0);
        assert!((scale - (800.0 - 32.0) / 900.0).abs() < 1e-5);
        let center_view = ref_to_view([450.0, 450.0], origin, scale);
        assert!((center_view[0] - 600.0).abs() < 1e-3);
        assert!((center_view[1] - 400.0).abs() < 1e-3);
        let back = view_to_ref(center_view, origin, scale);
        assert!((back[0] - 450.0).abs() < 1e-3);
        assert!((back[1] - 450.0).abs() < 1e-3);
    }
}
