use crate::{combat, command::GameAction, state::*};
use std::cmp::Reverse;

/// Pure planner, also useful for generating replays from ordinary player actions.
pub fn order(game: &GameState, id: u32) -> Option<GameAction> {
    let battle = &game.battle;
    let actor = combat::unit(battle, id)?;
    if actor.done || actor.faction != battle.side {
        return None;
    }
    let current = actor.pos;
    let kind = actor.regiment.kind;
    let side = actor.faction;
    let distances = combat::distances(battle, id);
    let mut positions = combat::destinations(battle, id);
    if !positions.contains(&current) {
        positions.push(current);
    }
    let enemies: Vec<_> = battle
        .units
        .iter()
        .filter(|u| u.faction != side && u.regiment.strength > 0)
        .map(|u| (u.regiment.id, u.regiment.strength, u.pos))
        .collect();
    let mut best_attack = None;
    for &pos in &positions {
        let mut future = battle.clone();
        future
            .units
            .iter_mut()
            .find(|u| u.regiment.id == id)
            .unwrap()
            .pos = pos;
        for &(target, strength, _) in &enemies {
            if let Some((low, high)) = combat::damage_range(&future, id, target) {
                let score = (
                    low >= strength,
                    (low + high).min(strength * 2),
                    future.terrain[pos.index()].cover(),
                    Reverse(distances[pos.index()]),
                    Reverse(pos.y),
                    Reverse(pos.x),
                    Reverse(target),
                );
                if best_attack
                    .as_ref()
                    .is_none_or(|(best, _, _)| score > *best)
                {
                    best_attack = Some((score, pos, target));
                }
            }
        }
    }
    if let Some((_, pos, target)) = best_attack {
        return Some(if pos != current {
            GameAction::Move { unit: id, to: pos }
        } else {
            GameAction::Attack { unit: id, target }
        });
    }

    let mut approach = None;
    for pos in positions {
        let mut future = battle.clone();
        future
            .units
            .iter_mut()
            .find(|u| u.regiment.id == id)
            .unwrap()
            .pos = pos;
        let costs = combat::distances(&future, id);
        let (min, max) = kind.range();
        let remaining = costs
            .into_iter()
            .enumerate()
            .filter_map(|(i, cost)| {
                let tile = Pos::new((i % 12) as u16, (i / 12) as u16);
                (cost != u16::MAX
                    && !combat::occupied(&future, tile, id)
                    && enemies
                        .iter()
                        .any(|&(_, _, enemy)| (min..=max).contains(&tile.distance(enemy))))
                .then_some(cost)
            })
            .min()
            .unwrap_or(u16::MAX);
        let score = (
            Reverse(remaining),
            future.terrain[pos.index()].cover(),
            Reverse(distances[pos.index()]),
            Reverse(pos.y),
            Reverse(pos.x),
        );
        if approach.as_ref().is_none_or(|(best, _)| score > *best) {
            approach = Some((score, pos));
        }
    }
    Some(match approach {
        Some((_, pos)) if pos != current => GameAction::Move { unit: id, to: pos },
        _ => GameAction::Wait(id),
    })
}
