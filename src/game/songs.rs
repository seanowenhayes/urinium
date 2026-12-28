//! The music, written as bars for a rock three-piece, and the rules for what to play when.
//!
//! All of it is original. The guitars carry the rhythm; drums only come in as accents when
//! things get dangerous. Everything is in or around E minor.

/// One bar: sixteen steps.
#[derive(Clone, Copy, Debug)]
pub struct Bar {
    /// Rhythm guitar: `x` muted chug, `X` open chord, `-` let it ring, `.` silence.
    pub chugs: &'static str,
    /// Its pitch at each step, in semitones above low E, as one hexadecimal digit.
    pub pitch: &'static str,
    /// Bass: `x` plays the guitar's root an octave down, `-` holds, `.` rests.
    pub bass: &'static str,
    /// `k` kick, `t`/`T` toms, `s` snare, `h`/`H` clock tick.
    pub drums: &'static str,
    /// Lead: step, length in steps, semitones above the E in the middle of the neck, and where
    /// it bends to.
    pub lead: &'static [(u8, u8, i8, i8)],
}

const QUIET: &str = "................";
const EIGHTHS: &str = "x.x.x.x.x.x.x.x.";
const E: &str = "0000000000000000";
const C: &str = "8888888888888888";
const D: &str = "aaaaaaaaaaaaaaaa";
const G: &str = "3333333333333333";
const A: &str = "5555555555555555";
const B: &str = "7777777777777777";

const fn bar(
    chugs: &'static str,
    pitch: &'static str,
    bass: &'static str,
    drums: &'static str,
    lead: &'static [(u8, u8, i8, i8)],
) -> Bar {
    Bar {
        chugs,
        pitch,
        bass,
        drums,
        lead,
    }
}

// --- lead lines --------------------------------------------------------------

type Line = &'static [(u8, u8, i8, i8)];
const HOOK: Line = &[(0, 6, 0, 0), (8, 4, 3, 5), (12, 4, 0, 0)];
const ANSWER: Line = &[(0, 5, 7, 7), (6, 2, 5, 5), (8, 5, 3, 3), (14, 2, 0, 0)];
const LIFT: Line = &[(0, 7, 8, 10), (8, 4, 7, 7), (12, 4, 3, 3)];
const FALL: Line = &[(0, 6, 10, 10), (6, 2, 5, 5), (8, 4, 2, 2), (12, 4, 10, 10)];
const BIG_BEND: Line = &[(0, 14, 0, 12)];
const PICKUP: Line = &[(12, 4, 7, 7)];
const SOLO_1: Line = &[
    (0, 2, 0, 0),
    (2, 1, 3, 3),
    (3, 1, 5, 5),
    (4, 2, 7, 10),
    (6, 1, 5, 5),
    (7, 1, 3, 3),
    (8, 2, 0, 0),
    (10, 1, 3, 3),
    (11, 1, 5, 5),
    (12, 1, 7, 7),
    (13, 1, 10, 10),
    (14, 2, 7, 10),
];
const SOLO_2: Line = &[
    (0, 2, 15, 15),
    (2, 2, 12, 12),
    (4, 4, 10, 12),
    (8, 1, 7, 7),
    (9, 1, 5, 5),
    (10, 2, 3, 3),
    (12, 4, 5, 7),
];
const SOLO_3: Line = &[
    (0, 1, 12, 12),
    (1, 1, 10, 10),
    (2, 1, 7, 7),
    (3, 1, 5, 5),
    (4, 1, 3, 3),
    (5, 1, 0, 0),
    (6, 1, -2, -2),
    (7, 1, 0, 0),
    (8, 2, 3, 3),
    (10, 2, 5, 5),
    (12, 2, 7, 7),
    (14, 2, 10, 10),
];
const SOLO_4: Line = &[
    (0, 6, 12, 15),
    (6, 2, 10, 10),
    (8, 2, 7, 7),
    (10, 2, 12, 12),
    (12, 4, 15, 17),
];
/// Tremolo picking that crawls upwards by semitones.
const CRAWL_1: Line = &[
    (0, 1, 12, 12),
    (1, 1, 12, 12),
    (2, 1, 12, 12),
    (3, 1, 13, 13),
    (4, 1, 12, 12),
    (5, 1, 12, 12),
    (6, 1, 12, 12),
    (7, 1, 13, 13),
    (8, 1, 15, 15),
    (9, 1, 15, 15),
    (10, 1, 15, 15),
    (11, 1, 13, 13),
    (12, 1, 12, 12),
    (13, 1, 13, 13),
    (14, 2, 18, 18),
];
const CRAWL_2: Line = &[
    (0, 1, 18, 18),
    (1, 1, 18, 18),
    (2, 1, 17, 17),
    (3, 1, 17, 17),
    (4, 1, 15, 15),
    (5, 1, 15, 15),
    (6, 1, 13, 13),
    (7, 1, 13, 13),
    (8, 8, 12, 18),
];
const SIREN: Line = &[
    (0, 4, 12, 13),
    (4, 4, 12, 13),
    (8, 4, 12, 13),
    (12, 4, 12, 15),
];
const RUN_E: Line = &[
    (0, 2, 12, 12),
    (2, 2, 15, 15),
    (4, 2, 12, 12),
    (6, 2, 7, 7),
    (8, 2, 15, 15),
    (10, 2, 12, 12),
    (12, 2, 7, 7),
    (14, 2, 12, 12),
];
const RUN_C: Line = &[
    (0, 2, 8, 8),
    (2, 2, 12, 12),
    (4, 2, 15, 15),
    (6, 2, 8, 8),
    (8, 2, 3, 3),
    (10, 2, 0, 0),
    (12, 2, 3, 3),
    (14, 2, 8, 8),
];
const RUN_D: Line = &[
    (0, 2, 10, 10),
    (2, 2, 14, 14),
    (4, 2, 17, 17),
    (6, 2, 10, 10),
    (8, 2, 5, 5),
    (10, 2, 2, 2),
    (12, 2, 5, 5),
    (14, 2, 10, 10),
];

