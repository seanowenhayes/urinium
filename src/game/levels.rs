//! The fifteen dreadnoughts: where the hull, walls, targets and fittings of each one are.
//!
//! A ship is written as a short string, one letter per piece, from stern to bow. `|` ends one
//! section of hull and starts the next, joined by a gantry over open space. The last section,
//! with the runway, is added to every ship.

use super::rng::{Rng, RngState};
use super::theme::{self, Theme};
use macroquad::prelude::Vec2;

/// Top/bottom of the band the Manta can fly in, which the widest hull sections fill.
pub const HULL_TOP: f32 = 26.0;
pub const HULL_BOTTOM: f32 = 174.0;
const MID: f32 = (HULL_TOP + HULL_BOTTOM) * 0.5;

/// Open space in front of the stern, where the Manta comes in.
const LEAD_IN: f32 = 150.0;
const LEAD_OUT: f32 = 190.0;

pub type Rect2 = (f32, f32, f32, f32);

/// The pieces of each ship. Lower case is scenery and targets; capitals are walls:
/// `t` panels, `b` a bowl of water, `k` a giant tap, `v` machinery, `l` launch lanes, `d` drains,
/// `o` an opening in the hull, `G` a gate, `P` a pillar, `S` a slit that needs an edge-on roll,
/// `C` a corridor, `Z` two staggered gates, `F` a row of posts.
const LAYOUTS: [&str; theme::THEMES.len()] = [
    "tb|lePk|dGv|nS|bu",
    "vk|oFn|bG|ldP|tSe",
    "tu|do|kCb|vn|lFt",
    "be|tZk|vnd|lSo|Pu",
    "lF|bPu|tCv|knG|eb",
    "enSk|dl|bZ|vPu|Go",
    "o|bFv|tnCl|dSe|Gb",
    "kPu|tZd|n|lSv|bCe",
    "dG|bSn|vF|tZl|ekP",
    "eCd|oSu|kZ|lFG|nv",
    "bZ|vSe|dPl|nC|kGo",
    "lG|kZu|nS|dCe|vFP",
    "dnS|tZv|bPu|lCk|eS",
    "ZbF|dSn|vCe|tZl|kSu",
    "GeS|dZb|nFC|lSu|kZd",
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TargetKind {
    ToiletBrush,
    Plunger,
    AirFreshener,
    ToiletPaper,
    RubberDuck,
    ScrubberBot,
}

const KINDS: [TargetKind; 6] = [
    TargetKind::ToiletPaper,
    TargetKind::RubberDuck,
    TargetKind::Plunger,
    TargetKind::AirFreshener,
    TargetKind::ToiletBrush,
    TargetKind::ScrubberBot,
];

/// A stretch of hull with its corners cut off.
#[derive(Clone, Copy, Debug)]
pub struct Section {
    pub x0: f32,
    pub x1: f32,
    pub half: f32,
    pub stern_cut: f32,
    pub bow_cut: f32,
}

/// Fittings that are part of the hull. None of them gets in the Manta's way.
#[derive(Clone, Copy, Debug)]
pub enum Decor {
    /// A raised plate.
    Panel(Rect2),
    /// A sunken grille.
    Vent(Rect2),
    /// A ribbed towel radiator.
    Radiator(Rect2),
    /// A pipe from one point to another, along one axis.
    Pipe {
        from: (f32, f32),
        to: (f32, f32),
        r: f32,
        copper: bool,
    },
    /// A round fitting where pipes meet.
    Joint {
        x: f32,
        y: f32,
        r: f32,
        copper: bool,
    },
    Dome {
        x: f32,
        y: f32,
        r: f32,
    },
    /// A basin of water with a seat round it.
    Bowl {
        x: f32,
        y: f32,
        rx: f32,
        ry: f32,
    },
    /// A square sunken bath.
    Bath(Rect2),
    /// A four-spoked tap handle.
    Tap {
        x: f32,
        y: f32,
        r: f32,
    },
    /// A painted lane with arrows towards the bow.
    Lane {
        x0: f32,
        x1: f32,
        y: f32,
    },
    /// An area of small mosaic tiles.
    Mosaic(Rect2),
    /// A round pad, for a fighter to park on.
    Pad {
        x: f32,
        y: f32,
    },
    Hatch {
        x: f32,
        y: f32,
        r: f32,
    },
}

/// Water that moves: its middle, half its size, and whether it is oval.
#[derive(Clone, Copy, Debug)]
pub struct Pool {
    pub x: f32,
    pub y: f32,
    pub rx: f32,
    pub ry: f32,
    pub oval: bool,
}

pub struct Layout {
    pub theme: Theme,
    pub index: usize,
    pub length: f32,
    pub sections: Vec<Section>,
    pub holes: Vec<Rect2>,
    /// Bites out of the edge: x0, x1 and y of the inner side, and whether it is the top edge.
    pub notches: Vec<(f32, f32, f32, bool)>,
    /// Bridges between sections: x0, x1, y, half height.
    pub gantries: Vec<(f32, f32, f32, f32)>,
    pub decor: Vec<Decor>,
    pub pools: Vec<Pool>,
    pub walls: Vec<Rect2>,
    pub targets: Vec<(TargetKind, f32, f32)>,
    pub ports: Vec<(f32, f32)>,
    pub parked: Vec<(f32, f32)>,
    /// Gaps `(x, centre_y)` that need an edge-on roll.
    pub narrow: Vec<(f32, f32)>,
    pub runway: Rect2,
}

struct Builder {
    l: Layout,
    x: f32,
    section_start: f32,
    stern_cut: f32,
    rng: RngState,
    next_kind: usize,
    /// Set when the section ends in two arms.
    fork: bool,
    /// 0 on the first ship, 1 on the last.
    hard: f32,
}

impl Builder {
    fn target(&mut self, x: f32, y: f32) {
        let kind = KINDS[self.next_kind % KINDS.len()];
        self.next_kind += 1;
        self.l.targets.push((kind, x, y));
    }

    fn park(&mut self, x: f32, y: f32) {
        self.l.decor.push(Decor::Pad { x, y });
        self.l.parked.push((x, y));
    }

    fn range(&mut self, a: f32, b: f32) -> f32 {
        self.rng.gen_range(a..b)
    }

    fn flip(&mut self) -> f32 {
        if self.rng.gen_range(0.0f32..1.0) < 0.5 {
            -1.0
        } else {
            1.0
        }
    }

    /// A wall across the hull with a gap in it.
    fn gate(&mut self, x: f32, w: f32, middle: f32, gap: f32) {
        let (a, b) = (middle - gap * 0.5, middle + gap * 0.5);
        if a > HULL_TOP {
            self.l.walls.push((x, HULL_TOP, w, a - HULL_TOP));
        }
        if b < HULL_BOTTOM {
            self.l.walls.push((x, b, w, HULL_BOTTOM - b));
        }
    }

    fn end_section(&mut self, bow_cut: f32) {
        self.l.sections.push(Section {
            x0: self.section_start,
            x1: self.x,
            half: (HULL_BOTTOM - HULL_TOP) * 0.5,
            stern_cut: self.stern_cut,
            bow_cut,
        });
    }

    fn join(&mut self) {
        // Some sections come to a point.
        let mut cut = self.range(14.0, 30.0);
        if !self.fork && self.rng.gen_range(0.0f32..1.0) < 0.34 {
            cut = self.range(44.0, 54.0);
            self.x += cut - 10.0;
        }
        self.end_section(cut);
        let gap = self.range(34.0, 62.0);
        let (x0, x1) = (self.x, self.x + gap);
        if std::mem::take(&mut self.fork) {
            // The gap between the arms ends where they do.
            if let Some(h) = self.l.holes.last_mut() {
                h.2 = x0 + 7.0 - h.0;
            }
            for y in [MID - 45.0, MID + 45.0] {
                self.l.gantries.push((x0, x1, y, 9.0));
            }
        } else if cut > 40.0 || self.rng.gen_range(0.0f32..1.0) < 0.5 {
            self.l
                .gantries
                .push((x0, x1, MID, 11.0 + 6.0 * f32::from(cut < 40.0)));
        } else {
            for y in [MID - 32.0, MID + 32.0] {
                self.l.gantries.push((x0, x1, y, 9.0));
            }
        }
        self.x = x1;
        self.section_start = x1;
        self.stern_cut = self.range(12.0, 22.0);
    }

    fn piece(&mut self, piece: char) {
        let x = self.x + 14.0;
        let side = self.flip();
        let wide = match piece {
            't' => {
                // A grid of panels, two of them missing with targets in their place.
                let gone = (self.rng.gen_range(0usize..4), self.rng.gen_range(0usize..4));
                for col in 0..4 {
                    for row in 0..5 {
                        let (px, py) = (x + col as f32 * 24.0, MID - 60.0 + row as f32 * 24.0);
                        if (col, row) == (gone.0, 1) || (col, row) == (gone.1, 3) {
                            self.target(px + 11.0, py + 11.0);
                        } else {
                            self.l.decor.push(Decor::Panel((px, py, 21.5, 21.5)));
                        }
                    }
                }
                100.0
            }
            'b' => {
                let (cx, cy) = (x + 54.0, MID + side * 14.0);
                self.l.decor.push(Decor::Bowl {
                    x: cx,
                    y: cy,
                    rx: 40.0,
                    ry: 29.0,
                });
                self.l.pools.push(Pool {
                    x: cx,
                    y: cy,
                    rx: 40.0,
                    ry: 29.0,
                    oval: true,
                });
                let far = MID - side * 48.0;
                self.l
                    .decor
                    .push(Decor::Panel((x + 6.0, far - 13.0, 60.0, 26.0)));
                self.l.decor.push(Decor::Hatch {
                    x: x + 22.0,
                    y: far,
                    r: 7.5,
                });
                self.target(x + 86.0, far);
                // Ducks go where the water is.
                self.l.targets.push((TargetKind::RubberDuck, cx, cy));
                118.0
            }
            'n' => {
                // A narrow spine, with space on both sides.
                let length = 128.0;
                self.l
                    .notches
                    .push((x + 28.0, x + length - 28.0, MID - 27.0, true));
                self.l
                    .notches
                    .push((x + 28.0, x + length - 28.0, MID + 27.0, false));
                for dy in [-17.0, 17.0] {
                    self.l.decor.push(Decor::Pipe {
                        from: (x - 4.0, MID + dy),
                        to: (x + length + 4.0, MID + dy),
                        r: 2.2,
                        copper: side > 0.0,
                    });
                }
                self.target(x + 42.0, MID);
                self.target(x + 86.0, MID);
                length
            }
            'e' => {
                // A step in one edge.
                let deep = self.range(34.0, 52.0);
                let inner = MID + side * (74.0 - deep);
                self.l.notches.push((x + 28.0, x + 84.0, inner, side < 0.0));
                self.l
                    .decor
                    .push(Decor::Vent((x + 20.0, MID - side * 52.0 - 9.0, 40.0, 18.0)));
                self.l.decor.push(Decor::Dome {
                    x: x + 82.0,
                    y: MID - side * 50.0,
                    r: 9.0,
                });
                self.target(x + 36.0, MID - side * 22.0);
                self.target(x + 80.0, MID - side * 20.0);
                110.0
            }
            'u' => {
                // Two arms with nothing between them, up to the end of the section.
                self.fork = true;
                self.l.holes.push((x + 34.0, MID - 24.0, 190.0, 48.0));
                for s in [-1.0, 1.0] {
                    self.l
                        .decor
                        .push(Decor::Panel((x + 36.0, MID + s * 48.0 - 10.0, 44.0, 20.0)));
                    self.target(x + 98.0, MID + s * 47.0);
                }
                self.l.decor.push(Decor::Hatch {
                    x: x + 14.0,
                    y: MID,
                    r: 8.0,
                });
                104.0
            }
            'k' => {
                self.l.decor.push(Decor::Tap {
                    x: x + 38.0,
                    y: MID,
                    r: 34.0,
                });
                for s in [-1.0, 1.0] {
                    self.l
                        .decor
                        .push(Decor::Vent((x + 14.0, MID + s * 52.0 - 9.0, 48.0, 18.0)));
                }
                self.target(x + 84.0, MID - side * 44.0);
                self.park(x + 84.0, MID + side * 34.0);
                104.0
            }
            'v' => {
                let copper = side > 0.0;
                for (i, dy) in [-56.0, -48.0, 44.0].into_iter().enumerate() {
                    self.l.decor.push(Decor::Pipe {
                        from: (x, MID + dy),
                        to: (x + 100.0, MID + dy),
                        r: [2.6, 2.0, 3.2][i],
                        copper,
                    });
                }
                self.l.decor.push(Decor::Pipe {
                    from: (x + 26.0, MID - 48.0),
                    to: (x + 26.0, MID + 44.0),
                    r: 2.0,
                    copper,
                });
                for dy in [-48.0, 44.0] {
                    self.l.decor.push(Decor::Joint {
                        x: x + 26.0,
                        y: MID + dy,
                        r: 5.4,
                        copper,
                    });
                }
                self.l
                    .decor
                    .push(Decor::Radiator((x + 42.0, MID - 32.0, 52.0, 30.0)));
                self.l.decor.push(Decor::Dome {
                    x: x + 82.0,
                    y: MID + 20.0,
                    r: 11.0,
                });
                self.target(x + 50.0, MID + 20.0);
                self.target(x + 10.0, MID - 14.0);
                108.0
            }
            'l' => {
                for y in [MID - 46.0, MID + 46.0] {
                    self.l.decor.push(Decor::Lane {
                        x0: x,
                        x1: x + 134.0,
                        y,
                    });
                }
                self.park(x + 40.0, MID - side * 46.0);
                if self.hard > 0.2 {
                    self.park(x + 100.0, MID + side * 46.0);
                }
                self.l
                    .decor
                    .push(Decor::Panel((x + 14.0, MID - 17.0, 34.0, 34.0)));
                self.l
                    .decor
                    .push(Decor::Panel((x + 58.0, MID - 17.0, 34.0, 34.0)));
                self.target(x + 112.0, MID);
                self.target(x + 78.0, MID - side * 46.0);
                140.0
            }
            'd' => {
                self.l
                    .decor
                    .push(Decor::Mosaic((x + 4.0, MID - 50.0, 92.0, 100.0)));
                self.l.ports.push((x + 34.0, MID - side * 24.0));
                if self.hard > 0.45 {
                    self.l.ports.push((x + 66.0, MID + side * 28.0));
                }
                self.target(x + 78.0, MID - side * 32.0);
                self.target(x + 24.0, MID + side * 32.0);
                104.0
            }
            'o' => {
                self.l.holes.push((x + 18.0, MID - 27.0, 96.0, 54.0));
                for y in [MID - 52.0, MID + 52.0] {
                    self.l.decor.push(Decor::Lane {
                        x0: x + 6.0,
                        x1: x + 124.0,
                        y,
                    });
                }
                self.target(x + 34.0, MID + side * 52.0);
                self.park(x + 88.0, MID - side * 52.0);
                134.0
            }
            'G' => {
                let gap = 46.0 - 12.0 * self.hard;
                let middle = MID + side * self.range(0.0, 30.0);
                self.gate(x + 34.0, 16.0, middle, gap);
                self.target(x + 72.0, middle);
                96.0
            }
            'P' => {
                let half = 30.0 + 8.0 * self.hard;
                self.l.walls.push((x + 34.0, MID - half, 16.0, half * 2.0));
                self.target(x + 76.0, MID);
                self.l.decor.push(Decor::Dome {
                    x: x + 12.0,
                    y: MID,
                    r: 8.0,
                });
                100.0
            }
            'S' => {
                let middle = MID + side * self.range(0.0, 24.0);
                self.gate(x + 60.0, 16.0, middle, 9.0);
                self.l.narrow.push((x + 60.0, middle));
                self.target(x + 104.0, middle - 24.0);
                self.target(x + 104.0, middle + 26.0);
                128.0
            }
            'C' => {
                let width = 74.0 - 18.0 * self.hard;
                self.gate(x + 34.0, 170.0, MID, width);
                self.l.decor.push(Decor::Lane {
                    x0: x + 30.0,
                    x1: x + 208.0,
                    y: MID,
                });
                self.target(x + 118.0, MID);
                self.park(x + 176.0, MID + side * 16.0);
                226.0
            }
            'Z' => {
                let gap = 50.0 - 12.0 * self.hard;
                self.gate(x + 34.0, 16.0, MID - side * 34.0, gap);
                self.gate(x + 158.0, 16.0, MID + side * 34.0, gap);
                self.target(x + 104.0, MID);
                self.l.ports.push((x + 104.0, MID - side * 44.0));
                self.target(x + 198.0, MID + side * 34.0);
                216.0
            }
            'F' => {
                for dy in [-46.0, 0.0, 46.0] {
                    self.l.walls.push((x + 34.0, MID + dy - 9.0, 18.0, 18.0));
                }
                self.target(x + 74.0, MID - 23.0);
                self.target(x + 74.0, MID + 23.0);
                98.0
            }
            other => unreachable!("no such piece as {other}"),
        };
        self.x += wide + 28.0;
    }
}

/// Build ship number `index`, counting from 0.
pub fn build(index: usize) -> Layout {
    let index = index % LAYOUTS.len();
    let mut b = Builder {
        l: Layout {
            theme: theme::theme_for(index),
            index,
            length: 0.0,
            sections: Vec::new(),
            holes: Vec::new(),
            notches: Vec::new(),
            gantries: Vec::new(),
            decor: Vec::new(),
            pools: Vec::new(),
            walls: Vec::new(),
            targets: Vec::new(),
            ports: Vec::new(),
            parked: Vec::new(),
            narrow: Vec::new(),
            runway: (0.0, 0.0, 0.0, 0.0),
        },
        x: LEAD_IN + 16.0,
        section_start: LEAD_IN,
        stern_cut: 34.0,
        rng: RngState::seed_from_u64(0x5EA7 + index as u64 * 977),
        next_kind: index,
        fork: false,
        hard: index as f32 / (LAYOUTS.len() - 1) as f32,
    };
    for piece in LAYOUTS[index].chars() {
        if piece == '|' {
            b.join();
        } else {
            b.piece(piece);
        }
    }
    b.join();
    let x = b.x;
    b.l.runway = (x + 44.0, MID - 22.0, 190.0, 44.0);
    for s in [-1.0, 1.0] {
        let y = MID + s * 48.0;
        b.l.decor
            .push(Decor::Vent((x + 40.0, y - 10.0, 52.0, 20.0)));
        b.l.decor
            .push(Decor::Panel((x + 104.0, y - 12.0, 24.0, 24.0)));
        b.l.decor
            .push(Decor::Panel((x + 132.0, y - 12.0, 24.0, 24.0)));
        b.l.decor.push(Decor::Dome {
            x: x + 180.0,
            y,
            r: 9.0,
        });
    }
    b.x += 280.0;
    b.end_section(46.0);
    b.l.length = b.x + LEAD_OUT;
    // Leave out plates that would hang over a cut corner.
    let mut l = b.l;
    let decor = std::mem::take(&mut l.decor);
    let fits = |d: &Decor| match *d {
        Decor::Panel(r) => [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)]
            .iter()
            .all(|c| l.plating(r.0 + c.0 * r.2, r.1 + c.1 * r.3) < -5.0),
        _ => true,
    };
    let mut decor: Vec<Decor> = decor.into_iter().filter(fits).collect();
    // Pipes stop short of the edge.
    for d in &mut decor {
        if let Decor::Pipe { from, to, r, .. } = d {
            let along = (Vec2::from(*to) - Vec2::from(*from)).normalize_or_zero();
            let over = |p: (f32, f32)| l.plating(p.0, p.1) > -5.5 - *r;
            for _ in 0..40 {
                if over(*from) {
                    *from = (from.0 + along.x, from.1 + along.y);
                }
                if over(*to) {
                    *to = (to.0 - along.x, to.1 - along.y);
                }
            }
        }
    }
    l.decor = decor;
    trimmings(&mut l);
    l
}

