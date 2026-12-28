//! The pictures: every ship, fitting and piece of scenery, drawn from shapes.
//!
//! Each function draws one thing around a point in the 320x200 camera space. Nothing here
//! affects play; hitboxes live with the entities in [`scroll`](super::scroll). Sprites have a
//! dark outline so that they stand out on all fifteen hull colours.

use macroquad::prelude::*;
use std::f32::consts::{PI, TAU};

const INK: Color = Color::new(0.09, 0.09, 0.16, 1.0);
const SHADOW: Color = Color::new(0.0, 0.0, 0.05, 0.25);
const PAPER: Color = Color::new(0.98, 0.98, 1.0, 1.0);
const PAPER_SHADE: Color = Color::new(0.76, 0.79, 0.88, 1.0);
const STEEL: Color = Color::new(0.68, 0.73, 0.80, 1.0);
const STEEL_DARK: Color = Color::new(0.40, 0.45, 0.54, 1.0);
const GLASS: Color = Color::new(0.20, 0.60, 1.0, 1.0);

const fn rgb(r: f32, g: f32, b: f32) -> Color {
    Color::new(r, g, b, 1.0)
}

// ---------------------------------------------------------------------------
// Drawing tools
// ---------------------------------------------------------------------------

type Shape = Vec<Vec2>;

fn poly(points: &[(f32, f32)]) -> Shape {
    points.iter().map(|&(x, y)| vec2(x, y)).collect()
}

fn block(x: f32, y: f32, w: f32, h: f32) -> Shape {
    poly(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h)])
}

fn oval(x: f32, y: f32, rx: f32, ry: f32) -> Shape {
    arc(x, y, rx, ry, 0.0, TAU * 23.0 / 24.0)
}

/// Part of an oval, from one angle to another (clockwise on screen, 0 is right).
fn arc(x: f32, y: f32, rx: f32, ry: f32, from: f32, to: f32) -> Shape {
    (0..24)
        .map(|i| {
            let (s, c) = (from + (to - from) * i as f32 / 23.0).sin_cos();
            vec2(x + c * rx, y + s * ry)
        })
        .collect()
}

/// A shape with points sticking out all round: bristles or spikes.
fn spiky(x: f32, y: f32, inner: Vec2, outer: Vec2, points: usize) -> Shape {
    (0..points * 2)
        .map(|i| {
            let r = if i % 2 == 0 { outer } else { inner };
            let (s, c) = (i as f32 * PI / points as f32).sin_cos();
            vec2(x + c * r.x, y + s * r.y)
        })
        .collect()
}

/// The same shape on the other side of a ship's centre line.
fn mirrored(shape: &Shape) -> Shape {
    shape.iter().map(|p| vec2(p.x, -p.y)).collect()
}

/// Places a drawing on screen: where it is, which way it points and how it is stretched.
#[derive(Clone, Copy)]
pub struct Pen {
    at: Vec2,
    right: Vec2,
    down: Vec2,
}

impl Pen {
    pub fn at(x: f32, y: f32) -> Self {
        Self {
            at: vec2(x, y),
            right: Vec2::X,
            down: Vec2::Y,
        }
    }

    pub fn turned(self, angle: f32) -> Self {
        let turn = Vec2::from_angle(angle);
        Self {
            right: turn.rotate(self.right),
            down: turn.rotate(self.down),
            ..self
        }
    }

    pub fn stretched(self, x: f32, y: f32) -> Self {
        Self {
            right: self.right * x,
            down: self.down * y,
            ..self
        }
    }

    fn moved(self, x: f32, y: f32) -> Self {
        Self {
            at: self.at + vec2(x, y),
            ..self
        }
    }

    fn map(&self, p: Vec2) -> Vec2 {
        self.at + self.right * p.x + self.down * p.y
    }

    /// Fill a shape. Every edge must be visible from its middle.
    fn fill(&self, shape: &Shape, color: Color) {
        let middle = shape.iter().sum::<Vec2>() / shape.len() as f32;
        let middle = self.map(middle);
        for (i, &a) in shape.iter().enumerate() {
            let b = shape[(i + 1) % shape.len()];
            draw_triangle(middle, self.map(a), self.map(b), color);
        }
    }

