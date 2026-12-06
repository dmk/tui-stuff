use iron_provinces::{setup::*, state::*};
struct Alternate;
impl BattleGenerator for Alternate {
    fn generate(&self, request: &SetupRequest) -> Result<BattleSetup, String> {
        let mut setup = FirstBattle.generate(request)?;
        setup.name = format!("Seed {}", request.seed);
        setup.terrain[Pos::new(9, 2).index()] = Terrain::Hill;
        setup.deployments[1].kind = UnitKind::Cavalry;
        setup.deployments[1].pos = Pos::new(3, 6);
        Ok(setup)
    }
}
struct Broken;
impl BattleGenerator for Broken {
    fn generate(&self, _: &SetupRequest) -> Result<BattleSetup, String> {
        Err("generator failed".into())
    }
}
#[test]
fn generators_share_the_validated_instantiation_pipeline() {
    let first = prepare(&FirstBattle, 42).unwrap();
    assert_eq!(first, prepare(&FirstBattle, 42).unwrap());
    let alternate = prepare(&Alternate, 42).unwrap();
    assert_eq!(alternate.battle.name, "Seed 42");
    assert_eq!(alternate.battle.units[1].regiment.kind, UnitKind::Cavalry);
    assert_eq!(alternate.rng_state, 42);
    assert!(alternate.pending.is_empty());
    assert_eq!(prepare(&Broken, 0).unwrap_err(), "generator failed");
}
#[test]
fn malformed_or_disconnected_deployments_are_rejected() {
    let game = prepare(&FirstBattle, 1).unwrap();
    let mut b = game.battle.clone();
    b.terrain.pop();
    assert!(validate(&b).is_err());
    let mut b = game.battle.clone();
    b.units[1].pos = b.units[0].pos;
    assert!(validate(&b).is_err());
    let mut b = game.battle.clone();
    b.units[0].pos = Pos::new(99, 0);
    assert!(validate(&b).is_err());
    let mut b = game.battle.clone();
    for y in 0..HEIGHT {
        b.terrain[Pos::new(5, y).index()] = Terrain::Water;
    }
    assert!(validate(&b).is_err());
    b.terrain[Pos::new(5, 3).index()] = Terrain::Bridge;
    assert!(validate(&b).is_ok());
}