/// The box a fitting takes up.
fn bounds(d: &Decor) -> Rect2 {
    let round = |x: f32, y: f32, r: f32| (x - r, y - r, r * 2.0, r * 2.0);
    match *d {
        Decor::Panel(r)
        | Decor::Vent(r)
        | Decor::Radiator(r)
        | Decor::Bath(r)
        | Decor::Mosaic(r) => r,
        Decor::Pipe { from, to, r, .. } => (
            from.0.min(to.0) - r,
            from.1.min(to.1) - r,
            (to.0 - from.0).abs() + 2.0 * r,
            (to.1 - from.1).abs() + 2.0 * r,
        ),
        Decor::Dome { x, y, r } | Decor::Tap { x, y, r } | Decor::Hatch { x, y, r } => {
            round(x, y, r + 2.0)
        }
        Decor::Joint { x, y, r, .. } => round(x, y, r),
        Decor::Pad { x, y } => round(x, y, 15.0),
        Decor::Bowl { x, y, rx, ry } => {
            (x - rx - 9.0, y - ry - 9.0, rx * 2.0 + 18.0, ry * 2.0 + 18.0)
        }
        Decor::Lane { x0, x1, y } => (x0, y - 13.0, x1 - x0, 26.0),
    }
}

/// Fill the bare stretches with small things.
fn trimmings(l: &mut Layout) {
    let mut rng = RngState::seed_from_u64(0x717 + l.index as u64 * 31);
    let mut taken: Vec<Rect2> = l.decor.iter().map(bounds).collect();
    taken.extend(&l.walls);
    taken.push(l.runway);
    let spots = l.targets.iter().map(|t| (t.1, t.2, 10.0));
    let spots = spots.chain(l.ports.iter().map(|p| (p.0, p.1, 11.0)));
    taken.extend(spots.map(|(x, y, r)| (x - r, y - r, r * 2.0, r * 2.0)));
    // Room to see the slits coming.
    taken.extend(
        l.narrow
            .iter()
            .map(|&(x, y)| (x - 40.0, y - 8.0, 96.0, 16.0)),
    );
    let sizes = [
        (13.0, 9.0),
        (9.0, 9.0),
        (22.0, 4.0),
        (17.0, 9.0),
        (9.0, 9.0),
        (12.0, 17.0),
    ];
    for i in 0..(l.length * 0.12) as usize {
        let kind = i % sizes.len();
        let (w, h) = sizes[kind];
        // In rows, and the same on both sides of the ship where there is room.
        let x = (rng.gen_range(0.0f32..l.length) / 14.0).floor() * 14.0;
        let across = 10.0 + 9.0 * rng.gen_range(0usize..7) as f32;
        for side in [-1.0, 1.0] {
            let y = MID + side * across - h * 0.5;
            let corners = [(0.0, 0.0), (w, 0.0), (0.0, h), (w, h), (w * 0.5, h * 0.5)];
            let inside = corners.iter().all(|c| l.plating(x + c.0, y + c.1) < -9.0);
            let clash = |t: &Rect2| {
                let m = 5.0;
                x < t.0 + t.2 + m && x + w > t.0 - m && y < t.1 + t.3 + m && y + h > t.1 - m
            };
            if !inside || taken.iter().any(clash) {
                continue;
            }
            taken.push((x, y, w, h));
            let (cx, cy) = (x + w * 0.5, y + h * 0.5);
            match kind {
                0 => l.decor.push(Decor::Vent((x, y, w, h))),
                1 => l.decor.push(Decor::Dome {
                    x: cx,
                    y: cy,
                    r: 3.2,
                }),
                2 => l.decor.push(Decor::Pipe {
                    from: (x + 2.0, cy),
                    to: (x + w - 2.0, cy),
                    r: 1.4,
                    copper: l.index.is_multiple_of(2),
                }),
                3 => {
                    for k in 0..2 {
                        l.decor.push(Decor::Panel((x + k as f32 * 9.0, y, 8.0, h)));
                    }
                }
                4 => l.decor.push(Decor::Hatch {
                    x: cx,
                    y: cy,
                    r: 4.2,
                }),
                _ => {
                    for k in 0..3 {
                        l.decor.push(Decor::Panel((x, y + k as f32 * 6.0, w, 5.0)));
                    }
                }
            }
        }
    }
}