// --- the tunes ---------------------------------------------------------------

/// Which tune to play.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tune {
    Silence,
    Title,
    /// The dreadnought comes into view.
    Approach,
    /// Over the hull. The danger decides how hard the band plays.
    Surface,
    /// Every target is gone: get down there.
    LandNow,
    /// Pulling rods against the clock.
    Reactor,
    Escape,
    /// Out in open space, with the ship gone.
    Triumph,
    GameOver,
    Victory,
}

const TITLE: [Bar; 8] = {
    const T: &str = "X---x-x-X---x-x-";
    const M1: Line = &[(0, 6, 0, 0), (6, 2, 3, 3), (8, 5, 7, 5), (13, 3, 0, 0)];
    const M2: Line = &[(0, 4, 8, 8), (4, 4, 7, 7), (8, 4, 3, 3), (12, 4, 0, 0)];
    const M3: Line = &[(0, 4, 3, 3), (4, 5, 10, 10), (9, 3, 7, 7), (12, 4, 3, 3)];
    const M4: Line = &[(0, 4, 10, 10), (4, 4, 5, 5), (8, 6, 2, 5), (14, 2, 10, 10)];
    [
        bar(T, E, EIGHTHS, "k...............", M1),
        bar(T, C, EIGHTHS, QUIET, M2),
        bar(T, G, EIGHTHS, "k...............", M3),
        bar(T, D, EIGHTHS, "............t.T.", M4),
        bar(T, E, EIGHTHS, "k...............", M1),
        bar(T, C, EIGHTHS, QUIET, M2),
        bar("X-------X-------", D, EIGHTHS, "k...............", M4),
        bar("X-------x.x.xxxx", D, EIGHTHS, "........t.t.TTTT", BIG_BEND),
    ]
};

const APPROACH: [Bar; 2] = [
    bar(
        "X---------------",
        E,
        "x---------------",
        "k.......t.......",
        &[],
    ),
    bar(
        "X-------X-------",
        "1111111166666666",
        "x-------x-------",
        "t...t...t.t.tttt",
        &[],
    ),
];

