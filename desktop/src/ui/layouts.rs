//! Shared layout picker (`Layer::Layouts`) used by both Map and Board modes.

use rune::{El, Tx, col, el, icon, row, text};

use crate::app::{App, Mode};
use crate::board::Layout as BoardLayout;
use crate::front_matter::PreviewLayout;
use crate::keymap;
use crate::layer::{board_tile_key, preview_tile_key, tile_key};
use crate::map::Layout as MapLayout;
use crate::roles::Roles;
use crate::ui::V;
use crate::ui::components::{choice_card, kbd, popup_frame};
use crate::ui::icons::CHECK;
use crate::ui::layer::Card;
use crate::ui::styles::{sans, scale, weight};
use crate::ui::tokens::{motion, radius};

const PAD: f32 = 12.0;
const GAP: f32 = 8.0;
const TILE_W: f32 = 112.0;
const TILE_H: f32 = 99.0;
pub(in crate::ui) const THUMB: [f32; 2] = [100.0, 66.0];
const TILE_PAD: f32 = 5.0;
const EDGE: f32 = 8.0;

type PickFn = Box<dyn Fn(&mut App, &mut Tx) + 'static>;

struct LayoutTile {
    key: String,
    name: &'static str,
    current: bool,
    plate: El,
    pick: PickFn,
}

pub(in crate::ui) fn layouts(v: V, source: motion::InputSource) -> Card {
    let c = Roles::new(v.p);
    let mode = v.s.mode;
    let (tiles, foot_text): (Vec<LayoutTile>, &'static str) = match mode {
        Mode::Preview => {
            let now = v.s.preview_layout();
            let tiles = PreviewLayout::ALL
                .into_iter()
                .map(|l| LayoutTile {
                    key: preview_tile_key(l),
                    name: l.name(),
                    current: l == now,
                    plate: super::preview::layout_schematic(v.p, l),
                    pick: Box::new(move |s: &mut App, tx: &mut Tx| s.preview_set_layout(l, tx)),
                })
                .collect();
            (tiles, "Saved in this note, under preview-layout")
        }
        Mode::Board => {
            let now = v.s.board_layout();
            let tiles = BoardLayout::ALL
                .into_iter()
                .map(|l| LayoutTile {
                    key: board_tile_key(l),
                    name: l.name(),
                    current: l == now,
                    plate: super::board::layout_schematic(v.p, l),
                    pick: Box::new(move |s: &mut App, tx: &mut Tx| s.board_set_layout(l, tx)),
                })
                .collect();
            (tiles, "Saved in this note, under kanban-layout")
        }
        _ => {
            let now = v.s.map_tree().opts.layout;
            let tiles = MapLayout::ALL
                .into_iter()
                .map(|l| LayoutTile {
                    key: tile_key(l),
                    name: l.name(),
                    current: l == now,
                    plate: super::map::layout_schematic(v.p, l),
                    pick: Box::new(move |s: &mut App, tx: &mut Tx| s.map_set_layout(l, tx)),
                })
                .collect();
            (tiles, "Saved in this note, under markmap")
        }
    };

    let count = tiles.len();
    let max_cols = count.min(5) as f32;
    let across = ((v.vw - 2.0 * EDGE - 2.0 * PAD + GAP) / (TILE_W + GAP))
        .floor()
        .clamp(1.0, max_cols) as usize;
    let per = if across >= count { count } else { across.min(3) };

    let mut grid = col()
        .key("layout-tiles")
        .gap(GAP)
        .role("radiogroup")
        .label("Layout")
        .focus_group();
    let mut tile_iter = tiles.into_iter().enumerate();
    let mut remaining = count;
    while remaining > 0 {
        let take = remaining.min(per);
        let mut line = row().gap(GAP);
        for _ in 0..take {
            if let Some((idx, item)) = tile_iter.next() {
                line = line.child(tile(v, &c, item, idx));
            }
        }
        grid = grid.child(line);
        remaining -= take;
    }

    let w = per as f32 * TILE_W + (per - 1) as f32 * GAP + 2.0 * PAD;
    let x = (v.s.layout_button_right - w).max(EDGE);
    let esc = keymap::label_of("Esc");
    let header = row()
        .key("layouts-header")
        .h(crate::ui::tokens::size::CONTROL_BAR)
        .gap(crate::ui::tokens::space::GAP_CONTROL)
        .center_y()
        .child(text("Layout").font(sans(scale::CONTROL, weight::SEMIBOLD)).color(c.text))
        .child(el().grow(1.0))
        .child(kbd(v.p, esc));
    let foot = text(foot_text).font(sans(scale::SMALL, weight::REGULAR)).color(v.p.mute);
    let card = popup_frame(col(), v.p)
        .key("layouts")
        .role("dialog")
        .label("Layout")
        .absolute(x, v.shell_frame().bar_bottom() + 6.0)
        .w(w)
        .padding(PAD)
        .gap(10.0)
        .radius(radius::FIELD)
        .child(header)
        .child(grid)
        .child(foot)
        .on_key(move |s: &mut App, ev: &rune::KeyEvent, tx| {
            let rune::Key::Text(t) = &ev.key else { return false };
            if ev.mods != rune::Mods::default() {
                return false;
            }
            let Ok(n) = t.parse::<usize>() else { return false };
            let Some(idx) = n.checked_sub(1) else { return false };
            match mode {
                Mode::Preview => {
                    let Some(&l) = PreviewLayout::ALL.get(idx) else { return false };
                    s.preview_set_layout(l, tx);
                    true
                }
                Mode::Board => {
                    let Some(&l) = BoardLayout::ALL.get(idx) else { return false };
                    s.board_set_layout(l, tx);
                    true
                }
                _ => {
                    let Some(&l) = MapLayout::ALL.get(idx) else { return false };
                    s.map_set_layout(l, tx);
                    true
                }
            }
        });
    Card { el: card.transition(motion::modal_fade(source)), plane: None }
}

fn tile(v: V, c: &Roles, item: LayoutTile, idx: usize) -> El {
    let plate = el()
        .w(THUMB[0])
        .h(THUMB[1])
        .radius(radius::CONTROL)
        .clip_rounded(radius::CONTROL)
        .fill(c.sunken)
        .child(item.plate);
    let digit = idx + 1;
    let key_badge = kbd(v.p, digit.to_string()).key(format!("layout-key-{digit}"));
    let mut name = row()
        .gap(5.0)
        .center_y()
        .child(key_badge)
        .child(
            text(item.name)
                .font(sans(scale::CONTROL, if item.current { weight::SEMIBOLD } else { weight::REGULAR }))
                .color(if item.current { c.text } else { v.p.mute }),
        );
    if item.current {
        name = name.child(icon(&CHECK, 10.0).color(c.accent_text));
    }
    let pick = item.pick;
    choice_card(v.p, item.key, item.name, item.current, None, move |s: &mut App, tx| pick(s, tx))
        .size(TILE_W, TILE_H)
        .padding(TILE_PAD)
        .gap(6.0)
        .items_center()
        .justify_center()
        .cursor(rune::Cursor::Pointer)
        .help(item.name)
        .child(plate)
        .child(name)
}
