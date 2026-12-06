use crate::state::*;
use std::{cmp::Reverse, collections::BinaryHeap};

pub fn unit(battle: &BattleState, id: u32) -> Option<&BattleUnit> {
    battle
        .units
        .iter()
        .find(|u| u.regiment.id == id && u.regiment.strength > 0)
}

pub fn distances(battle: &BattleState, id: u32) -> [u16; 96] {
    let mut distances = [u16::MAX; 96];
    let Some(unit) = unit(battle, id) else {
        return distances;
    };
    distances[unit.pos.index()] = 0;
    let mut queue = BinaryHeap::from([Reverse((0, unit.pos.index()))]);
    while let Some(Reverse((cost, index))) = queue.pop() {
        if cost != distances[index] {
            continue;
        }
        let pos = Pos::new((index % 12) as u16, (index / 12) as u16);
        for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
            let (x, y) = (pos.x as i16 + dx, pos.y as i16 + dy);
            if !(0..12).contains(&x) || !(0..8).contains(&y) {
                continue;
            }
            let next = Pos::new(x as u16, y as u16);
            let Some(step) = battle.terrain[next.index()].cost() else {
                continue;
            };
            if battle
                .units
                .iter()
                .any(|u| u.regiment.strength > 0 && u.faction != unit.faction && u.pos == next)
            {
                continue;
            }
            let next_cost = cost + step;
            if next_cost < distances[next.index()] {
                distances[next.index()] = next_cost;
                queue.push(Reverse((next_cost, next.index())));
            }
        }
    }
    distances
}

pub fn occupied(battle: &BattleState, pos: Pos, except: u32) -> bool {
    battle
        .units
        .iter()
        .any(|u| u.regiment.strength > 0 && u.regiment.id != except && u.pos == pos)
}

pub fn destinations(battle: &BattleState, id: u32) -> Vec<Pos> {
    let Some(u) = unit(battle, id) else {
        return Vec::new();
    };
    if u.done || u.moved || u.faction != battle.side {
        return Vec::new();
    }
    distances(battle, id)
        .into_iter()
        .enumerate()
        .filter_map(|(i, distance)| {
            let pos = Pos::new((i % 12) as u16, (i / 12) as u16);
            (distance <= u.regiment.kind.movement() && !occupied(battle, pos, id)).then_some(pos)
        })
        .collect()
}

pub fn move_unit(battle: &mut BattleState, id: u32, to: Pos) -> Result<(), String> {
    if !to.valid() || !destinations(battle, id).contains(&to) {
        return Err("That tile is not a legal destination.".into());
    }
    let u = battle
        .units
        .iter_mut()
        .find(|u| u.regiment.id == id)
        .unwrap();
    if u.pos == to {
        return Err("Choose a different destination.".into());
    }
    u.pos = to;
    u.moved = true;
    Ok(())
}

pub fn damage_range(battle: &BattleState, attacker: u32, target: u32) -> Option<(i16, i16)> {
    let a = unit(battle, attacker)?;
    let t = unit(battle, target)?;
    if a.faction == t.faction {
        return None;
    }
    let (min, max) = a.regiment.kind.range();
    let distance = a.pos.distance(t.pos);
    if distance < min || distance > max {
        return None;
    }
    let base = a.regiment.kind.damage()
        + if a.regiment.kind.counters(t.regiment.kind) {
            2
        } else {
            0
        }
        - battle.terrain[t.pos.index()].cover();
    Some(((base - 1).max(1), (base + 1).max(1)))
}

pub fn attack(game: &mut GameState, attacker: u32, target: u32) -> Result<(Pos, i16), String> {
    let battle = &game.battle;
    let a = unit(battle, attacker).ok_or("Select a living regiment.")?;
    if a.faction != battle.side || a.done {
        return Err("This regiment has already acted.".into());
    }
    let (_, high) =
        damage_range(battle, attacker, target).ok_or("Target is outside attack range.")?;
    let target_unit = unit(battle, target).unwrap();
    let pos = target_unit.pos;
    let attacker_name = a.regiment.kind.name();
    let target_name = target_unit.regiment.kind.name();
    // Compute the unclamped base again: a clamped lower bound is not a new distribution.
    let base = a.regiment.kind.damage()
        + if a.regiment.kind.counters(target_unit.regiment.kind) {
            2
        } else {
            0
        }
        - battle.terrain[pos.index()].cover();
    let damage = (base + game.roll()).max(1).min(high);
    let battle = &mut game.battle;
    for u in &mut battle.units {
        if u.regiment.id == attacker {
            u.done = true;
        }
        if u.regiment.id == target {
            u.regiment.strength = (u.regiment.strength - damage).max(0);
        }
    }
    game.note(format!("{attacker_name} hits {target_name} for {damage}."));
    Ok((pos, damage))
}

pub fn wait(battle: &mut BattleState, id: u32) -> Result<(), String> {
    let side = battle.side;
    let u = battle
        .units
        .iter_mut()
        .find(|u| u.regiment.id == id && u.regiment.strength > 0 && !u.done && u.faction == side)
        .ok_or("No ready regiment selected.")?;
    u.done = true;
    Ok(())
}

pub fn winner(battle: &BattleState) -> Option<Faction> {
    let alive = |side| {
        battle
            .units
            .iter()
            .any(|u| u.faction == side && u.regiment.strength > 0)
    };
    if !alive(Faction::Player) {
        Some(Faction::Rival)
    } else if !alive(Faction::Rival) {
        Some(Faction::Player)
    } else {
        None
    }
}

pub fn side_finished(battle: &BattleState) -> bool {
    battle
        .units
        .iter()
        .filter(|u| u.faction == battle.side && u.regiment.strength > 0)
        .all(|u| u.done)
}

pub fn next_side(battle: &mut BattleState) {
    battle.side = if battle.side == Faction::Player {
        Faction::Rival
    } else {
        Faction::Player
    };
    if battle.side == Faction::Player {
        battle.round += 1;
    }
    for u in &mut battle.units {
        if u.faction == battle.side {
            u.moved = false;
            u.done = false;
        }
    }
}