    /// Outline shapes. Do this before filling them, so that joined parts share one outline.
    fn ink(&self, shapes: &[&Shape]) {
        let width = 0.9 * self.right.length();
        for shape in shapes {
            for (i, &a) in shape.iter().enumerate() {
                let (a, b) = (self.map(a), self.map(shape[(i + 1) % shape.len()]));
                draw_line(a.x, a.y, b.x, b.y, width * 2.0, INK);
                draw_poly(a.x, a.y, 8, width, 0.0, INK);
            }
        }
    }

    fn inked(&self, shape: &Shape, color: Color) {
        self.ink(&[shape]);
        self.fill(shape, color);
    }

    fn line(&self, from: (f32, f32), to: (f32, f32), width: f32, color: Color) {
        let (a, b) = (self.map(from.into()), self.map(to.into()));
        draw_line(a.x, a.y, b.x, b.y, width * self.right.length(), color);
    }
}

// ---------------------------------------------------------------------------
// Surface targets
// ---------------------------------------------------------------------------

/// The shadow under something standing on the hull.
fn standing_shadow(pen: Pen, y: f32, width: f32) {
    pen.fill(&oval(1.5, y, width, 2.2), SHADOW);
}

/// A roll standing on end, with a loose sheet hanging down the side.
pub fn toilet_paper(pen: Pen) {
    standing_shadow(pen, 8.0, 9.0);
    let sheet = poly(&[(4.0, -4.5), (9.5, -3.5), (9.5, 8.0), (4.0, 7.0)]);
    let side = block(-7.0, -4.0, 13.0, 9.0);
    let base = oval(-0.5, 5.0, 6.5, 2.8);
    let top = oval(-0.5, -4.0, 6.5, 2.8);
    pen.ink(&[&sheet, &side, &base, &top]);
    pen.fill(&sheet, PAPER);
    for y in [0.0, 4.0] {
        for x in [6.4, 8.2] {
            pen.line((x, y), (x + 1.0, y + 0.2), 0.6, STEEL_DARK);
        }
    }
    pen.fill(&side, PAPER_SHADE);
    pen.fill(&base, PAPER_SHADE);
    pen.fill(&block(-6.0, -4.0, 6.0, 10.5), PAPER);
    pen.line((6.0, -4.0), (6.0, 5.5), 0.7, STEEL_DARK);
    pen.fill(&oval(-0.5, -3.5, 6.5, 2.8), STEEL);
    pen.fill(&top, PAPER);
    pen.fill(&oval(-0.5, -4.0, 2.6, 1.2), rgb(0.62, 0.44, 0.28));
    pen.fill(&oval(-0.5, -3.7, 1.8, 0.7), rgb(0.28, 0.18, 0.12));
}

pub fn rubber_duck(pen: Pen) {
    const YELLOW: Color = rgb(1.0, 0.85, 0.12);
    const SHADE: Color = rgb(0.93, 0.62, 0.05);
    standing_shadow(pen, 8.0, 8.0);
    let body = oval(1.0, 3.2, 7.5, 4.6);
    let tail = poly(&[(4.0, 0.5), (10.0, -3.0), (8.2, 4.0)]);
    let head = oval(-3.2, -4.2, 4.3, 4.1);
    let beak = poly(&[(-6.4, -5.4), (-11.0, -3.4), (-10.0, -2.2), (-6.0, -2.0)]);
    pen.ink(&[&body, &tail, &head, &beak]);
    pen.fill(&tail, YELLOW);
    pen.fill(&body, SHADE);
    pen.fill(&oval(0.8, 2.5, 7.0, 3.8), YELLOW);
    pen.fill(&beak, rgb(1.0, 0.45, 0.05));
    pen.line((-10.0, -3.0), (-6.5, -3.4), 0.6, rgb(0.6, 0.2, 0.0));
    pen.fill(&head, YELLOW);
    pen.fill(&oval(-2.6, -6.4, 1.8, 0.8), rgb(1.0, 0.96, 0.6));
    // Wing.
    pen.fill(&arc(3.0, 1.6, 4.2, 3.6, 0.0, PI), SHADE);
    pen.fill(&arc(3.0, 1.2, 3.6, 2.6, 0.0, PI), rgb(1.0, 0.92, 0.35));
    pen.fill(&oval(-4.6, -4.8, 1.1, 1.3), INK);
    pen.fill(&oval(-4.9, -5.2, 0.4, 0.4), WHITE);
}

