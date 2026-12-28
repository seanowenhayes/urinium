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
- When the surface is clear, land on the runway and pull fuel rods against the clock.
- Then race back the length of the ship while it burns up right behind you.
- There are fifteen dreadnoughts, each with a layout and colours of its own, and each a little
  harder than the last.

## How it works

- **No asset files.** Ships and fittings are solid shapes described in code. They are rendered
  while the game loads, with the direction each pixel faces, so they stay lit from the same side
  however they turn. The hulls are painted as height maps, with real shadows.
- **Music that follows the danger.** A small synth plays guitars, bass, strings and drums. The
  band plays harder as enemies close in, lives run out or a countdown nears its end, and stops
  dead when a ship blows up.
- **Fixed 60 Hz simulation**, separate from the display rate, so the game plays the same on any
  screen. Key presses are kept until a simulation step uses them.
- **One codebase for desktop and web.** The synth plays through CPAL on desktop and Web Audio
  in the browser. The web build is a plain WebAssembly file of under 1 MB (about 300 KB
  compressed), with no `wasm-bindgen`. Web workers paint the ships, so the game does not stutter.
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
| `O` | Jump to the escape |
| `J` | Jump to the next dreadnought |
| `V` | Jump to the victory screen |

## Controls

| Key | Action |
|---|---|
| `↑` / `↓` | Move across the hull |
| `←` / `→` | Throttle — the hull scrolls under you |
| Hold `←`/`→` against travel | Backward roll (reverses + brief invulnerability) |
| `Space` | Fire |
| Hold `Shift` | 90° roll — go edge-on to fit through narrow slits (altitude holds while rolled) |
| `Space` + `↑`/`↓` | Also rolls edge-on, just before a slit |
| `P` / `M` | Pause / sound on or off |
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
    scroll.rs          the game: rules, enemies, the flow from ship to ship
    scene.rs           draws the game and its screens
    levels.rs          layouts of the fifteen dreadnoughts
    theme.rs           their names and colours
    hull.rs            paints the hulls
    models.rs          the ships and bathroom fittings, as solid shapes
    sdf.rs             renders those shapes to sprites
    gfx.rs             textures, shaders and drawing calls
    particles.rs       fire, smoke, sparks and debris
    font.rs            the lettering
    audio.rs           sound effects and the mix
    songs.rs           the music, and how it follows the game
    synth.rs           the instruments
    audio_output.rs    CPAL playback (desktop only)
    rng.rs             small wasm-safe RNG (replaces the rand crate)
examples/
  capture.rs           plays a scripted scene; saves its frames and sound
  contact_sheet.rs     all the sprites on one sheet
  hull_sheet.rs        whole dreadnoughts
  listen.rs            a tune at a chosen level of danger, as a WAV file
web/
  index.html           page shell, loader and sound
  worker.js            paints artwork in the background
  mq_js_bundle.js      vendored macroquad/miniquad web loader
build_web.sh           web build script
```

Run the tests with `cargo test`. Every push to `main` is tested and published to GitHub Pages.

## Credits and licence

A fan project, not affiliated with or endorsed by the makers of *Uridium*. It uses none of the
original's code, graphics or music.

The code is [MIT](LICENSE) licensed. `web/mq_js_bundle.js` comes from
[macroquad](https://github.com/not-fl3/macroquad) (MIT or Apache-2.0).
