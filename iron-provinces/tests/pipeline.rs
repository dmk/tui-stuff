use iron_provinces::{
    command::{Command, GameAction},
    rules::{self, Rule, RuleResult},
    state::*,
};
struct Reject;
impl Rule for Reject {
    fn apply(&self, _: GameState, _: &Command) -> RuleResult<GameState> {
        Err("rejected".into())
    }
}
struct Branches;
impl Rule for Branches {
    fn follow_ups(&self, _: &GameState, c: &Command) -> Vec<Command> {
        match c.action {
            GameAction::Move { unit: 0, .. } => vec![
                Command::new(Faction::Player, GameAction::Wait(0)),
                Command::new(
                    Faction::Player,
                    GameAction::Move {
                        unit: 1,
                        to: Pos::new(3, 5),
                    },
                ),
            ],
            GameAction::Wait(0) => vec![Command::new(Faction::Player, GameAction::Wait(1))],
            _ => vec![],
        }
    }
}
#[test]
fn nested_followups_keep_causal_parents_and_fifo_order() {
    let pipeline: [&dyn Rule; 4] = [&rules::Phase, &rules::Movement, &rules::Wait, &Branches];
    let mut game = rules::evaluate_with(
        &GameState::new(1),
        &Command::new(
            Faction::Player,
            GameAction::Move {
                unit: 0,
                to: Pos::new(3, 3),
            },
        ),
        &pipeline,
    )
    .unwrap();
    let mut trace = vec![(1, None)];
    while let Some(c) = game.pending.front().cloned() {
        game = rules::evaluate_with(&game, &c, &pipeline).unwrap();
        trace.push((game.revision, game.last_command.as_ref().unwrap().caused_by));
    }
    assert_eq!(
        trace,
        vec![(1, None), (2, Some(1)), (3, Some(1)), (4, Some(2))]
    );
}
#[test]
fn rejected_damage_rolls_back_state_rng_and_followups() {
    let game = rules::evaluate(
        &GameState::new(123),
        Faction::Player,
        &GameAction::Move {
            unit: 0,
            to: Pos::new(5, 3),
        },
    )
    .unwrap();
    let before = game.clone();
    let c = Command::new(Faction::Player, GameAction::Attack { unit: 0, target: 2 });
    assert!(rules::evaluate_with(&game, &c, &[&rules::Phase, &rules::Attack, &Reject]).is_err());
    assert_eq!(game, before);
    assert_eq!(
        rules::evaluate(&game, c.actor, &c.action).unwrap(),
        rules::evaluate(&game, c.actor, &c.action).unwrap()
    );
}