/// An aerosol can, puffing now and then.
pub fn air_freshener(pen: Pen, time: f32) {
    const GREEN: Color = rgb(0.18, 0.78, 0.42);
    standing_shadow(pen, 8.5, 6.0);
    let can = block(-4.2, -3.0, 8.4, 11.5);
    let shoulder = poly(&[(-2.4, -5.6), (2.4, -5.6), (4.2, -3.0), (-4.2, -3.0)]);
    let button = block(-1.8, -9.0, 3.6, 3.4);
    pen.ink(&[&can, &shoulder, &button]);
    pen.fill(&can, GREEN);
    pen.fill(&block(2.0, -3.0, 2.2, 11.5), rgb(0.08, 0.52, 0.28));
    pen.fill(&block(-3.4, -3.0, 1.0, 11.5), rgb(0.65, 0.97, 0.75));
    pen.fill(&shoulder, STEEL);
    pen.fill(&button, PAPER);
    pen.fill(&oval(-1.5, -7.6, 0.6, 0.6), INK);
    // Label with a flower.
    pen.fill(&block(-4.2, 0.0, 8.4, 5.6), PAPER);
    for i in 0..5 {
        let (s, c) = (i as f32 * TAU / 5.0 - PI / 2.0).sin_cos();
        pen.fill(
            &oval(c * 1.5, 2.8 + s * 1.5, 1.0, 1.0),
            rgb(0.95, 0.35, 0.65),
        );
    }
    pen.fill(&oval(0.0, 2.8, 0.8, 0.8), rgb(1.0, 0.85, 0.15));
    // Spray drifting off to the left.
    for i in 0..3 {
        let t = (time * 0.9 + i as f32 / 3.0).fract();
        let mist = Color::new(0.45, 0.85, 1.0, 0.85 * (1.0 - t));
        let drift = [-1.0, 0.2, 1.0][i] * t * 2.5;
        let size = 0.6 + t * 1.5;
        pen.fill(&oval(-3.5 - t * 7.0, -7.6 + drift, size, size), mist);
    }
}

pub fn plunger(pen: Pen) {
    const RUBBER: Color = rgb(0.86, 0.22, 0.16);
    const RUBBER_DARK: Color = rgb(0.55, 0.10, 0.10);
    standing_shadow(pen, 8.5, 8.0);
    let handle = block(-1.2, -10.5, 2.4, 12.0);
    let collar = block(-2.4, -0.4, 4.8, 2.4);
    let cup = poly(&[
        (-2.6, 1.6),
        (2.6, 1.6),
        (5.0, 3.4),
        (6.2, 6.6),
        (-6.2, 6.6),
        (-5.0, 3.4),
    ]);
    let lip = oval(0.0, 7.0, 7.2, 1.9);
    pen.ink(&[&handle, &collar, &cup, &lip]);
    pen.fill(&handle, rgb(0.86, 0.62, 0.32));
    pen.line((0.8, -10.5), (0.8, 0.0), 0.8, rgb(0.58, 0.36, 0.16));
    pen.fill(&cup, RUBBER);
    pen.fill(
        &poly(&[(2.6, 1.6), (5.0, 3.4), (6.2, 6.6), (3.0, 6.6)]),
        RUBBER_DARK,
    );
    pen.fill(&lip, RUBBER_DARK);
    pen.fill(&oval(0.0, 6.5, 6.8, 1.3), RUBBER);
    pen.fill(&collar, RUBBER_DARK);
    pen.line((-2.8, 2.9), (-4.4, 5.4), 1.0, rgb(1.0, 0.65, 0.58));
}

