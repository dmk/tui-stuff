# Iron Provinces — First Contact

One turn-based battle, played on a full-width terminal battlefield. Command two
formations of soldiers against an enemy infantry and archer force. Defeat the
enemy while keeping at least one of your units alive.

```sh
cargo run --manifest-path archive/iron-provinces/Cargo.toml
```

Use a terminal of at least **80×34**, preferably **112×42** or larger.

- **Enter** starts the interactive intro. **Tab** skips it at any point.
- Use the **arrow keys**, then **Enter** to select your blue formation.
- Green tiles show available movement. Point at a destination, read the preview,
  and press **Enter** to move.
- Point at a red enemy. The bottom strip shows the damage range; **Enter** attacks.
- Each unit can move once, then attack once. Attacking finishes its activation.
- **Space** ends your turn; confirm to let unused units wait. Fully acted sides
  end automatically. **Escape** deselects or pauses; **?** shows help.
- **R** restarts the battle and its intro, after confirmation. **S** saves,
  **Shift-L** loads, and **Q** opens the quit confirmation.

Infantry uses shields and spears; archers carry bows. Formation colors and
standards distinguish the two forces. Remaining strength appears below each
formation; a compact context hint appears only for the current selection or action.
Controls occupy one muted row; `?` opens the detailed field notes.
There is no side menu, campaign map, construction, or economy in this version.

The intro observes actual accepted actions. It uses the same battle rules as
ordinary play; skipping it never changes units, randomness, or the battlefield.
Start directly without it using `--skip-intro`.

## Setup and rules

`BattleGenerator::generate(SetupRequest)` returns terrain and deployments.
`setup::prepare` validates the 12×8 layout, unit placement and connectivity before
instantiating game state. `FirstBattle` is currently handcrafted; another seeded
generator can supply different terrain, compositions and positions through the
same interface. Rules, AI and rendering do not select or generate the scenario.

Rules are pure and composable. Follow-up actions retain causal parent links and
execute in FIFO order. Save format 4 stores the battlefield, pending action queue,
and RNG; earlier campaign prototype saves are not loaded into this battle.

## Checks and replay

Run these from the repository root:

```sh
cargo test --manifest-path archive/iron-provinces/Cargo.toml
cargo clippy --manifest-path archive/iron-provinces/Cargo.toml --all-targets -- -D warnings
cargo run --manifest-path archive/iron-provinces/Cargo.toml -- \
  --seed 123 --debug-render-once \
  --debug-actions-in archive/iron-provinces/scenarios/victory.json
```

Replays process the same follow-up effects as live play and never write the
normal save slot. `--debug-state-in`, `--debug-state-out`, recording, and schema
exports remain available. See [ARCHITECTURE.md](ARCHITECTURE.md).
