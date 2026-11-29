# A single battle

The application starts directly in one battle. Campaign state and economy
commands have been removed from the active model.

## Setup

`setup::BattleGenerator` accepts a seed-bearing `SetupRequest` and produces a
`BattleSetup`: name, terrain, and unit deployments. `setup::prepare` validates and
instantiates that data. Current battlefields are 12×8. Deployments must be unique,
passable, connected, and include one to six units on each side. A generator failure
or invalid layout returns an error before gameplay starts.

`FirstBattle` is the initial handcrafted generator. Tests use an alternate seeded
generator to exercise the same path. Generation does not dispatch gameplay actions
or run rules, and generators need no rendering or runtime objects.

## Commands and rules

Domain `GameAction` contains movement, attacks, waiting, turn ending, surrender,
and battle completion. `Command` adds actor and causal parent metadata. Application
`Action` handles input, teaching, persistence and runtime delivery separately.

A `Rule` checks immutable state, transforms one owned working copy, and can return
multiple follow-ups. Rejection discards the whole transition, including RNG draws.
Accepted children are stamped with the producing revision and appended to the
pending queue. FIFO ordering preserves existing siblings ahead of new children.
`last_command` retains the latest executed command and its parent.

AI is read-only planning. It returns an order which goes through the same rules.
Enemy moves, attacks, side changes, and `FinishBattle` are explicit follow-up
actions. There is no hidden battle-resolution loop in the rules.

## Delivery, cancellation and saves

The reducer publishes accepted state and emits `Effect::Dispatch` through the
existing tui-dispatch runtime. The callback contains its command, game revision,
and session generation. Stale or duplicate callbacks cannot advance the game.
Pausing invalidates queued callbacks while retaining pending work; resuming emits
a fresh callback. Save/load/exit remain runtime effects.

Save format 4 stores actual battle state, RNG and pending causal actions. Saving
between a final attack and `FinishBattle` is supported. Loading resumes the battle
without replaying the introduction. Headless replay drains the same dispatch
effects outside the rules and does not write normal save slots.

## Teaching and presentation

The intro lives in application state and observes accepted player actions. Its
steps teach selection, movement, attack previews and turn ending. Legal play is
never restricted to a scripted move. Completed skills can be learned out of order;
skipping only disables guidance and cannot change the battle.

The full-width renderer has no side menu or bordered panels. Static pixel
formations use half-block cells and faction palettes; they do not influence
mechanics. Context, previews and teaching share one hint line above a muted controls row.
The HUD is compact and terrain is deliberately subdued to emphasize the artwork.
Detailed instructions are shown only on demand. Tests cover
setup validation, alternate generators, real intro completion and skipping,
combat legality, pure rollback, branching causality, save/resume at every battle
follow-up, rendering at three sizes and real CLI victory/defeat replays.
