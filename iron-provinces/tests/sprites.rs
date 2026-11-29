use iron_provinces::{sprites, state::*};
use ratatui::{backend::TestBackend, layout::Rect, style::Color, Terminal};
#[test]
fn all_formations_fit_their_tiles_and_have_pixel_art_and_faction_colors() {
    for (w, h) in [(6, 3), (8, 4), (10, 5)] {
        for kind in UnitKind::ALL {
            for faction in [Faction::Player, Faction::Rival] {
                let mut terminal = Terminal::new(TestBackend::new(16, 10)).unwrap();
                let tile = Rect::new(2, 2, w, h);
                let u = BattleUnit {
                    regiment: Regiment {
                        id: 0,
                        kind,
                        strength: kind.max_strength(),
                    },
                    faction,
                    pos: Pos::new(0, 0),
                    moved: false,
                    done: false,
                };
                terminal
                    .draw(|frame| {
                        for cell in &mut frame.buffer_mut().content {
                            cell.set_char('@').set_bg(Color::Black);
                        }
                        sprites::draw(frame, tile, &u, 0);
                    })
                    .unwrap();
                let buffer = terminal.backend().buffer();
                let mut colored = 0;
                let mut pixels = 0;
                for y in 0..10 {
                    for x in 0..16 {
                        let c = &buffer[(x, y)];
                        if tile.contains((x, y).into()) {
                            if matches!(c.fg, Color::Rgb(..)) {
                                colored += 1;
                            }
                            if c.symbol() == "▀" || c.symbol() == "▄" {
                                pixels += 1;
                            }
                        } else {
                            assert_eq!(c.symbol(), "@");
                        }
                    }
                }
                assert!(colored > 5 && pixels > 5, "{kind:?} {faction:?} at {w}×{h}");
            }
        }
    }
}
