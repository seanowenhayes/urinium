//! Plays a scripted scene and saves frames of it, and its sound, to look at closely.
//!
//! `cargo run --example capture -- <dir> <scene> <ship> <from> <count> <every>`
//!
//! Times are in 1/60 s. `scene` is title, approach, surface, slit, crash, landing, reactor,
//! escape, triumph, gameover or victory.

use macroquad::prelude::*;
use urinium::game::audio::SAMPLE_RATE;
use urinium::game::gfx::Gfx;
use urinium::game::scroll::{Input, Mode, ScrollGame};

#[path = "wav/mod.rs"]
mod wav;

fn window_conf() -> Conf {
    let arg = |i: usize, or: i32| {
        std::env::args()
            .nth(i)
            .and_then(|a| a.parse().ok())
            .unwrap_or(or)
    };
    let width = arg(7, 1280);
    Conf {
        window_title: "capture".to_string(),
        window_width: width,
        window_height: width * 5 / 8,
        ..Default::default()
    }
}

/// Fly along shooting at whatever is next.
fn hunt(game: &ScrollGame, input: &mut Input, tick: usize) {
    let (x, y) = game.position();
    let aim = game.target_after(x + 14.0).map_or(100.0, |t| t.1);
    let off = aim - y;
    (input.up, input.down) = (off < -2.5, off > 2.5);
    input.fire = off.abs() < 9.0 && tick % 24 < 15;
    input.roll = false;
}

#[macroquad::main(window_conf)]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let num = |i: usize| args[i].parse::<usize>().unwrap();
    let (dir, scene) = (args[1].clone(), args[2].as_str());
    let (ship, from, count, every) = (num(3), num(4), num(5), num(6));
    std::fs::create_dir_all(&dir).unwrap();

    let mut gfx = Gfx::new();
    let mut game = ScrollGame::silent();
    let setup = |game: &mut ScrollGame| match scene {
        "title" => game.jump(ship, Mode::Title),
        "approach" => game.jump(ship, Mode::Approach),
        "surface" => game.jump(ship, Mode::Surface),
        "slit" => {
            game.jump(ship, Mode::Surface);
            let (x, y) = game.plan().narrow[0];
            game.place(x - 150.0, y + 3.0);
        }
        "landing" => {
            game.jump(ship, Mode::Surface);
            game.clear_hull();
            let r = game.plan().runway;
            game.place(r.0 - 260.0, 100.0);
        }
        "reactor" => game.jump(ship, Mode::Interior),
        "escape" => game.jump(ship, Mode::Escape),
        "triumph" => {
            game.jump(ship, Mode::Escape);
            let x = game.plan().stern() + 330.0;
            game.place(x, 100.0);
        }
        "crash" => {
            game.jump(ship, Mode::Surface);
            let w = game.plan().walls[0];
            game.place(w.0 - 60.0, w.1 + w.3 * 0.5);
        }
        "gameover" => game.jump(ship, Mode::Surface),
        "victory" => game.jump(ship, Mode::Victory),
        other => panic!("no scene called {other}"),
    };
    setup(&mut game);
    let (mut tick, mut slowest) = (0, 0.0f32);
    let mut sound = Vec::new();
    loop {
        let drew = game.scripted(&mut gfx, tick as f64 / 60.0, |g, input| match scene {
            "surface" | "gameover" => hunt(g, input, tick),
            "slit" => input.roll = tick > 30,
            "reactor" => {
                if let Some((a, b)) = g.reactor_marks() {
                    if (a - b).abs() < 0.02 {
                        input.pressed.insert(KeyCode::Space);
                    }
                }
            }
            "escape" | "triumph" => input.left = true,
            _ => {}
        });
        if !drew {
            // Still making pictures: hold the clock.
            next_frame().await;
            continue;
        }
        if tick == 0 {
            setup(&mut game);
        }
        if tick >= from && (tick - from) % every == 0 {
            let i = (tick - from) / every;
            if i >= count {
                break;
            }
            get_screen_data().export_png(&format!("{dir}/{scene}{ship:02}_{i:03}.png"));
        }
        let mut heard = vec![0.0; SAMPLE_RATE as usize / 60 * 2];
        game.listen(&mut heard);
        sound.extend(heard);
        tick += 1;
        if tick > 5 {
            slowest = slowest.max(get_frame_time());
        }
        next_frame().await;
    }
    wav::write(&format!("{dir}/{scene}{ship:02}.wav"), &sound);
    println!(
        "{scene}: done, mode {:?}, slowest frame {:.1} ms",
        game.mode(),
        slowest * 1000.0
    );
}
