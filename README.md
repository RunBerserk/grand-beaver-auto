# Grand Beaver Auto

[![CI](https://github.com/RunBerserk/grand-beaver-auto/actions/workflows/ci.yml/badge.svg)](https://github.com/RunBerserk/grand-beaver-auto/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-pink.svg)](LICENSE)

A top-down beaver-town sandbox written in Rust where **every traffic light is run by a neural network**. The network is a deep-reinforcement-learning policy trained in this repo with [Burn](https://burn.dev/). Welcome to **Lodgeville**: log cabins, dirt roads and boardwalks, beaver lodges in the park ponds, and log cars rolling on stone wheels. You play a hard-hat beaver who drives, steals cars, runs courier jobs and dodges the Rangers, while the AI keeps traffic flowing (or jams it, depending on how you drive).

Made for a **minihackathon sponsored by [Anthropic](https://www.anthropic.com/)**. Look for the sponsor billboards on the biggest rooftops in town.

Built on top of [drl-intersection](https://github.com/RunBerserk/drl-intersection), a single-intersection DRL demo, which is still included here.

![Grand Beaver Auto](assets/screenshot.png)

## Quick start

```bash
git clone git@github.com:RunBerserk/grand-beaver-auto.git
cd grand-beaver-auto
cargo run --release
```

A trained policy ships in `artifacts/policy.mpk`, so the traffic AI works out of the box. To retrain it yourself, run `cargo run --release --bin train` (a few minutes on CPU).

**Linux build dependencies** (window, OpenGL and ALSA audio):

```bash
sudo apt install build-essential pkg-config libx11-dev libxi-dev libgl1-mesa-dev libasound2-dev
```

macOS and Windows need only a recent stable Rust toolchain (edition 2024).

## Controls

Press **F1** in game for the full list.

| Key | Action |
|-----|--------|
| **WASD** / arrows | Drive (car) or walk (on foot) |
| **Space** | Handbrake: drift for cash |
| **Shift** | Sprint on foot |
| **F** / **Enter** | Enter, exit or steal the nearest car |
| **Q** | Green-wave hack: force the next 3 lights ahead to green |
| **E** | EMP pulse: stalls nearby police cruisers |
| **Tab** | AI vision: per-junction queues N/S/E/W and the policy's choice |
| **F1** | Controls screen (freezes the game) |
| **M** / **N** | Music on/off / mute all sound |
| **P** / **Esc** | Pause / quit |

## Gameplay

- **Traffic AI**: all 49 junctions build the same 7-dim observation the policy was trained on (queues, phase, time-in-phase) from cars approaching them, including *you*. They are batched into one Burn forward pass every 50 ms. A yellow phase and the min-green lock sit on top. Without `policy.mpk` it falls back to a max-pressure heuristic.
- **Civilians** follow right-hand lanes, stop on red, brake for whatever is ahead and turn at junctions. Pedestrians walk the sidewalks and dive away from speeding cars.
- **Heat (0–5 stars)**: running reds, carjacking, hitting people or ramming cops raises heat, and more if a cop sees it. Cruisers hunt you across the grid. Break line of sight to cool off. Sit still next to a cop and you get **CUFFED**; lose all your health and you're **FLATLINED**.
- **Money**: courier jobs (yellow marker → pink drop, timed), cash pickups, green-wave combos (cross green lights at speed), near misses and drifts.
- **Sound**: everything is synthesized at startup, with no asset files. That covers a speed-crossfaded engine, police siren with distance falloff, tire squeal, crashes, explosions, horns, UI jingles and a looping synthwave track.
- **Log cars**: Twig, Oak Cruiser, Cab-in, Raft Hauler (three lashed logs), Birch Rocket (with a leaf spoiler) and the Ranger cruiser. Each rolls on stone wheels with a beaver at the wheel. They take damage, smoke, burn and explode. Clearings hold unattended cars.
- **Beavers** waddle along the boardwalks in colored vests, tails wagging, and dive out of the way of speeding logs.
- **Sponsor billboards**: drop an official logo PNG at `assets/sponsor_logo.png` and it replaces the plain "ANTHROPIC" wordmark on the rooftop boards. Logo files are not included; get them from the sponsor and follow its brand guidelines.

Game code lives in `src/game/` (`audio`, `city`, `lights`, `vehicle`, `peds`, `world`, `render`, `hud`, `fx`).

Debug / screenshot hooks (environment variables): `NG_SHOT=out.png NG_SHOT_FRAMES=240 NG_AUTODRIVE=1 NG_HEAT=3 NG_SEED=7 NG_MUTE=1 NG_HELP=1`.

---

# Under the hood: DRL Intersection

The policy comes from a small learning project: **deep reinforcement learning** for a single traffic **intersection** with [Burn](https://burn.dev/). It is a sister project to [drl-balancer](https://github.com/RunBerserk/drl-balancer) (CartPole). An agent controls the **traffic lights**; cars are rule-based.

![Intersection demo in agent mode](assets/demo.png)

## Stack

| Component | Technology |
|-----------|------------|
| Language | Rust (edition 2024) |
| Env | Custom 4-way intersection (τ=0.05, min-green 2 s, right-hand traffic, episode cap 1000 steps) |
| Obs / actions | Queues N/S/E/W + phase one-hot + time-in-phase → `NsGreen` / `EwGreen` |
| ML | [Burn](https://burn.dev/) 0.21 — `ndarray` + `autodiff` backends |
| Policy | MLP `7 → 64 → 2` (REINFORCE) |
| Demo / render | [macroquad](https://github.com/not-fl3/macroquad) 0.4 |
| Lint | `warnings = deny`, `clippy::all = deny` |

Binaries:

| Command | Binary | Role |
|---------|--------|------|
| `cargo run` | `grand-beaver-auto` (default) | the game |
| `cargo run --bin drl-intersection` | `drl-intersection` | single-intersection macroquad demo |
| `cargo run --release --bin train` | `train` | headless training |

## Requirements

- Rust toolchain (edition 2024 / recent stable)
- A display for the game and demo windows; Linux packages as listed in [Quick start](#quick-start)
- Training runs headless on CPU (`ndarray`)

## Run: demo

Without weights, train first (writes `artifacts/policy.mpk`):

```bash
cargo run --release --bin train
```

Then start the demo:

```bash
cargo run --bin drl-intersection
```

If `artifacts/policy.mpk` exists, the demo starts in **agent mode** (greedy argmax). Otherwise it stays manual (console hint: train as above).

| Key | Action |
|-----|--------|
| **P** | Toggle agent ↔ manual (only if a policy is loaded) |
| **1** / **A** | NS green; override while in agent mode |
| **2** / **D** | EW green; override while in agent mode |
| **R** | Reset episode |
| **Esc** | Quit |

Phases respect a **min-green** lock (~2 s). Cars roll up to the stop line on red, then wait. Reward mixes throughput, waiting penalty, and “green the busier axis” shaping. Demo episodes end at 1000 steps; in agent mode auto-reset ~1 s after that. HUD shows mode, phase, queues, and `want:NS/EW`.

## Run: training

```bash
cargo run --release --bin train
```

- Algorithm: **REINFORCE** (Adam, return normalization, grad clip, entropy bonus)
- Horizon: **300** steps/episode (shorter than demo cap for denser credit assignment)
- Early stop when moving-average return ≥ **150** (else max 300 episodes)
- Writes weights to **`artifacts/policy.mpk`** (the shipped policy is committed; other files in `artifacts/` are ignored)
- Logs greedy phase-switch count on eval after training

Typical (release, CPU): solved within a few minutes when pressure shaping works; re-train after reward/env changes.

## Tests

```bash
cargo test
cargo clippy --all-targets
```

## Layout

```
src/
  lib.rs            # crate root
  intersection.rs   # env: lights, cars, step/obs
  policy.rs         # Burn PolicyNet
  train.rs          # REINFORCE loop
  agent.rs          # inference: load policy.mpk
  bin/train.rs      # training entry
  main.rs           # demo entry
  demo.rs           # fixed-timestep demo loop
  input.rs          # keys
  viz.rs            # map + cars + lights (render-only)
  game/             # Grand Beaver Auto game binary (city, lights, traffic, police, HUD, audio)
docs/status/        # Kanban (status.md / done.md / notes.md)
assets/             # README screenshots
artifacts/          # trained policy (policy.mpk is committed)
.github/workflows/  # CI: clippy + tests + release build
```

## Project status

Kanban: [docs/status/status.md](docs/status/status.md)

Demo pipeline complete: env → train → live eval. Versus scripting was evaluated and dropped — [notes.md](docs/status/notes.md).

## License

[MIT](LICENSE)