/// A brush leaning over, bristles down.
pub fn toilet_brush(pen: Pen) {
    const PLASTIC: Color = rgb(0.16, 0.48, 0.90);
    standing_shadow(pen, 8.5, 7.0);
    let pen = pen.turned(0.38);
    let bristles = spiky(0.0, 4.2, vec2(4.0, 4.4), vec2(5.6, 5.8), 13);
    let stem = block(-0.9, -6.0, 1.8, 6.0);
    let grip = oval(0.0, -8.0, 1.9, 3.4);
    let collar = block(-2.2, -2.0, 4.4, 1.8);
    pen.ink(&[&bristles, &stem, &grip, &collar]);
    pen.fill(&bristles, PAPER);
    for row in [2.0, 4.6, 7.2] {
        for i in -1..=1 {
            let x = i as f32 * 2.3;
            pen.line((x, row - 0.9), (x * 1.25, row + 0.9), 0.7, STEEL_DARK);
        }
    }
    pen.fill(&stem, PLASTIC);
    pen.fill(&grip, PLASTIC);
    pen.fill(&collar, PLASTIC);
    pen.fill(&oval(0.0, -9.4, 0.8, 0.8), INK);
    pen.line((-0.8, -7.8), (-0.8, -5.8), 0.6, rgb(0.65, 0.85, 1.0));
}

/// A domed cleaning robot on two whirling brushes, its red eye sweeping from side to side.
pub fn scrubber_bot(pen: Pen, time: f32) {
    standing_shadow(pen, 8.5, 9.0);
    pen.line((2.5, -5.0), (4.5, -9.5), 1.2, INK);
    let lamp = if (time * 3.0) as i32 % 2 == 0 {
        rgb(1.0, 0.25, 0.2)
    } else {
        rgb(0.5, 0.1, 0.1)
    };
    pen.inked(&oval(4.5, -9.5, 1.1, 1.1), lamp);

    for x in [-4.4, 4.4] {
        let brush = Pen {
            at: pen.map(vec2(x, 6.2)),
            ..pen
        }
        .turned(time * 7.0 * x.signum());
        let bristles = spiky(0.0, 0.0, Vec2::splat(2.1), Vec2::splat(3.3), 8);
        brush.inked(&bristles, rgb(0.35, 0.80, 0.95));
        brush.fill(&oval(0.0, 0.0, 1.0, 1.0), INK);
    }
    let dome = arc(0.0, 2.0, 7.0, 8.5, PI, TAU);
    let skirt = block(-8.0, 2.0, 16.0, 2.8);
    pen.ink(&[&dome, &skirt]);
    pen.fill(&dome, STEEL);
    pen.fill(&arc(0.0, 2.0, 7.0, 8.5, -0.9, 0.0), STEEL_DARK);
    pen.fill(&skirt, STEEL_DARK);
    pen.line((-7.5, 2.7), (7.5, 2.7), 0.8, PAPER_SHADE);
    pen.fill(&block(-5.0, -2.6, 10.0, 3.2), INK);
    pen.fill(
        &oval((time * 2.5).sin() * 3.2, -1.0, 1.4, 1.2),
        rgb(1.0, 0.25, 0.15),
    );
}

// ---------------------------------------------------------------------------
// Ships
// ---------------------------------------------------------------------------

/// A ship's shadow on the hull far below it.
fn flying_shadow(pen: Pen, shapes: &[&Shape]) {
    let pen = pen.moved(4.0, 7.0);
    for shape in shapes {
        pen.fill(shape, SHADOW);
    }
}

/// An engine flame streaming back from `x`.
fn flame(pen: Pen, x: f32, y: f32, length: f32) {
    let tongue =
        |half: f32, length: f32| poly(&[(x + 1.0, y - half), (x - length, y), (x + 1.0, y + half)]);
    pen.fill(&tongue(2.0, length), rgb(1.0, 0.45, 0.08));
    pen.fill(&tongue(1.1, length * 0.6), rgb(1.0, 0.93, 0.55));
}

/// The outline of the Manta from above: a ray's wings and two horns, which are its guns.
fn manta_outline() -> Shape {
    let side = poly(&[
        (8.0, 0.0),
        (8.5, -1.4),
        (12.0, -2.2),
        (12.0, -3.8),
        (6.5, -4.4),
        (1.5, -6.4),
        (-4.0, -9.5),
        (-8.0, -10.0),
        (-5.5, -5.0),
        (-8.5, -3.2),
        (-8.5, 0.0),
    ]);
    let mut outline = side.clone();
    let inner = side.len() - 1;
    outline.extend(mirrored(&side)[1..inner].iter().rev());
    outline
}

