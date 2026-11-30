# Done

## Scaffold: Rust + Git

- [x] 1. Cargo binary `drl-intersection` + macroquad Hello World
- [x] 2. `.gitignore`, README, MIT LICENSE
- [x] 3. Docs Kanban: `docs/status/status.md` + `done.md`
- [x] 4. GitHub `main` (`RunBerserk/drl-intersection`)

## Viz: intersection map `[viz-intersection-map]`

- [x] 1. Top-down 4-way roads (N–S / E–W asphalt)
- [x] 2. Dashed center lines + edge lane marks on approaches
- [x] 3. White stop lines on all four approaches
- [x] 4. Esc quit via `input::quit_pressed` (HUD hint)

## Env: intersection physics `[env-intersection-physics]`

- [x] 1. Lib `intersection`: `Action` / `Phase` / cars / `step` / `observation`
- [x] 2. NS↔EW phases with min-green; reward `-waiting`; episode cap `MAX_STEPS`
- [x] 3. Demo: fixed timestep, 1/A & 2/D phases, R reset; viz cars + lights
- [x] 4. Unit tests (switch lock, red stop, green go, reward, done)

## RL: Burn policy + training `[rl-burn-policy]`

- [x] 1. Lib layout: `intersection` / `policy` / `train`; `train` binary
- [x] 2. Burn 0.21 policy MLP (7→64→2) on `Autodiff<NdArray>`
- [x] 3. REINFORCE loop (Adam, return norm, entropy, pressure-shaped reward)
- [x] 4. Saves `artifacts/policy.mpk`; README training section

## Demo: policy eval `[demo-eval-loop]`

- [x] 1. `agent::Agent` loads `artifacts/policy.mpk` (NdArray inference)
- [x] 2. Demo starts in agent mode when weights exist; **P** toggles manual
- [x] 3. Greedy actions; keyboard override; auto-reset ~1s after episode end
- [x] 4. HUD mode indicator; load test when artifact is present

## Probe: Versus `[versus-probe-max-pressure]`

- [x] 1. Versus-lang evaluated → **drop** (no Rust embed; see [notes.md](notes.md))
- [x] 2. No scripting layer added (Rhai also rejected as unnecessary complexity)

## Docs: README demo `[docs-readme-demo]`

- [x] 1. Stack table (env params, obs/actions, Burn + macroquad + REINFORCE)
- [x] 2. Run-demo / run-train / tests: keys, min-green, `policy.mpk`, train horizon
- [x] 3. Binary overview, layout, requirements, notes link (parity with balancer)

## Game: NEON GRIDLOCK `[game-neon-gridlock]`

- [x] 1. New default binary `neon-gridlock` (`src/game/`): 7×7 road grid city, buildings with fake-3D roofs, parks, parking lots
- [x] 2. All 49 junction signals driven by the trained policy (`Agent::act_batch`, one forward pass per tick); yellow phase; max-pressure fallback
- [x] 3. Lane-following civilian traffic (turns, red stops, gap keeping), pedestrians, arcade car physics, collisions, damage, fire, explosions
- [x] 4. Player on foot / in car, carjacking, heat stars + police pursuit (grid pathing), cuffed / flatlined respawns
- [x] 5. Courier jobs, cash pickups, green-wave combo, near-miss and drift bonuses, signal hack (Q), EMP (E), AI vision overlay (Tab)
- [x] 6. HUD (cash, stars, health, job timer, abilities, minimap with live signal states), title + pause screens, DPI-independent canvas
- [x] 7. Procedural audio (`src/game/audio.rs`): engine/siren/skid loops, 18 one-shot SFX, synthwave music; F1 controls screen, M/N music & mute
- [x] 8. Beaver reskin ("Grand Beaver Auto"): log cars with stone wheels and beaver drivers, beaver pedestrians, log cabins with gabled roofs, dirt roads, boardwalks, pond lodges; sponsor rooftop billboards (optional `assets/sponsor_logo.png`)
