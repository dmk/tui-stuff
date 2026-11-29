use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Faction {
    Player,
    Rival,
}

impl Faction {
    pub fn index(self) -> usize {
        match self {
            Self::Player => 0,
            Self::Rival => 1,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Player => "YOUR",
            Self::Rival => "ENEMY",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum UnitKind {
    Infantry,
    Archer,
    Cavalry,
}

impl UnitKind {
    pub const ALL: [Self; 3] = [Self::Infantry, Self::Archer, Self::Cavalry];
    pub fn name(self) -> &'static str {
        match self {
            Self::Infantry => "Infantry",
            Self::Archer => "Archer",
            Self::Cavalry => "Cavalry",
        }
    }
    pub fn max_strength(self) -> i16 {
        match self {
            Self::Infantry => 12,
            Self::Archer => 8,
            Self::Cavalry => 10,
        }
    }
    pub fn movement(self) -> u16 {
        match self {
            Self::Infantry => 3,
            Self::Archer => 2,
            Self::Cavalry => 4,
        }
    }
    pub fn damage(self) -> i16 {
        if self == Self::Archer {
            3
        } else {
            4
        }
    }
    pub fn range(self) -> (u16, u16) {
        if self == Self::Archer {
            (2, 3)
        } else {
            (1, 1)
        }
    }
    pub fn counters(self, other: Self) -> bool {
        matches!(
            (self, other),
            (Self::Infantry, Self::Cavalry)
                | (Self::Archer, Self::Infantry)
                | (Self::Cavalry, Self::Archer)
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Regiment {
    pub id: u32,
    pub kind: UnitKind,
    pub strength: i16,
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
pub struct Pos {
    pub x: u16,
    pub y: u16,
}

impl Pos {
    pub const fn new(x: u16, y: u16) -> Self {
        Self { x, y }
    }
    pub fn distance(self, other: Self) -> u16 {
        self.x.abs_diff(other.x) + self.y.abs_diff(other.y)
    }
    pub fn index(self) -> usize {
        usize::from(self.y * 12 + self.x)
    }
    pub fn valid(self) -> bool {
        self.x < 12 && self.y < 8
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Terrain {
    Plains,
    Forest,
    Hill,
    Water,
    Bridge,
}

impl Terrain {
    pub fn cost(self) -> Option<u16> {
        match self {
            Self::Water => None,
            Self::Forest | Self::Hill => Some(2),
            _ => Some(1),
        }
    }
    pub fn cover(self) -> i16 {
        i16::from(matches!(self, Self::Forest | Self::Hill))
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Plains => "Grassland",
            Self::Forest => "Forest / cover",
            Self::Hill => "Hills / cover",
            Self::Water => "Water / blocked",
            Self::Bridge => "Bridge",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BattleUnit {
    pub regiment: Regiment,
    pub faction: Faction,
    pub pos: Pos,
    pub moved: bool,
    pub done: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BattleState {
    pub name: String,
    pub side: Faction,
    pub round: u32,
    pub terrain: Vec<Terrain>,
    pub units: Vec<BattleUnit>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Scene {
    Battle,
    Victory,
    Defeat,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GameState {
    pub scene: Scene,
    pub seed: u64,
    pub rng_state: u64,
    pub revision: u64,
    pub pending: std::collections::VecDeque<crate::command::Command>,
    pub last_command: Option<crate::command::Command>,
    pub battle: BattleState,
    pub log: Vec<String>,
}

impl GameState {
    pub fn new(seed: u64) -> Self {
        crate::setup::prepare(&crate::setup::FirstBattle, seed)
            .expect("embedded battle setup is valid")
    }
    pub fn note(&mut self, message: impl Into<String>) {
        self.log.push(message.into());
        if self.log.len() > 80 {
            self.log.remove(0);
        }
    }
    pub fn roll(&mut self) -> i16 {
        // SplitMix64, with rejection sampling for unbiased three-way damage rolls.
        loop {
            self.rng_state = self.rng_state.wrapping_add(0x9E3779B97F4A7C15);
            let mut value = self.rng_state;
            value = (value ^ (value >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
            value = (value ^ (value >> 27)).wrapping_mul(0x94D049BB133111EB);
            value ^= value >> 31;
            if value < u64::MAX {
                return (value % 3) as i16 - 1;
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Prompt {
    None,
    Help,
    EndTurn,
    Restart,
    Quit,
}

#[derive(
    Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema, tui_dispatch::DebugState,
)]
pub struct AppState {
    #[debug(debug_fmt)]
    pub game: GameState,
    #[debug(debug_fmt)]
    pub intro: crate::intro::Intro,
    pub width: u16,
    pub height: u16,
    pub tick: u64,
    #[debug(debug_fmt)]
    pub cursor: Pos,
    pub selected: Option<u32>,
    #[debug(debug_fmt)]
    pub prompt: Prompt,
    pub status: String,
    pub save_enabled: bool,
    pub save_busy: bool,
    pub quit_after_save: bool,
    pub generation: u64,
    pub progress_paused: bool,
}
impl AppState {
    pub fn new(seed: u64) -> Self {
        let game = GameState::new(seed);
        let cursor = game
            .battle
            .units
            .iter()
            .find(|u| u.faction == Faction::Player)
            .unwrap()
            .pos;
        Self {
            game,
            intro: crate::intro::Intro::default(),
            width: 112,
            height: 42,
            tick: 0,
            cursor,
            selected: None,
            prompt: Prompt::None,
            status: String::new(),
            save_enabled: false,
            save_busy: false,
            quit_after_save: false,
            generation: 0,
            progress_paused: false,
        }
    }
    pub fn ready(&self) -> bool {
        self.width >= crate::MIN_WIDTH && self.height >= crate::MIN_HEIGHT
    }
}
