//! Canvas Overview minimap (`CanvasOverview`) — one of the three canonical Canvas Mode
//! components (`SPEC.md`).
//!
//! Renders a compact bird's-eye overview of every card/group on the canvas and an accent frame
//! showing the current viewport; clicking or dragging inside it pans the canvas smoothly. Locked
//! to two sizes: `CanvasOverviewSize::Sm` (148 × 96 pt) and `CanvasOverviewSize::Md` (184 × 118
//! pt).

use rune::{Drag, El, Shape, Tx, el};

use super::popup_frame;
use crate::app::App;
use crate::roles::Roles;
use crate::theme::Pal;
use crate::ui::tokens::{radius, space};

/// Size preset for [`CanvasOverview`] — locked to 2 sizes maximum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanvasOverviewSize {
    /// Compact 148 × 96 pt overview minimap.
    Sm,
    /// Standard 184 × 118 pt overview minimap.
    Md,
}

impl CanvasOverviewSize {
    pub const fn dims(self) -> [f32; 2] {
        match self {
            CanvasOverviewSize::Sm => [148.0, 96.0],
            CanvasOverviewSize::Md => [184.0, 118.0],
        }
    }
}

/// One card or group rectangle projected into the overview minimap.
#[derive(Clone, Copy, Debug)]
pub struct OverviewItem {
    pub rect: [f32; 4],
    pub is_group: bool,
    pub selected: bool,
}

/// Builder for the Canvas Overview minimap card.
pub struct CanvasOverview<'a> {
    p: &'a Pal,
    key: String,
    size: CanvasOverviewSize,
    items: Vec<OverviewItem>,
    /// Current viewport in world coordinates `[x, y, w, h]`.
    viewport: [f32; 4],
    on_pan: Option<Box<dyn Fn(&mut App, [f32; 2], &mut Tx)>>,
}

impl<'a> CanvasOverview<'a> {
    pub fn new(
        p: &'a Pal,
        key: impl Into<String>,
        items: Vec<OverviewItem>,
        viewport: [f32; 4],
    ) -> Self {
        Self {
            p,
            key: key.into(),
            size: CanvasOverviewSize::Md,
            items,
            viewport,
            on_pan: None,
        }
    }

    pub fn size(mut self, size: CanvasOverviewSize) -> Self {
        self.size = size;
        self
    }

    pub fn on_pan(mut self, f: impl Fn(&mut App, [f32; 2], &mut Tx) + 'static) -> Self {
        self.on_pan = Some(Box::new(f));
        self
    }

    pub fn el(self) -> El {
        let p = self.p;
        let c = Roles::new(p);
        let [w, h] = self.size.dims();
        let pad = space::PX_8;
        let inner_w = (w - 2.0 * pad).max(16.0);
        let inner_h = (h - 2.0 * pad).max(16.0);

        // Compute world bounding box union of all items and the current viewport.
        let mut x0 = self.viewport[0];
        let mut y0 = self.viewport[1];
        let mut x1 = self.viewport[0] + self.viewport[2].max(1.0);
        let mut y1 = self.viewport[1] + self.viewport[3].max(1.0);
        for it in &self.items {
            x0 = x0.min(it.rect[0]);
            y0 = y0.min(it.rect[1]);
            x1 = x1.max(it.rect[0] + it.rect[2]);
            y1 = y1.max(it.rect[1] + it.rect[3]);
        }
        let margin = 80.0;
        x0 -= margin;
        y0 -= margin;
        x1 += margin;
        y1 += margin;

        let bw = (x1 - x0).max(1.0);
        let bh = (y1 - y0).max(1.0);
        let scale = (inner_w / bw).min(inner_h / bh);
        let ox = pad + (inner_w - bw * scale) * 0.5;
        let oy = pad + (inner_h - bh * scale) * 0.5;

        let to_mini = |r: [f32; 4]| -> [f32; 4] {
            [
                ox + (r[0] - x0) * scale,
                oy + (r[1] - y0) * scale,
                (r[2] * scale).max(2.0),
                (r[3] * scale).max(2.0),
            ]
        };

        let group_fill = c.faint.alpha(if p.dark { 0.14 } else { 0.12 });
        let card_fill = c.dim.alpha(if p.dark { 0.34 } else { 0.28 });
        let sel_fill = c.accent.alpha(if p.dark { 0.45 } else { 0.38 });

        let mut shape = Shape::new();
        for it in self.items.iter().filter(|i| i.is_group) {
            let mr = to_mini(it.rect);
            shape = shape.rounded_rect(mr, 2.0, group_fill);
        }
        for it in self.items.iter().filter(|i| !i.is_group) {
            let mr = to_mini(it.rect);
            shape = shape.rounded_rect(mr, 1.5, if it.selected { sel_fill } else { card_fill });
        }

        // Viewport indicator frame
        let vr = to_mini(self.viewport);
        let vx0 = vr[0].clamp(2.0, w - 4.0);
        let vy0 = vr[1].clamp(2.0, h - 4.0);
        let vx1 = (vr[0] + vr[2]).clamp(vx0 + 4.0, w - 2.0);
        let vy1 = (vr[1] + vr[3]).clamp(vy0 + 4.0, h - 2.0);
        shape = shape.rounded_rect([vx0, vy0, vx1 - vx0, vy1 - vy0], 2.0, c.accent.alpha(0.08));
        shape = shape.stroke(
            vec![[vx0, vy0], [vx1, vy0], [vx1, vy1], [vx0, vy1], [vx0, vy0]],
            1.25,
            c.accent,
        );

        let mut frame = popup_frame(el(), p)
            .key(self.key)
            .size(w, h)
            .radius(radius::FIELD)
            .clip_rounded(radius::FIELD)
            .role("region")
            .label("Canvas overview")
            .child(rune::canvas(shape).size(w, h).inert());

        if let Some(on_pan) = self.on_pan {
            frame = frame
                .cursor(rune::Cursor::Pointer)
                .on_drag(move |s: &mut App, d: &mut Drag, tx: &mut Tx| {
                    if matches!(d.phase, rune::Phase::Down | rune::Phase::Move) {
                        let wx = x0 + (d.x - ox) / scale;
                        let wy = y0 + (d.y - oy) / scale;
                        (on_pan)(s, [wx, wy], tx);
                    }
                });
        }
        frame
    }
}
