# Urinium

A toilet-themed remake of **Uridium** (Andrew Braybrook / Hewson, C64, 1986) —
built with [macroquad](https://macroquad.rs) in Rust. Runs natively and in the
browser (WASM).

> "Urinium" is a urine/toilet pun on *Uridium*. The mechanics aim to be faithful
> to the original; the flavour is entirely bathroom.

## Status

The gameplay core is being rebuilt to match the original's structure.

**Done — Phase 1: scrolling gameplay core**
- Horizontally scrolling dreadnought hull with a following camera.
- Authentic controls (see below): altitude + throttle, backward roll, 90° roll.
- Walls, collisions, lives, crash knockback, game over/reset, ready state.
- Destroyable toilet-themed surface fittings with health and scoring.
- Drone ports and a landing runway (visual scaffolding).
- SID-style synth engine (`src/game/audio.rs`), ready to wire in.

**Done — Phase 2: combat layer**
- Fighter waves, elite hunters and parked fighters that shoot back
- Indestructible homing drones released by defence ports
- Score, extra Manta every 10,000 points, explosion bursts and screen shake
- SID-style synth streamed through CPAL on desktop and Web Audio in the browser

**Done — Phase 3: the landing sequence**
- Destroy all surface targets to trigger **"LAND NOW!"**, then touch down on the runway
- Interior **fuel-element chamber**: pull fuel rods by timing the fire button against a countdown
- **Escape** overflight as the dreadnought self-destructs
- Fifteen themed dreadnoughts with level progression and a victory screen

**Next**
- Phase 4: longer, more varied level layouts and difficulty tuning.

### Debug keys

Enable with `F1`, then:

| Key | Action |
|---|---|
| `T` | Mark all surface targets destroyed (triggers "LAND NOW!") |
| `L` | Teleport onto the landing runway |
| `N` | Teleport just before the narrow slit |
| `K` | Clear enemies and drones |
| `I` | Jump to the interior mini-game |
| `O` | Jump to the escape overflight |
| `V` | Jump to the victory screen |

## Controls

| Key | Action |
|---|---|
| `↑` / `↓` | Altitude (move up/down over the hull) |
| `←` / `→` | Throttle — the hull scrolls under you |
| Hold `←`/`→` against travel | Backward roll (reverses + brief invulnerability) |
| `Space` | Fire |
| Hold `Shift` | 90° roll — go edge-on to fit through narrow slits (altitude holds while rolled) |
| `Space` + `↑`/`↓` | Alternative edge-on roll trigger |
| `F1` | Toggle debug readout |

## Build & run

**Desktop**
```sh
cargo run
```

**Web**
```sh
./build_web.sh                 # builds wasm into ./web
cd web && python3 -m http.server 8123
# open http://localhost:8123
```

`build_web.sh` produces a raw `wasm32-unknown-unknown` binary loaded by
macroquad's `mq_js_bundle.js` — no `wasm-bindgen` step is involved, so the web
build has no `wasm-bindgen`/`getrandom` imports.

## Layout

```
src/
  main.rs              desktop + web entry point (macroquad)
  game/
    mod.rs             module wiring
    scroll.rs          scrolling gameplay (world, Manta, HUD)
    theme.rs           the fifteen dreadnought colour schemes
    rng.rs             small wasm-safe RNG (replaces the rand crate)
    audio.rs           SID-style synth, music and SFX
    audio_output.rs    CPAL playback (desktop only)
web/
  index.html           page shell + loader
  mq_js_bundle.js      vendored macroquad/miniquad web loader
build_web.sh           web build script
```