/// The chamber where the fuel rods are, painted like a small stretch of hull.
pub fn reactor(index: usize) -> Layout {
    let c = |r: f32, g: f32, b: f32| macroquad::prelude::Color::new(r, g, b, 1.0);
    let copper = |x0: f32, x1: f32, y: f32, r: f32| Decor::Pipe {
        from: (x0, y),
        to: (x1, y),
        r,
        copper: true,
    };
    let mut decor = vec![
        Decor::Mosaic((-6.0, 46.0, 268.0, 76.0)),
        copper(-10.0, 266.0, 31.0, 3.0),
        copper(-10.0, 266.0, 40.0, 2.0),
        Decor::Vent((14.0, 150.0, 58.0, 18.0)),
        Decor::Vent((184.0, 150.0, 58.0, 18.0)),
        Decor::Panel((20.0, 52.0, 216.0, 58.0)),
    ];
    for x in [9.0, 247.0] {
        decor.push(Decor::Dome { x, y: 81.0, r: 7.5 });
    }
    Layout {
        theme: Theme {
            name: "",
            hull: c(0.42, 0.50, 0.52),
            hull_dark: c(0.24, 0.31, 0.33),
            accent: c(0.7, 0.6, 0.2),
            space: c(0.0, 0.0, 0.0),
        },
        index,
        length: 256.0,
        sections: vec![Section {
            x0: -80.0,
            x1: 336.0,
            half: 100.0,
            stern_cut: 1.0,
            bow_cut: 1.0,
        }],
        holes: Vec::new(),
        notches: Vec::new(),
        gantries: Vec::new(),
        decor,
        pools: Vec::new(),
        walls: Vec::new(),
        targets: Vec::new(),
        ports: Vec::new(),
        parked: Vec::new(),
        narrow: Vec::new(),
        runway: (-900.0, 0.0, 1.0, 1.0),
    }
}