/// The player's ship from above, nose to the right. `underside` shows its belly mid-roll.
pub fn manta(pen: Pen, underside: bool, engine: f32) {
    let outline = manta_outline();
    let length = 5.0 + (engine * 3.0).sin() * 2.0;
    flying_shadow(pen, &[&outline]);
    pen.ink(&[&outline]);
    flame(pen, -9.0, -2.0, length);
    flame(pen, -9.0, 2.0, length);
    let (light, dark, trim) = if underside {
        (STEEL, STEEL_DARK, STEEL_DARK)
    } else {
        (PAPER, PAPER_SHADE, rgb(0.95, 0.25, 0.2))
    };
    pen.fill(&outline, light);
    let shaded = poly(&[
        (6.5, 4.4),
        (1.5, 6.4),
        (-4.0, 9.5),
        (-8.0, 10.0),
        (-5.5, 5.0),
        (-6.0, 2.6),
        (4.0, 2.6),
    ]);
    pen.fill(&shaded, dark);
    let tip = poly(&[(-1.5, -8.1), (-4.0, -9.5), (-8.0, -10.0), (-6.8, -7.6)]);
    pen.fill(&tip, trim);
    pen.fill(&mirrored(&tip), trim);
    for y in [-3.0, 3.0] {
        pen.line((8.5, y), (12.0, y), 1.6, STEEL_DARK);
        pen.line((-7.0, y), (3.0, y), 0.6, STEEL_DARK);
    }
    if !underside {
        pen.fill(&oval(2.8, 0.0, 3.8, 1.9), INK);
        pen.fill(&oval(2.8, 0.0, 3.2, 1.4), GLASS);
        pen.line((2.5, -0.6), (4.8, -0.5), 0.7, rgb(0.8, 0.95, 1.0));
    }
}

/// The Manta standing on its wing: a sliver thin enough for the narrow slits.
pub fn manta_edge_on(pen: Pen, engine: f32) {
    let body = poly(&[
        (13.0, 0.3),
        (7.0, -1.0),
        (-8.0, -1.4),
        (-9.0, 0.0),
        (-8.0, 1.4),
        (7.0, 1.2),
    ]);
    let canopy = poly(&[(7.5, -0.8), (4.5, -2.3), (1.0, -2.3), (-1.5, -1.0)]);
    flying_shadow(pen, &[&body]);
    pen.ink(&[&body, &canopy]);
    flame(pen, -9.0, 0.0, 5.0 + (engine * 3.0).sin() * 2.0);
    pen.fill(&canopy, GLASS);
    pen.fill(&body, PAPER);
    pen.line((-8.0, 0.9), (9.0, 0.8), 0.9, PAPER_SHADE);
    pen.line((-7.5, 0.0), (-2.0, 0.0), 1.2, rgb(0.95, 0.25, 0.2));
}

/// The small Manta that counts lives, nose up.
pub fn life_icon(x: f32, y: f32) {
    let pen = Pen::at(x, y).turned(-PI / 2.0).stretched(0.42, 0.42);
    pen.fill(&manta_outline(), PAPER);
    pen.fill(&oval(2.8, 0.0, 3.8, 2.2), GLASS);
}

fn fighter_body(pen: Pen, paint: Color, dark: Color) {
    let fuselage = poly(&[
        (10.0, 0.0),
        (4.0, -2.2),
        (-6.0, -2.4),
        (-7.0, 0.0),
        (-6.0, 2.4),
        (4.0, 2.2),
    ]);
    let wing = poly(&[(3.0, -1.8), (-4.0, -8.5), (-8.5, -8.5), (-5.0, -1.8)]);
    let other = mirrored(&wing);
    pen.ink(&[&fuselage, &wing, &other]);
    pen.fill(&wing, paint);
    pen.fill(&other, dark);
    // Stripes across the wings.
    for side in [-1.0, 1.0] {
        pen.line((-1.6, 6.0 * side), (-7.0, 6.0 * side), 1.2, PAPER);
    }
    pen.fill(&fuselage, paint);
    pen.fill(
        &poly(&[(10.0, 0.0), (4.0, 2.2), (-6.0, 2.4), (-7.0, 0.0)]),
        dark,
    );
    pen.fill(&oval(2.0, 0.0, 2.8, 1.3), INK);
    pen.fill(&oval(2.2, -0.1, 2.0, 0.8), rgb(1.0, 0.85, 0.3));
}

