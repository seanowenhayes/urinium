//! Plays one scene with nobody watching and writes what it sounds like to a WAV file.
//!
//! `cargo run --example listen -- <out.wav> <tune> <seconds> <tension from> <to> <clock from> <to>`

use urinium::game::audio::{AudioEngine, SAMPLE_RATE};
use urinium::game::songs::{Mood, Tune};

#[path = "wav/mod.rs"]
mod wav;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let num = |i: usize| args.get(i).map_or(0.0, |a| a.parse::<f32>().unwrap());
    let tune = match args[2].as_str() {
        "title" => Tune::Title,
        "approach" => Tune::Approach,
        "surface" => Tune::Surface,
        "land" => Tune::LandNow,
        "reactor" => Tune::Reactor,
        "escape" => Tune::Escape,
        "triumph" => Tune::Triumph,
        "gameover" => Tune::GameOver,
        "victory" => Tune::Victory,
        other => panic!("no tune called {other}"),
    };
    let seconds = num(3);
    let mut engine = AudioEngine::new();
    let block = SAMPLE_RATE as usize / 60;
    let blocks = (seconds * 60.0) as usize;
    let mut out = Vec::new();
    for i in 0..blocks {
        let k = i as f32 / blocks as f32;
        engine.set_mood(Mood {
            tune,
            tension: num(4) + (num(5) - num(4)) * k,
            clock: num(6) + (num(7) - num(6)) * k,
            ..Default::default()
        });
        let mut buffer = vec![0.0; block * 2];
        engine.render(&mut buffer);
        out.extend(buffer);
    }
    wav::write(&args[1], &out);
}
