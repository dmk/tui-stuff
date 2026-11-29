//! Generation -> validation -> instantiation. Generators never run game rules.
use crate::state::*;
use std::collections::{HashSet, VecDeque};

pub const WIDTH: u16 = 12;
pub const HEIGHT: u16 = 8;
pub const TILES: usize = (WIDTH * HEIGHT) as usize;

pub struct SetupRequest {
    pub seed: u64,
}
#[derive(Clone, Debug)]
pub struct Deployment {
    pub faction: Faction,
    pub kind: UnitKind,
    pub pos: Pos,
}
#[derive(Clone, Debug)]
pub struct BattleSetup {
    pub name: String,
    pub terrain: Vec<Terrain>,
    pub deployments: Vec<Deployment>,
}
pub trait BattleGenerator {
    fn generate(&self, request: &SetupRequest) -> Result<BattleSetup, String>;
}

pub struct FirstBattle;
impl BattleGenerator for FirstBattle {
    fn generate(&self, _request: &SetupRequest) -> Result<BattleSetup, String> {
        let mut terrain = vec![Terrain::Plains; TILES];
        for pos in [
            Pos::new(4, 2),
            Pos::new(5, 2),
            Pos::new(5, 4),
            Pos::new(6, 4),
        ] {
            terrain[pos.index()] = Terrain::Forest;
        }
        Ok(BattleSetup {
            name: "First Contact".into(),
            terrain,
            deployments: vec![
                Deployment {
                    faction: Faction::Player,
                    kind: UnitKind::Infantry,
                    pos: Pos::new(2, 3),
                },
                Deployment {
                    faction: Faction::Player,
                    kind: UnitKind::Archer,
                    pos: Pos::new(2, 5),
                },
                Deployment {
                    faction: Faction::Rival,
                    kind: UnitKind::Infantry,
                    pos: Pos::new(6, 3),
                },
                Deployment {
                    faction: Faction::Rival,
                    kind: UnitKind::Archer,
                    pos: Pos::new(8, 5),
                },
            ],
        })
    }
}

pub fn prepare(generator: &dyn BattleGenerator, seed: u64) -> Result<GameState, String> {
    let setup = generator.generate(&SetupRequest { seed })?;
    let battle = BattleState {
        name: setup.name,
        side: Faction::Player,
        round: 1,
        terrain: setup.terrain,
        units: setup
            .deployments
            .into_iter()
            .enumerate()
            .map(|(id, u)| BattleUnit {
                regiment: Regiment {
                    id: id as u32,
                    kind: u.kind,
                    strength: u.kind.max_strength(),
                },
                faction: u.faction,
                pos: u.pos,
                moved: false,
                done: false,
            })
            .collect(),
    };
    validate(&battle)?;
    Ok(GameState {
        scene: Scene::Battle,
        seed,
        rng_state: seed,
        revision: 0,
        pending: VecDeque::new(),
        last_command: None,
        battle,
        log: vec!["Defeat both enemy units. Keep at least one of yours alive.".into()],
    })
}

/// Also validates loaded battles; defeated units remain in the battle report.
pub fn validate(battle: &BattleState) -> Result<(), String> {
    if battle.name.trim().is_empty() || battle.terrain.len() != TILES || battle.round == 0 {
        return Err("Invalid battlefield layout.".into());
    }
    let mut ids = HashSet::new();
    let mut positions = HashSet::new();
    for side in [Faction::Player, Faction::Rival] {
        let count = battle.units.iter().filter(|u| u.faction == side).count();
        if !(1..=6).contains(&count) {
            return Err("Each side needs one to six units.".into());
        }
    }
    for u in &battle.units {
        if !u.pos.valid()
            || battle.terrain[u.pos.index()].cost().is_none()
            || !ids.insert(u.regiment.id)
            || !(0..=u.regiment.kind.max_strength()).contains(&u.regiment.strength)
            || (u.regiment.strength > 0 && !positions.insert(u.pos))
        {
            return Err("Invalid or overlapping unit deployment.".into());
        }
    }
    let start = battle.units[0].pos;
    let mut seen = HashSet::from([start]);
    let mut queue = VecDeque::from([start]);
    while let Some(pos) = queue.pop_front() {
        for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
            let (x, y) = (pos.x as i16 + dx, pos.y as i16 + dy);
            if !(0..WIDTH as i16).contains(&x) || !(0..HEIGHT as i16).contains(&y) {
                continue;
            }
            let p = Pos::new(x as u16, y as u16);
            if battle.terrain[p.index()].cost().is_some() && seen.insert(p) {
                queue.push_back(p);
            }
        }
    }
    if battle.units.iter().any(|u| !seen.contains(&u.pos)) {
        return Err("All deployments must share a traversable battlefield.".into());
    }
    Ok(())
}