/// A swept-wing fighter, nose to the right.
pub fn fighter(pen: Pen, time: f32) {
    let wings = poly(&[
        (9.0, 0.0),
        (-4.0, -8.5),
        (-8.5, -8.5),
        (-5.5, 0.0),
        (-8.5, 8.5),
        (-4.0, 8.5),
    ]);
    flying_shadow(pen, &[&wings]);
    flame(pen, -7.0, 0.0, 4.5 + (time * 30.0).sin() * 1.5);
    fighter_body(pen, rgb(0.92, 0.20, 0.18), rgb(0.58, 0.08, 0.12));
}

/// A fighter on its landing pad.
pub fn parked_fighter(pen: Pen) {
    const MARKING: Color = rgb(1.0, 0.80, 0.12);
    pen.inked(&oval(0.0, 0.0, 12.0, 12.0), rgb(0.30, 0.33, 0.40));
    pen.fill(&oval(0.0, 0.0, 10.8, 10.8), MARKING);
    pen.fill(&oval(0.0, 0.0, 9.6, 9.6), rgb(0.36, 0.39, 0.46));
    fighter_body(
        pen.stretched(0.9, 0.9),
        rgb(0.98, 0.50, 0.12),
        rgb(0.66, 0.26, 0.05),
    );
}

/// The elite hunter: a horned crescent around a single eye, looking to the right.
pub fn elite(pen: Pen, time: f32) {
    const PAINT: Color = rgb(0.85, 0.18, 0.78);
    const DARK: Color = rgb(0.45, 0.06, 0.48);
    let claw = poly(&[
        (-4.0, -2.5),
        (-6.5, -8.0),
        (1.0, -10.0),
        (11.0, -5.5),
        (2.0, -5.5),
    ]);
    let other = mirrored(&claw);
    let body = oval(-1.0, 0.0, 6.2, 5.0);
    flying_shadow(pen, &[&oval(-0.5, 0.0, 8.0, 9.0)]);
    flame(pen, -7.0, 0.0, 5.0 + (time * 30.0).sin() * 2.0);
    pen.ink(&[&claw, &other, &body]);
    pen.fill(&claw, PAINT);
    pen.fill(&other, DARK);
    pen.line((-4.5, -7.6), (1.0, -8.8), 0.9, rgb(1.0, 0.65, 0.95));
    pen.fill(&body, DARK);
    pen.fill(&oval(-1.4, -0.6, 5.2, 4.0), PAINT);
    let glow = 0.5 + 0.5 * (time * 8.0).sin();
    pen.fill(&oval(1.2, 0.0, 3.0, 2.7), INK);
    pen.fill(&oval(1.4, 0.0, 2.3, 2.0), rgb(0.95, 1.0, 0.4 + 0.4 * glow));
    pen.fill(&oval(2.2, 0.0, 0.8, 1.4), rgb(0.8, 0.0, 0.1));
}

/// A homing drone: a spiked steel mine around a hot core. It flashes when about to expire.
pub fn drone(pen: Pen, spin: f32, expiring: bool) {
    pen.moved(3.0, 5.0).fill(&oval(0.0, 0.0, 6.0, 6.0), SHADOW);
    let spikes = spiky(0.0, 0.0, Vec2::splat(4.0), Vec2::splat(8.0), 8);
    pen.turned(spin * 0.25)
        .inked(&spikes, if expiring { WHITE } else { STEEL });
    let shell = if expiring {
        rgb(1.0, 0.25, 0.15)
    } else {
        STEEL_DARK
    };
    pen.inked(&oval(0.0, 0.0, 4.2, 4.2), shell);
    pen.fill(&oval(-1.4, -1.6, 1.5, 1.1), PAPER_SHADE);
    pen.fill(&oval(0.3, 0.3, 2.0, 2.0), rgb(1.0, 0.40, 0.05));
    pen.fill(&oval(0.1, 0.1, 1.0, 1.0), rgb(1.0, 0.95, 0.5));
}