/// Over the hull with nothing much happening: just a pulse and space to breathe.
const CALM: [Bar; 4] = [
    bar("x.....x.x.......", E, EIGHTHS, QUIET, &[]),
    bar("x.....x.x...x...", E, EIGHTHS, QUIET, &[]),
    bar("x.....x.x.......", C, EIGHTHS, QUIET, &[(8, 7, 3, 3)]),
    bar("x...x.x.x...x.xx", D, EIGHTHS, QUIET, &[(0, 7, 2, 2)]),
];

/// Business as usual: the main riff, then a break and a solo if it lasts.
const STEADY: [Bar; 18] = {
    const R1: &str = "X-xxx.x.X-xxx.x.";
    const R2: &str = "x.xx..x.X-xx..x.";
    const R3: &str = "X-x.x.x.X-x.x.x.";
    const R4: &str = "X-xx..x.X-.x..x.";
    [
        bar(R1, E, EIGHTHS, QUIET, HOOK),
        bar(R2, E, EIGHTHS, QUIET, ANSWER),
        bar(R3, C, EIGHTHS, "k.......k.......", LIFT),
        bar(R4, D, EIGHTHS, "k.......k.......", FALL),
        bar(R1, E, EIGHTHS, QUIET, HOOK),
        bar(R2, E, EIGHTHS, QUIET, ANSWER),
        bar(R3, C, EIGHTHS, "k.......k.......", LIFT),
        bar(R4, D, EIGHTHS, "k.......k.......", FALL),
        bar(
            "X-------X-------",
            E,
            "x-------x-------",
            "k...............",
            BIG_BEND,
        ),
        bar("x...x...x.x.xxxx", E, EIGHTHS, "........t.t.TTTT", PICKUP),
        bar("X-------X-------", E, EIGHTHS, "k.......k.......", SOLO_1),
        bar("X---X---X---X---", C, EIGHTHS, "k.......k.......", SOLO_2),
        bar("X-------X-------", D, EIGHTHS, "k.......k.......", SOLO_3),
        bar("X---X---X---X---", E, EIGHTHS, "k.......k...t.T.", SOLO_4),
        bar(R3, C, EIGHTHS, "k.......k.......", LIFT),
        bar(R4, D, EIGHTHS, "k.......k.......", FALL),
        bar(R3, C, EIGHTHS, "k.......k.......", LIFT),
        bar(R4, D, EIGHTHS, "k.......k.......", FALL),
    ]
};

/// Trouble: the same riff, but it will not sit still.
const HOT: [Bar; 4] = [
    bar(
        "X-xxxxx.X-xxxxx.",
        "0000001100000033",
        "xxxxxxxxxxxxxxxx",
        "k.....k.t.....k.",
        HOOK,
    ),
    bar(
        "X-xxxxx.X-xxX-X-",
        "0000001100006655",
        "xxxxxxxxxxxxxxxx",
        "k.....k.t...t.T.",
        ANSWER,
    ),
    bar(
        "X-xxxxx.X-xxxxx.",
        "8888889988888877",
        "xxxxxxxxxxxxxxxx",
        "k.....k.t.....k.",
        LIFT,
    ),
    bar(
        "X-xxX-xxX-X-xxxx",
        "aaaaaaaa9988bbbb",
        "xxxxxxxxxxxxxxxx",
        "k...k...t.t.TTTT",
        FALL,
    ),
];

/// Nearly dead: a gallop on one string, grinding against the note next door.
const FRANTIC: [Bar; 4] = [
    bar(
        "x.xxx.xxx.xxX-X-",
        "0000000000001111",
        "x.xxx.xxx.xxx.x.",
        "k..kk..kk..kt.t.",
        CRAWL_1,
    ),
    bar(
        "x.xxx.xxx.xxX-X-",
        "0000000000006666",
        "x.xxx.xxx.xxx.x.",
        "k..kk..kk..kt.T.",
        CRAWL_2,
    ),
    bar(
        "x.xxx.xxx.xxX-X-",
        "1111111111110000",
        "x.xxx.xxx.xxx.x.",
        "k..kk..kk..kt.t.",
        CRAWL_1,
    ),
    bar(
        "X-xxX-xxX-xxxxxx",
        "3333555566667777",
        "xxxxxxxxxxxxxxxx",
        "k.t.k.t.k.t.TTTT",
        CRAWL_2,
    ),
];