impl Layout {
    /// Distance to the edge of the hull plating, negative on it. Gantries do not count.
    pub fn plating(&self, x: f32, y: f32) -> f32 {
        let mut d = f32::MAX;
        for s in &self.sections {
            let dy = (y - MID).abs();
            let flat = (s.x0 - x).max(x - s.x1).max(dy - s.half);
            // The cut corners slope one along for 0.8 across.
            let corner = |along: f32, cut: f32| {
                let across = cut * 1.25;
                (dy - s.half + across - along * across / cut)
                    / (1.0 + (across / cut).powi(2)).sqrt()
            };
            let stern = corner(x - s.x0, s.stern_cut);
            let bow = corner(s.x1 - x, s.bow_cut);
            d = d.min(flat.max(stern).max(bow));
        }
        for &(x0, x1, inner, top) in &self.notches {
            // How far out from the inner side, and how far in from the slanting ends.
            let out = if top { inner - y } else { y - inner };
            let ends = (x - (x0 + x1) * 0.5).abs() - (x1 - x0) * 0.5 - (out - 6.0) * 0.55;
            let ends = ends / 1.14;
            d = d.max(-ends.max(-out));
        }
        for h in &self.holes {
            let q = (
                (x - h.0 - h.2 * 0.5).abs() - h.2 * 0.5 + 6.0,
                (y - h.1 - h.3 * 0.5).abs() - h.3 * 0.5 + 6.0,
            );
            let inside =
                (q.0.max(0.0).powi(2) + q.1.max(0.0).powi(2)).sqrt() + q.0.max(q.1).min(0.0) - 6.0;
            d = d.max(-inside);
        }
        d
    }