// ---------------------------------------------------------------------------
// Scenery
// ---------------------------------------------------------------------------

/// A defence port: a chrome plughole with something glowing down the drain.
pub fn drone_port(pen: Pen, blink: f32) {
    pen.moved(1.5, 2.0)
        .fill(&oval(0.0, 0.0, 10.5, 10.5), SHADOW);
    pen.inked(&oval(0.0, 0.0, 9.5, 9.5), STEEL);
    pen.fill(&arc(0.0, 0.0, 9.5, 9.5, 0.0, PI * 0.8), STEEL_DARK);
    pen.fill(&oval(0.0, 0.0, 8.0, 8.0), PAPER_SHADE);
    pen.fill(&oval(0.0, 0.0, 6.8, 6.8), INK);
    let glow = Color::new(1.0, 0.25 + 0.5 * blink, 0.1, 0.35 + 0.65 * blink);
    pen.fill(&oval(0.0, 0.0, 5.0, 5.0), glow);
    // The strainer.
    for i in 0..3 {
        let (s, c) = (i as f32 * PI / 3.0 + PI / 6.0).sin_cos();
        pen.line((-c * 7.0, -s * 7.0), (c * 7.0, s * 7.0), 1.6, STEEL);
    }
    pen.fill(&oval(0.0, 0.0, 2.2, 2.2), STEEL);
    pen.fill(&oval(0.0, 0.0, 1.0, 1.0), INK);
}

/// A wall standing up from the hull, built of glazed tiles.
pub fn wall(x: f32, y: f32, w: f32, h: f32) {
    const TILE: Color = rgb(0.56, 0.60, 0.70);
    const GLAZE: Color = rgb(0.74, 0.78, 0.87);
    const GROUT: Color = rgb(0.34, 0.37, 0.46);
    draw_rectangle(x + 5.0, y + 4.0, w, h, SHADOW);
    draw_rectangle(x, y, w, h, GROUT);
    let mut row = 0;
    let mut ty = y + 1.0;
    while ty < y + h - 1.0 {
        let th = (y + h - 1.0 - ty).min(7.0);
        // Every other course starts with half a tile.
        let mut tx = x + 1.0 - if row % 2 == 0 { 0.0 } else { 7.0 };
        while tx < x + w - 1.0 {
            let left = tx.max(x + 1.0);
            let tw = (tx + 13.0).min(x + w - 1.0) - left;
            draw_rectangle(left, ty, tw, th, TILE);
            draw_rectangle(left, ty, tw, th.min(1.5), GLAZE);
            tx += 14.0;
        }
        row += 1;
        ty += 8.0;
    }
    draw_rectangle(x, y, 1.5, h, GLAZE);
    draw_rectangle(x + w - 2.0, y, 2.0, h, GROUT);
    draw_rectangle_lines(x - 0.5, y - 0.5, w + 1.0, h + 1.0, 2.0, INK);
}