/// The deck is clear and the way is open: one held chord, an alarm, and everybody waiting.
const LAND_FAR: [Bar; 4] = [
    bar("X-------x...x...", E, "x...x...x...x...", QUIET, SIREN),
    bar(
        "X-------x...x...",
        "1111111111111111",
        "x...x...x...x...",
        QUIET,
        &[],
    ),
    bar("X-------x...x...", E, "x...x...x...x...", QUIET, SIREN),
    bar(
        "X-------x...x.xx",
        "1111111111116666",
        "x...x...x...x.x.",
        "............t.t.",
        &[],
    ),
];

/// Coming up to the runway.
const LAND_NEAR: [Bar; 4] = [
    bar("x.x.x.x.x.x.x.x.", E, EIGHTHS, "k.......k.......", SIREN),
    bar(
        "x.x.x.x.x.x.x.x.",
        "1111111111111111",
        EIGHTHS,
        "k.......k.......",
        &[],
    ),
    bar("x.x.x.x.x.x.x.x.", G, EIGHTHS, "k.......k.......", SIREN),
    bar(
        "x.x.x.x.x.xxxxxx",
        "5555555566666666",
        EIGHTHS,
        "k.......k...t.t.",
        SIREN,
    ),
];

const LAND_NOW: [Bar; 4] = [
    bar(
        "X-xxX-xxX-xxX-xx",
        E,
        "xxxxxxxxxxxxxxxx",
        "k...t...k...t...",
        SIREN,
    ),
    bar(
        "X-xxX-xxX-xxX-xx",
        "1111111111111111",
        "xxxxxxxxxxxxxxxx",
        "k...t...k...t...",
        SIREN,
    ),
    bar(
        "X-xxX-xxX-xxX-xx",
        G,
        "xxxxxxxxxxxxxxxx",
        "k...t...k...t...",
        SIREN,
    ),
    bar(
        "X-xxX-xxX-xxxxxx",
        "5555555566666666",
        "xxxxxxxxxxxxxxxx",
        "k...t...k.t.tTTT",
        SIREN,
    ),
];

/// The clock never stops ticking. Three and three and two, and always up a step.
const REACTOR: [Bar; 6] = [
    bar(
        "x..x..x.x..x..x.",
        E,
        "x..x..x.x..x..x.",
        "h.h.h.h.h.h.h.h.",
        &[],
    ),
    bar(
        "x..x..x.X-------",
        "0000000066666666",
        "x..x..x.x-------",
        "h.h.h.h.h.h.h.h.",
        &[],
    ),
    bar(
        "x..x..x.x..x..x.",
        "1111111111111111",
        "x..x..x.x..x..x.",
        "k.h.h.h.k.h.h.h.",
        &[(0, 8, 0, 1)],
    ),
    bar(
        "x..x..x.X--X--X-",
        "1111111177777777",
        "x..x..x.x..x..x.",
        "k.h.h.h.k.h.t.t.",
        &[(0, 8, 1, 7)],
    ),
    bar(
        "xx.xx.xxxx.xx.xx",
        "2222222222222222",
        "xxxxxxxxxxxxxxxx",
        "k.hhk.hhk.hhk.hh",
        CRAWL_1,
    ),
    bar(
        "xx.xx.xxX-X-X-X-",
        "3333333366667788",
        "xxxxxxxxxxxxxxxx",
        "k.hhk.hht.t.TTTT",
        CRAWL_2,
    ),
];