    /// Whether there is something under this point rather than open space.
    pub fn solid(&self, x: f32, y: f32) -> bool {
        self.plating(x, y) < 0.0
            || self
                .gantries
                .iter()
                .any(|g| x >= g.0 && x <= g.1 && (y - g.2).abs() <= g.3)
    }

    pub fn stern(&self) -> f32 {
        self.sections.first().map_or(0.0, |s| s.x0)
    }

    pub fn bow(&self) -> f32 {
        self.sections.last().map_or(self.length, |s| s.x1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> impl Iterator<Item = Layout> {
        (0..LAYOUTS.len()).map(build)
    }

    #[test]
    fn every_target_stands_on_the_hull_clear_of_walls() {
        for l in all() {
            assert!(l.targets.len() >= 9, "ship {} is too empty", l.index);
            let spots = l.targets.iter().map(|t| (t.1, t.2));
            for (x, y) in spots.chain(l.parked.iter().copied()) {
                assert!(
                    l.plating(x, y) < -8.0,
                    "ship {}: {x},{y} is over space",
                    l.index
                );
                for w in &l.walls {
                    let near = x > w.0 - 9.0
                        && x < w.0 + w.2 + 9.0
                        && y > w.1 - 7.0
                        && y < w.1 + w.3 + 7.0;
                    assert!(!near, "ship {}: {x},{y} is in a wall", l.index);
                }
            }
        }
    }

    #[test]
    fn ships_differ_and_walls_stand_on_plating() {
        let mut lengths: Vec<_> = all().map(|l| l.length as i32).collect();
        lengths.sort_unstable();
        lengths.dedup();
        assert!(lengths.len() > 10);
        for l in all() {
            for w in &l.walls {
                for (x, y) in [(w.0, w.1), (w.0 + w.2, w.1 + w.3)] {
                    assert!(l.plating(x, y) <= 0.5, "ship {}: wall over space", l.index);
                }
            }
        }
    }
}