/// The landing strip, with lights running along it towards the bow.
pub fn runway(x: f32, y: f32, w: f32, h: f32, accent: Color, time: f32) {
    const TARMAC: Color = rgb(0.22, 0.24, 0.30);
    draw_rectangle(x - 3.0, y - 3.0, w + 6.0, h + 6.0, INK);
    draw_rectangle(x - 2.0, y - 2.0, w + 4.0, h + 4.0, accent);
    draw_rectangle(x, y, w, h, TARMAC);
    let middle = y + h * 0.5;
    // Threshold bars at both ends.
    for i in 0..6 {
        let by = y + 5.0 + i as f32 * (h - 13.0) / 5.0;
        draw_rectangle(x + 5.0, by, 14.0, 3.0, PAPER);
        draw_rectangle(x + w - 19.0, by, 14.0, 3.0, PAPER);
    }
    let mut dash = x + 28.0;
    while dash + 10.0 < x + w - 24.0 {
        draw_rectangle(dash, middle - 0.75, 10.0, 1.5, PAPER);
        dash += 16.0;
    }
    // Touchdown marks.
    for i in 0..3 {
        let mx = x + 44.0 + i as f32 * 34.0;
        draw_rectangle(mx, middle - 11.0, 14.0, 3.5, PAPER_SHADE);
        draw_rectangle(mx, middle + 7.5, 14.0, 3.5, PAPER_SHADE);
    }
    let lights = (w / 10.0) as i32;
    for i in 0..lights {
        let lit = (i - (time * 14.0) as i32).rem_euclid(6) == 0;
        let color = if lit {
            rgb(1.0, 0.95, 0.5)
        } else {
            rgb(0.55, 0.42, 0.12)
        };
        let lx = x + 5.0 + i as f32 * 10.0;
        for ly in [y + 2.0, y + h - 2.0] {
            draw_circle(lx, ly, if lit { 1.6 } else { 1.0 }, color);
        }
    }
}

/// An explosion, from its flash (`t` = 0) to the last drifting sparks (`t` = 1).
pub fn explosion(x: f32, y: f32, radius: f32, t: f32) {
    let fade = 1.0 - t;
    let size = radius * (0.45 + 0.55 * t);
    let pen = Pen::at(x, y).turned(x * 0.7 + y);
    if t < 0.7 {
        let k = 1.0 - t / 0.7;
        for (scale, color) in [
            (1.0, Color::new(0.95, 0.25, 0.05, k)),
            (0.72, Color::new(1.0, 0.65, 0.10, k)),
            (0.42, Color::new(1.0, 1.0, 0.75, k)),
        ] {
            let r = size * scale;
            let fire = spiky(0.0, 0.0, Vec2::splat(r * 0.62), Vec2::splat(r), 9);
            pen.fill(&fire, color);
        }
    }
    for i in 0..8 {
        let (s, c) = (i as f32 * TAU / 8.0).sin_cos();
        let far = radius * t * (1.0 + 0.45 * (i % 3) as f32);
        let bit = 0.6 + 1.4 * fade;
        let color = Color::new(1.0, 0.35 + 0.5 * fade, 0.1, fade);
        pen.fill(&oval(c * far, s * far, bit, bit), color);
    }
}

/// How many rods the fuel chamber holds.
const CHAMBER_RODS: u32 = 16;

/// The fuel chamber: glowing rods in a tank, each drawn out as it is pulled.
/// `pulling` runs from 1 to 0 while the latest one is on its way.
pub fn fuel_chamber(x: f32, y: f32, w: f32, pulled: u32, pulling: f32, time: f32) {
    let h = 30.0;
    draw_rectangle(x - 2.0, y - 2.0, w + 4.0, h + 4.0, STEEL_DARK);
    draw_rectangle(x, y, w, h, rgb(0.03, 0.13, 0.11));
    let pitch = w / CHAMBER_RODS as f32;
    for i in 0..CHAMBER_RODS {
        let rx = x + (i as f32 + 0.5) * pitch;
        draw_rectangle(rx - 4.0, y + 2.0, 8.0, h - 2.0, rgb(0.01, 0.05, 0.05));
        let lift = if i >= pulled {
            0.0
        } else if i + 1 == pulled && pulling > 0.0 {
            (1.0 - pulling) * h
        } else {
            continue;
        };
        let glow = 0.75 + 0.25 * (time * 5.0 + i as f32 * 0.9).sin();
        let length = h - 8.0 - lift;
        if length > 0.0 {
            draw_rectangle(rx - 2.5, y + 6.0, 5.0, length, rgb(0.2, glow, 0.35));
            draw_rectangle(rx - 1.5, y + 6.0, 1.2, length, rgb(0.8, 1.0, 0.8));
        }
        draw_rectangle(rx - 3.5, y + 3.0, 7.0, 3.5, STEEL);
        draw_rectangle(rx - 1.0, y + 1.0, 2.0, 2.0, PAPER);
    }
    draw_rectangle(x - 2.0, y + h, w + 4.0, 3.0, STEEL);
}