/// Off the runway: low, muted and running.
const ESCAPE_START: [Bar; 4] = {
    const R: &str = "x.xxx.xxx.xxx.xx";
    [
        bar(R, E, EIGHTHS, "k.......k.......", &[]),
        bar(R, C, EIGHTHS, "k.......k.......", &[]),
        bar(R, D, EIGHTHS, "k.......k.......", &[]),
        bar(
            R,
            "7777777788889999",
            EIGHTHS,
            "k...k...k.t.t.tt",
            &[(0, 16, 0, 12)],
        ),
    ]
};

/// Open space in sight: every bar a step higher than the last.
const ESCAPE_END: [Bar; 4] = {
    const R: &str = "X-xxX-xxX-xxX-xx";
    const S: &str = "k.t.k.t.k.t.k.t.";
    const X: &str = "xxxxxxxxxxxxxxxx";
    [
        bar(R, "8888888888888888", X, S, CRAWL_1),
        bar(R, "9999999999999999", X, S, CRAWL_2),
        bar(R, D, X, S, CRAWL_1),
        bar(
            "X-X-X-X-XXXXXXXX",
            "bbbbbbbbbbbbbbbb",
            X,
            "k.t.k.t.tttsTTTT",
            CRAWL_2,
        ),
    ]
};

const ESCAPE: [Bar; 8] = {
    const R: &str = "X-xxxxxxX-xxxxxx";
    const S: &str = "k...t...k...t...";
    [
        bar(R, E, EIGHTHS, S, RUN_E),
        bar(R, C, EIGHTHS, S, RUN_C),
        bar(R, D, EIGHTHS, S, RUN_D),
        bar(R, E, EIGHTHS, S, RUN_E),
        bar(R, C, EIGHTHS, S, RUN_C),
        bar(R, D, EIGHTHS, S, RUN_D),
        bar(
            "X-xxX-xxX-xxX-xx",
            "aaaaaaaabbbbbbbb",
            EIGHTHS,
            "k.t.k.t.k.t.k.t.",
            RUN_D,
        ),
        bar(
            "X-X-X-X-xxxxxxxx",
            "bbbbbbbbbbbbbbbb",
            EIGHTHS,
            "k.t.k.t.tttsTTTT",
            CRAWL_2,
        ),
    ]
};

const TRIUMPH: [Bar; 4] = {
    const L1: Line = &[(0, 4, 4, 4), (4, 4, 7, 7), (8, 8, 12, 12)];
    const L2: Line = &[(0, 4, 9, 9), (4, 4, 13, 13), (8, 8, 16, 16)];
    const L3: Line = &[(0, 6, 14, 16), (8, 8, 19, 19)];
    [
        bar(
            "X-------X---X---",
            E,
            "x-------x---x---",
            "k.......k...t...",
            L1,
        ),
        bar(
            "X-------X---X---",
            A,
            "x-------x---x---",
            "k.......k...t...",
            L2,
        ),
        bar(
            "X-------X-------",
            B,
            "x-------x-------",
            "k.......k...tTTs",
            L3,
        ),
        bar(
            "X---------------",
            E,
            "x---------------",
            "k...............",
            &[(0, 14, 16, 16)],
        ),
    ]
};

const GAME_OVER: [Bar; 4] = [
    bar(
        "X-------X-------",
        E,
        "x-------x-------",
        QUIET,
        &[(0, 6, 0, 0), (6, 9, 3, 2)],
    ),
    bar(
        "X-------X-------",
        C,
        "x-------x-------",
        QUIET,
        &[(0, 6, 0, 0), (6, 9, -2, -2)],
    ),
    bar(
        "X-------X-------",
        B,
        "x-------x-------",
        QUIET,
        &[(0, 6, -2, -2), (6, 9, -5, -5)],
    ),
    bar(
        "X---------------",
        E,
        "x---------------",
        "k...............",
        &[(0, 6, -7, -7), (6, 10, -11, -12)],
    ),
];

/// How things stand in the game, which decides what is played and how.
#[derive(Clone, Copy, Debug)]
pub struct Mood {
    pub tune: Tune,
    /// From 0, all quiet, to 1, about to die.
    pub tension: f32,
    /// How far a countdown or a chase has run, from 0 to 1.
    pub clock: f32,
    /// How loud the heartbeat of a last life is.
    pub heart: f32,
    /// How fast the Manta's engines are running.
    pub throttle: f32,
    /// How close the ship's destruction is, as a rumble.
    pub rumble: f32,
}

