# Urinium

A toilet-themed remake of **Uridium** (Andrew Braybrook / Hewson, C64, 1986) —
built with [macroquad](https://macroquad.rs) in Rust. Runs natively and in the
browser (WASM).

> "Urinium" is a urine/toilet pun on *Uridium*. The mechanics aim to be faithful
> to the original; the flavour is entirely bathroom.

**[Play it in your browser](https://seanowenhayes.github.io/urinium/)** (needs a keyboard)

![Flying over the first dreadnought, the Porcelain Throne](docs/gameplay.png)

## The game

- Fly over a long dreadnought, dodge its walls and destroy every fitting on the surface.
- Fighters attack in waves, elite hunters follow you, and defence ports release homing drones
  you can only outfly.
- Roll edge-on to slip through narrow slits.
- When the surface is clear, land on the runway, pull fuel rods against the clock and escape
  before it blows up.
- There are fifteen dreadnoughts. For now they share one layout and differ in colours and
  name; more layouts are the next step.

## How it works

- **No asset files.** Everything is drawn from shapes, and all music and sound effects come
  from a small synth in `src/game/audio.rs`, modelled on the C64's SID chip.
- **Fixed 60 Hz simulation**, separate from the display rate, so the game plays the same on any
  screen. Key presses are kept until a simulation step uses them.
- **One codebase for desktop and web.** The synth plays through CPAL on desktop and Web Audio
  in the browser. The web build is a plain WebAssembly file of under 500 KB, with no
  `wasm-bindgen`.
- **Tests run the game without a window**, from launch through landing to the next level.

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

**Desktop** (on Linux, install `libasound2-dev` first)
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
    art.rs             ships, targets and scenery, drawn from shapes
    theme.rs           the fifteen dreadnought colour schemes
    rng.rs             small wasm-safe RNG (replaces the rand crate)
    audio.rs           SID-style synth, music and SFX
    audio_output.rs    CPAL playback (desktop only)
web/
  index.html           page shell + loader
  mq_js_bundle.js      vendored macroquad/miniquad web loader
build_web.sh           web build script
```

Run the tests with `cargo test`. Every push to `main` is tested and published to GitHub Pages.

## Credits and licence

A fan project, not affiliated with or endorsed by the makers of *Uridium*. It uses none of the
original's code, graphics or music.

The code is [MIT](LICENSE) licensed. `web/mq_js_bundle.js` comes from
[macroquad](https://github.com/not-fl3/macroquad) (MIT or Apache-2.0).
