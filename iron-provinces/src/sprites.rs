//! Tiny hand-drawn pixel formations, composited with Unicode half blocks.
//! Sprite pixels are presentation data; no rule or setup depends on them.
use crate::state::{BattleUnit, Faction, UnitKind};
use ratatui::{layout::Rect, style::Color, Frame};

type Rgb = (u8, u8, u8);
fn color((r, g, b): Rgb) -> Color {
    Color::Rgb(r, g, b)
}
fn ink(pixel: u8, side: Faction, spent: bool, tick: u64) -> Option<Color> {
    let (cloth, shield, shade) = if side == Faction::Player {
        ((72, 149, 197), (105, 187, 217), (43, 89, 133))
    } else {
        ((191, 79, 67), (229, 120, 91), (117, 52, 49))
    };
    let rgb = match pixel {
        b'h' => (204, 208, 191),
        b'f' => (225, 184, 128),
        b'S' => shield,
        b's' => shade,
        b'B' => cloth,
        b'|' | b'=' | b'>' => (228, 218, 177),
        b'b' => (74, 63, 52),
        b')' | b'p' => (159, 115, 66),
        b'P' => {
            if (tick / 4).is_multiple_of(2) {
                shield
            } else {
                cloth
            }
        }
        b'L' => (157, 122, 80),
        b'l' => (99, 76, 57),
        b'g' => (51, 99, 64),
        b'G' => (80, 129, 72),
        b't' => (114, 92, 58),
        _ => return None,
    };
    Some(color(if spent {
        (
            ((rgb.0 as u16 + 69) / 2) as u8,
            ((rgb.1 as u16 + 79) / 2) as u8,
            ((rgb.2 as u16 + 70) / 2) as u8,
        )
    } else {
        rgb
    }))
}

// 2 soldiers at compact/medium sizes; 3 soldiers at large size. The last
// column in medium/large formations carries a faction standard.
fn art(kind: UnitKind, width: u16) -> &'static [&'static str] {
    match (kind, width) {
        (UnitKind::Infantry, 0..=6) => &[" h  h ", "Sf|Sf|", "SB|SB|", "b bb b"],
        (UnitKind::Infantry, 7..=8) => &[
            " h   h P", "hhh hhhp", " f|  f|p", "SB| SB|p", "Ss| Ss|p", "b b b b ",
        ],
        (UnitKind::Infantry, _) => &[
            " h  h  h P",
            "hhhhhhhhhp",
            " f| f| f|p",
            "SB|SB|SB|p",
            "Ss|Ss|Ss|p",
            " B  B  B p",
            "b bb bb b ",
            "b bb bb b ",
        ],
        (UnitKind::Archer, 0..=6) => &[" h  h ", " f) f)", "BB)BB)", "b bb b"],
        (UnitKind::Archer, 7..=8) => &[
            " h   h P", " f)  f)p", " BB) BB)", " B=> B=>", " B ) B )", "b b b b ",
        ],
        (UnitKind::Archer, _) => &[
            " h  h  h P",
            " f) f) f)p",
            " B) B) B)p",
            "BB=>B=>B=>",
            " B) B) B)p",
            " B  B  B p",
            "b bb bb b ",
            "b bb bb b ",
        ],
        (UnitKind::Cavalry, 0..=6) => &[" h  L ", " B LLL", "LLLLL ", "b b b "],
        (UnitKind::Cavalry, 7..=8) => &[
            " h     P", " f   LLp", " BB LLLp", "LLLLLL p", " LllL  p", " b  b   ",
        ],
        (UnitKind::Cavalry, _) => &[
            "  h      P",
            " hfh     p",
            "  BB  LL p",
            " LBB LLLLp",
            "LLLLLLLL p",
            " LllllL  p",
            " b b  b  p",
            " b b  b   ",
        ],
    }
}

fn paint(
    frame: &mut Frame,
    area: Rect,
    rows: &[&str],
    side: Faction,
    spent: bool,
    tick: u64,
    mirror: bool,
) {
    for y in 0..area.height {
        for x in 0..area.width {
            let sx = if mirror { area.width - 1 - x } else { x } as usize;
            let sample = |py: usize| {
                rows.get(py)
                    .and_then(|r| r.as_bytes().get(sx))
                    .and_then(|&pixel| ink(pixel, side, spent, tick))
            };
            let top = sample(y as usize * 2);
            let bottom = sample(y as usize * 2 + 1);
            let Some(cell) = frame.buffer_mut().cell_mut((area.x + x, area.y + y)) else {
                continue;
            };
            match (top, bottom) {
                (Some(top), Some(bottom)) => {
                    cell.set_char('▀').set_fg(top).set_bg(bottom);
                }
                (Some(top), None) => {
                    cell.set_char('▀').set_fg(top);
                }
                (None, Some(bottom)) => {
                    cell.set_char('▄').set_fg(bottom);
                }
                _ => {}
            }
        }
    }
}

pub fn draw(frame: &mut Frame, tile: Rect, unit: &BattleUnit, tick: u64) {
    // Clear terrain glyphs under the formation, retaining its terrain/selection
    // background. No opaque rectangular sprite background is painted.
    for y in tile.y..tile.bottom() {
        for x in tile.x..tile.right() {
            if let Some(cell) = frame.buffer_mut().cell_mut((x, y)) {
                cell.set_char(' ');
            }
        }
    }
    let rows = art(unit.regiment.kind, tile.width);
    paint(
        frame,
        Rect::new(tile.x, tile.y, tile.width, tile.height - 1),
        rows,
        unit.faction,
        unit.done,
        tick,
        unit.faction == Faction::Rival,
    );
}

pub fn forest(frame: &mut Frame, tile: Rect) {
    let rows: &[&str] = match tile.width {
        0..=6 => &[" G    ", "gGg G ", "gGggGg", " t gGg", "    t ", "      "],
        7..=8 => &[
            "  G   G ", " gGg gGg", "ggGgggGg", " gGg gGg", "  t   t ", "        ", "        ",
            "        ",
        ],
        _ => &[
            "  G    G  ",
            " gGg  gGg ",
            "ggGg ggGgg",
            "ggGggggGgg",
            " gGg  gGg ",
            "  t    t  ",
            "          ",
            "          ",
            "          ",
            "          ",
        ],
    };
    paint(frame, tile, rows, Faction::Player, false, 0, false);
}