impl Default for Mood {
    fn default() -> Self {
        Self {
            tune: Tune::Silence,
            tension: 0.0,
            clock: 0.0,
            heart: 0.0,
            throttle: 0.0,
            rumble: 0.0,
        }
    }
}

/// What to play for bar number `n` since the tune, or its current [`gear`], started.
pub fn next_bar(mood: &Mood, gear: usize, n: usize) -> Option<&'static Bar> {
    let bars: &'static [Bar] = match mood.tune {
        Tune::Silence => return None,
        Tune::Title => &TITLE,
        Tune::Approach => &APPROACH,
        Tune::Surface => [&CALM[..], &STEADY[..], &HOT[..], &FRANTIC[..]][gear],
        Tune::LandNow => [&LAND_FAR, &LAND_NEAR, &LAND_NOW][gear.min(2)],
        // The reactor's bars follow its clock, not their own order.
        Tune::Reactor => {
            let i = (mood.clock * REACTOR.len() as f32) as usize;
            return REACTOR.get(i.min(REACTOR.len() - 1));
        }
        Tune::Escape => [&ESCAPE_START[..], &ESCAPE[..], &ESCAPE_END[..]][gear.min(2)],
        Tune::Triumph => return TRIUMPH.get(n),
        Tune::GameOver => return GAME_OVER.get(n),
        Tune::Victory => &TRIUMPH,
    };
    bars.get(n % bars.len())
}

/// How hard the band plays: from 0 to 3 over the hull, to 2 on the way to somewhere.
pub fn gear(mood: &Mood) -> usize {
    match mood.tune {
        Tune::Surface => {}
        Tune::LandNow => return usize::from(mood.clock > 0.4) + usize::from(mood.clock > 0.74),
        // Being nearly caught counts as much as being nearly out.
        Tune::Escape => {
            let k = mood.clock.max(mood.tension - 0.1);
            return usize::from(k > 0.24) + usize::from(k > 0.72);
        }
        _ => return 0,
    }
    match mood.tension {
        t if t < 0.22 => 0,
        t if t < 0.50 => 1,
        t if t < 0.78 => 2,
        _ => 3,
    }
}

pub fn tempo(mood: &Mood) -> f32 {
    match mood.tune {
        Tune::Silence | Tune::Title => 92.0,
        Tune::Approach => 120.0,
        Tune::Surface => 104.0 + 14.0 * mood.tension,
        Tune::LandNow => 122.0 + 16.0 * mood.clock,
        Tune::Reactor => 96.0 + 72.0 * mood.clock * mood.clock.sqrt(),
        Tune::Escape => 148.0 + 22.0 * mood.clock + 8.0 * mood.tension,
        Tune::Triumph => 112.0,
        Tune::GameOver => 72.0,
        Tune::Victory => 126.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bar_has_sixteen_playable_steps() {
        let groups: [&[Bar]; 15] = [
            &TITLE,
            &APPROACH,
            &CALM,
            &STEADY,
            &HOT,
            &FRANTIC,
            &LAND_NOW,
            &REACTOR,
            &ESCAPE,
            &TRIUMPH,
            &GAME_OVER,
            &LAND_FAR,
            &LAND_NEAR,
            &ESCAPE_START,
            &ESCAPE_END,
        ];
        for b in groups.into_iter().flatten() {
            for s in [b.chugs, b.pitch, b.bass, b.drums] {
                assert_eq!(s.len(), 16, "{b:?}");
            }
            assert!(b.pitch.chars().all(|c| c.is_ascii_hexdigit()), "{b:?}");
            let mut end = 0;
            for &(step, len, ..) in b.lead {
                assert!(
                    step >= end && step + len <= 16,
                    "lead notes overlap in {b:?}"
                );
                end = step + len;
            }
        }
    }
}
