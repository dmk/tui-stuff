mod common;
use common::reducer;
use iron_provinces::{
    action::Action,
    reducer::pointed_action,
    state::*,
    ui::{BoardLayout, GameUi},
};
use ratatui::layout::Rect;
use tui_dispatch::testing::RenderHarness;
fn render(s: &AppState, w: u16, h: u16) -> String {
    let mut harness = RenderHarness::new(w, h);
    let mut ui = GameUi;
    harness.render_to_string_plain(|f| ui.render(f, f.area(), s))
}
#[test]
fn full_width_battle_and_guidance_fit_all_supported_sizes() {
    for (w, h, tile) in [(80, 34, 6), (112, 42, 8), (160, 50, 10)] {
        let s = AppState::new(123);
        let text = render(&s, w, h);
        assert!(text.contains("FIRST CONTACT"));
        assert!(text.contains("skip intro"));
        assert!(text.contains("Defeat the enemy"));
        assert!(!text.contains("GOLD") && !text.contains("PROVINCE") && !text.contains('─'));
        assert_eq!(text.lines().count(), h as usize);
        let layout = BoardLayout::fit(Rect::new(2, 3, w - 4, h - 7)).unwrap();
        assert_eq!(layout.tile_w, tile);
        assert_eq!(layout.rect.x, (w - layout.rect.width) / 2);
    }
}
#[test]
fn cursor_shows_a_real_damage_preview_and_rendering_is_read_only() {
    let mut s = AppState::new(123);
    reducer(&mut s, Action::Confirm);
    reducer(&mut s, Action::Confirm);
    for _ in 0..3 {
        reducer(&mut s, Action::CursorMove { dx: 1, dy: 0 });
    }
    reducer(&mut s, Action::Confirm);
    reducer(&mut s, Action::CursorMove { dx: 1, dy: 0 });
    assert!(pointed_action(&s).is_some());
    let before = s.clone();
    let text = render(&s, 80, 34);
    assert!(text.contains("3–5 damage"));
    assert_eq!(s, before);
    assert!(render(&s, 79, 30).contains("Resize to at least 80×34"));
}

#[test]
fn onboarding_and_play_share_a_compact_two_line_footer() {
    let mut states = vec![AppState::new(123)];
    let mut selected = AppState::new(123);
    reducer(&mut selected, Action::Confirm);
    reducer(&mut selected, Action::Confirm);
    states.push(selected.clone());
    reducer(&mut selected, Action::SkipIntro);
    states.push(selected);
    for state in states {
        let text = render(&state, 80, 34);
        let footer: Vec<_> = text
            .lines()
            .skip(28)
            .filter(|line| !line.trim().is_empty())
            .collect();
        assert_eq!(footer.len(), 2, "{footer:?}");
        assert!(!text.contains("OBJECTIVE"));
        assert!(!text.contains("movement · Enter to confirm"));
    }
}

#[test]
fn detailed_instructions_are_only_shown_on_request() {
    let mut s = AppState::new(123);
    reducer(&mut s, Action::SkipIntro);
    assert!(!render(&s, 80, 34).contains("FIELD NOTES"));
    let before = s.game.clone();
    reducer(&mut s, Action::Help);
    let text = render(&s, 80, 34);
    assert!(text.contains("FIELD NOTES"));
    assert!(text.contains("range 2–3"));
    assert_eq!(s.game, before);
}
