//! Draws the game: the scene, the readouts and the screens in between.

use super::gfx::{text_width, Fx, Gfx, Pose, Sprite, MANTA_FRAMES, SCREEN_H, SCREEN_W};
use super::levels::{TargetKind, HULL_BOTTOM, HULL_TOP};
use super::scroll::*;
use super::theme;
use macroquad::prelude::*;
use std::f32::consts::{PI, TAU};

const GOLD: Color = Color::new(1.0, 0.80, 0.16, 1.0);
const PALE: Color = Color::new(0.80, 0.87, 0.95, 1.0);
const DIM: Color = Color::new(0.50, 0.57, 0.68, 1.0);
const CYAN: Color = Color::new(0.45, 0.92, 1.0, 1.0);
const WARN: Color = Color::new(1.0, 0.36, 0.22, 1.0);
const LIME: Color = Color::new(0.42, 1.0, 0.50, 1.0);

/// How far a shadow falls from something at full height.
const SHADOW: Vec2 = Vec2::new(7.0, 9.0);

fn fade(c: Color, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, c.a * a.clamp(0.0, 1.0))
}

/// Shown for the second or two that the sprites take to make.
pub(super) fn loading(g: &Gfx, time: f32) {
    g.to_screen(Vec2::ZERO);
    clear_background(BLACK);
    g.draw_logo(160.0, 82.0, 190.0, 1.0);
    let done = g.progress();
    g.rect(100.0, 124.0, 120.0, 5.0, Color::new(0.12, 0.14, 0.18, 1.0));
    g.rect(101.0, 125.0, 118.0 * done, 3.0, CYAN);
    let k = 0.6 + 0.4 * (time * 5.0).sin();
    g.text("FILLING THE CISTERN", 160.0, 136.0, 4.6, 0.5, fade(DIM, k));
    set_default_camera();
}

/// Which picture of the Manta to show for a roll, and whether to turn it top to bottom.
fn manta_frame(roll: f32) -> (Sprite, bool) {
    let a = roll.rem_euclid(TAU);
    let (a, flip) = if a <= PI { (a, false) } else { (TAU - a, true) };
    let i = (a / PI * (MANTA_FRAMES - 1) as f32).round() as usize;
    (Sprite::Manta(i), flip)
}

impl Manta {
    /// Its picture and pose, whatever trick it is in the middle of.
    fn look(&self) -> (Sprite, Pose) {
        let mut roll = self.roll;
        let mut facing = self.facing;
        let mut stretch = 1.0;
        if self.turning > 0.0 {
            // Nose up and over, then roll the right way up.
            let t = 1.0 - self.turning / TURN_TIME;
            let over = (t / 0.55).min(1.0);
            let pitch = (over * PI).cos();
            if pitch > 0.0 {
                facing = -facing;
            }
            stretch = pitch.abs().max(0.24);
            if over > 0.5 {
                roll += PI * (1.0 - ((t - 0.55) / 0.45).clamp(0.0, 1.0));
            }
        }
        let (sprite, flip_y) = manta_frame(roll);
        let pose = Pose {
            flip_x: facing < 0.0,
            flip_y,
            stretch,
            scale: 0.90 + 0.10 * self.altitude,
            ..Default::default()
        };
        (sprite, pose)
    }
}

impl Target {
    fn sprite(&self) -> Sprite {
        match self.kind {
            TargetKind::ToiletPaper => Sprite::Paper,
            TargetKind::RubberDuck => Sprite::Duck,
            TargetKind::AirFreshener => Sprite::Can,
            TargetKind::Plunger => Sprite::Plunger,
            TargetKind::ToiletBrush => Sprite::Brush,
            TargetKind::ScrubberBot => Sprite::Bot,
        }
    }
}

impl Enemy {
    fn look(&self) -> (Sprite, Pose) {
        let flash = self.flash;
        match self.kind {
            EnemyKind::Fighter => {
                // Banks into its weave.
                let bank = (self.climb / 60.0).clamp(-1.0, 1.0) * 5.0;
                let pose = Pose {
                    flip_x: self.vx < 0.0,
                    flip_y: bank > 0.0,
                    angle: self.climb.atan2(self.vx.abs() * 2.2) * self.vx.signum(),
                    flash,
                    ..Default::default()
                };
                (Sprite::Fighter(bank.abs().round() as usize), pose)
            }
            EnemyKind::Elite => {
                let pose = Pose {
                    angle: self.vy.atan2(self.vx),
                    flash,
                    ..Default::default()
                };
                (Sprite::Elite, pose)
            }
            EnemyKind::Parked => {
                let pose = Pose {
                    flip_x: true,
                    flash,
                    ..Default::default()
                };
                (Sprite::Parked, pose)
            }
        }
    }
}

impl ScrollGame {
    pub(super) fn render(&self, g: &Gfx) {
        match self.mode {
            Mode::Interior => self.draw_reactor(g),
            Mode::Victory => self.draw_victory(g),
            _ => self.draw_world(g),
        }
        self.draw_messages(g);
        let ink = |a: f32| Color::new(0.0, 0.0, 0.0, a);
        if self.white > 0.0 {
            let k = self.white * self.white;
            g.rect(-20.0, -20.0, 360.0, 240.0, Color::new(1.0, 0.97, 0.90, k));
        }
        if self.black > 0.0 {
            g.rect(-20.0, -20.0, 360.0, 240.0, ink(self.black));
        }
        if self.paused {
            g.rect(-20.0, -20.0, 360.0, 240.0, ink(0.6));
            g.banner("PAUSED", 160.0, 86.0, 17.0, GOLD);
            g.text("P RESUME   M SOUND ON/OFF", 160.0, 114.0, 5.0, 0.5, PALE);
        }
        set_default_camera();
    }

    fn shake_offset(&self) -> Vec2 {
        let a = self.time * 60.0;
        vec2(a.sin(), (a * 1.7).cos()) * self.shake * 0.35
    }

    // -----------------------------------------------------------------------
    // The world
    // -----------------------------------------------------------------------

    fn draw_world(&self, g: &Gfx) {
        self.draw_deck(g);
        g.to_screen(self.shake_offset());
        clear_background(BLACK);
        g.draw_space(self.camera_x.max(0.0));
        self.draw_dust(g);

        let burning = matches!(self.mode, Mode::Escape | Mode::Triumph);
        let front = burning.then_some(self.front);
        // The deck glows dully once the core is gone.
        let beat = 0.5 + 0.5 * (self.time * 7.0).sin();
        let heat = match self.mode {
            Mode::Escape => Color::new(0.74, 0.34, 0.28, 0.55 + 0.25 * beat),
            Mode::Triumph => Color::new(0.50, 0.17, 0.12, 0.8),
            _ => Color::new(1.0, 1.0, 1.0, 0.0),
        };
        let shake = self.shake_offset();
        g.show_layer(g.snap(self.camera_x), front, self.time, heat, shake);

        let ox = g.snap(self.camera_x);
        self.draw_gap_marks(g, ox);
        self.particles_below(g, ox);
        for d in &self.drones {
            self.draw_drone(g, d, ox);
        }
        for e in &self.enemies {
            if e.kind != EnemyKind::Parked {
                self.draw_flyer(g, e, ox);
            }
        }
        for p in &self.projectiles {
            self.draw_bolt(g, p, ox);
        }
        for p in &self.enemy_shots {
            self.draw_plasma(g, p, ox);
        }
        self.particles.draw(g, ox);
        if !matches!(self.mode, Mode::Title | Mode::GameOver) {
            self.draw_manta(g, ox);
        }

        g.to_screen(Vec2::ZERO);
        match self.mode {
            Mode::Title => self.draw_title(g),
            Mode::GameOver => {
                self.draw_hud(g);
                self.draw_game_over(g);
            }
            Mode::Approach => {
                self.draw_hud(g);
                self.draw_name(g);
            }
            Mode::Triumph => {
                self.draw_hud(g);
                self.draw_tally(g);
            }
            _ => self.draw_hud(g),
        }
    }

    /// The hull and everything on it, in a layer of its own.
    fn draw_deck(&self, g: &Gfx) {
        let ox = g.snap(self.camera_x);
        let plan = &self.level.plan;
        let seen = |x: f32| (-26.0..=SCREEN_W + 26.0).contains(&(x - ox));
        g.to_layer(self.shake_offset());
        g.draw_hull(ox);

        for (i, pool) in plan.pools.iter().enumerate() {
            // Whatever is floating there makes the rings.
            let source = self.level.targets.iter().find(|t| t.pool == Some(i));
            let at = source.map_or(Vec2::ZERO, |t| self.bob(t) - vec2(pool.x, pool.y));
            g.draw_pool(pool, ox, self.time, at, self.ripples[i]);
        }
        self.draw_runway_lights(g, ox);
        for s in self.scorches.iter().filter(|s| seen(s.x)) {
            let half = Vec2::splat(s.size) * (0.7 + 0.3 * (s.age * 9.0).min(1.0));
            let soot = Color::new(0.03, 0.025, 0.03, 0.88);
            g.paint(Fx::Scorch, s.x - ox, s.y, half, s.angle, soot);
            // Embers in the middle, cooling.
            let hot = (1.0 - s.age / 3.5).max(0.0);
            if hot > 0.0 {
                let c = Color::new(1.0, 0.30, 0.05, hot * hot * 0.9);
                g.light_hull(s.x - ox, s.y, s.size * 0.62, c);
            }
        }
        for p in self.level.ports.iter().filter(|p| seen(p.x)) {
            // Something is always lurking down there; it flares before it comes out.
            let idle = 0.22 + 0.13 * (self.time * 2.4 + p.x).sin();
            let charge = if p.charge > 0.0 { 1.0 - p.charge } else { 0.0 };
            let flare = charge * (0.7 + 0.3 * (self.time * 40.0).sin());
            let c = Color::new(1.0, 0.30, 0.06, 1.0);
            g.light_hull(p.x - ox, p.y, 8.5, fade(c, idle + flare));
            g.light_hull(p.x - ox, p.y, 30.0, fade(c, flare * 0.6));
        }

        // Parked fighters sit on their pads, just off the deck.
        for e in self.enemies.iter().filter(|e| e.kind == EnemyKind::Parked) {
            if seen(e.x) {
                let (sprite, pose) = e.look();
                g.shadow(sprite, e.x - ox + 2.0, e.y + 2.6, pose, 0.55, 0.8);
                g.sprite(sprite, e.x - ox, e.y, pose);
            }
        }
        for t in &self.level.targets {
            if !t.destroyed && seen(t.x) {
                self.draw_target(g, t, ox);
            }
        }

        // Shadows of everything in the air.
        for e in &self.enemies {
            if e.kind != EnemyKind::Parked && seen(e.x) {
                let (sprite, pose) = e.look();
                let at = vec2(e.x - ox, e.y) + SHADOW;
                g.shadow(sprite, at.x, at.y, pose, 0.50, 1.6);
            }
        }
        for d in &self.drones {
            let pose = Pose {
                angle: d.spin,
                ..Default::default()
            };
            g.shadow(Sprite::Drone, d.x - ox + 4.0, d.y + 5.0, pose, 0.50, 1.2);
        }
        let shown = !matches!(self.mode, Mode::Title | Mode::GameOver);
        if let Some(behind) = self.manta.trailing().filter(|_| shown) {
            let (sprite, pose) = self.manta.look();
            let up = 0.22 + 0.78 * self.manta.altitude;
            let at = vec2(self.manta.x + behind - ox, self.manta.y) + SHADOW * up;
            let dark = 0.60 * self.shimmer();
            g.shadow(sprite, at.x, at.y, pose, dark, 0.5 + 1.3 * up);
        }

        // Light thrown on the deck.
        for p in &self.projectiles {
            let c = Color::new(0.25, 0.75, 1.0, 0.20);
            g.light_hull(p.x - ox, p.y + 3.0, 15.0, c);
        }
        for p in &self.enemy_shots {
            let c = Color::new(1.0, 0.40, 0.08, 0.34);
            g.light_hull(p.x - ox, p.y + 3.0, 17.0, c);
        }
        self.particles.draw_on_hull(g, ox);
        // A set of plates is needed for the last seconds of an escape: fire lights them all.
        if self.mode == Mode::Escape {
            for i in 0..5 {
                let y = HULL_TOP + 14.0 + i as f32 * 30.0;
                let k = 0.45 + 0.2 * (self.time * (9.0 + i as f32) + i as f32 * 2.0).sin();
                let c = Color::new(1.0, 0.34, 0.06, k);
                g.light_hull(self.front - ox - 12.0, y, 74.0, c);
            }
        }
    }

    /// Where a target is right now. Ducks drift about on the water.
    fn bob(&self, t: &Target) -> Vec2 {
        if t.pool.is_none() {
            return vec2(t.x, t.y);
        }
        let a = self.time * 0.8 + t.phase;
        vec2(t.x + a.sin() * 1.7, t.y + (a * 1.37).cos() * 1.1)
    }

    fn draw_target(&self, g: &Gfx, t: &Target, ox: f32) {
        let at = self.bob(t);
        let (x, y) = (at.x - ox, at.y);
        let mut pose = Pose {
            flash: t.flash,
            ..Default::default()
        };
        if t.pool.is_some() {
            pose.angle = (self.time * 1.25 + t.phase).sin() * 0.055;
        }
        // A chipped fitting trembles.
        let shaken = t.flash * (self.time * 90.0).sin();
        if t.kind == TargetKind::ScrubberBot {
            for side in [-5.2, 5.2] {
                let spin = Pose {
                    angle: self.time * 8.0 * f32::signum(side),
                    ..Default::default()
                };
                g.sprite(Sprite::SpinBrush, x + side, y + 5.4, spin);
            }
        }
        g.sprite(t.sprite(), x + shaken, y, pose);
        if t.kind == TargetKind::ScrubberBot {
            // Its eye looks for the Manta, and the lamp blinks.
            let look = ((self.manta.x - t.x) * 0.05).clamp(-3.0, 3.0);
            let sweep = (self.time * 1.7 + t.phase).sin() * 0.8;
            let red = Color::new(1.0, 0.16, 0.08, 1.0);
            let eye = x + look + sweep + shaken;
            g.light(Fx::Glow, eye, y + 3.7, vec2(4.0, 3.0), 0.0, red);
            g.light(Fx::Glow, eye, y + 3.7, vec2(1.8, 1.5), 0.0, WHITE);
            if (self.time * 1.6 + t.phase).fract() < 0.25 {
                g.light(Fx::Glow, x + 4.5, y - 5.6, Vec2::splat(5.5), 0.0, red);
            }
        }
    }

    fn draw_runway_lights(&self, g: &Gfx, ox: f32) {
        let r = self.level.plan.runway;
        if r.0 - ox > SCREEN_W || r.0 + r.2 < ox {
            return;
        }
        // Asleep until it is time to land, then racing towards the bow.
        let open = self.can_land();
        let n = (r.2 / 10.0) as i32;
        for i in 0..n {
            let chase = (i as f32 - self.time * 16.0).rem_euclid(7.0);
            let k = if open {
                (1.0 - chase / 3.0).max(0.12)
            } else {
                0.16 + 0.05 * (self.time * 2.0 + i as f32).sin()
            };
            let x = r.0 + 5.0 + i as f32 * 10.0 - ox;
            for y in [r.1 + 2.4, r.1 + r.3 - 2.4] {
                let c = if open { LIME } else { GOLD };
                g.paint(
                    Fx::Disc,
                    x,
                    y,
                    Vec2::splat(1.0),
                    0.0,
                    fade(c, 0.35 + 0.65 * k),
                );
                g.light_hull(x, y, 3.0 + 6.0 * k, fade(c, k * 0.9));
            }
        }
    }

    /// Specks close to us, streaking past as we speed up. Only seen in open space.
    fn draw_dust(&self, g: &Gfx) {
        let speed = match self.mode {
            Mode::Title | Mode::GameOver => 0.0,
            Mode::Triumph => 60.0,
            _ => self.manta.speed.abs(),
        };
        for i in 0..38 {
            let k = i as f32;
            let depth = 0.35 + 0.65 * (k * 0.618).fract();
            let x = (k * 83.7 - self.camera_x * depth).rem_euclid(SCREEN_W + 40.0) - 20.0;
            let y = (k * 47.3).rem_euclid(SCREEN_H);
            let long = 0.35 + speed * depth * 0.018;
            let c = Color::new(0.62, 0.74, 0.92, 0.16 + 0.30 * depth);
            g.light(Fx::Streak, x, y, vec2(long + 0.4, 0.45), 0.0, c);
        }
    }

    /// Arrows either side of a slit that is too narrow to fly through flat.
    fn draw_gap_marks(&self, g: &Gfx, ox: f32) {
        if self.mode == Mode::Title {
            return;
        }
        for &(x, y) in &self.level.plan.narrow {
            let x = x + 8.0 - ox;
            if !(-40.0..=SCREEN_W + 40.0).contains(&x) {
                continue;
            }
            let march = (self.time * 1.6).fract();
            for i in 0..3 {
                let k = ((i as f32 + march) / 3.0).fract();
                let a = (k * PI).sin();
                let off = 34.0 - k * 20.0;
                for side in [-1.0, 1.0] {
                    let c = fade(GOLD, a);
                    let s = if side < 0.0 { ">" } else { "<" };
                    g.text(
                        s,
                        x + side * off + 0.6,
                        y - 2.6 + 0.6,
                        6.0,
                        0.5,
                        fade(BLACK, a * 0.6),
                    );
                    g.text(s, x + side * off, y - 2.6, 6.0, 0.5, c);
                }
            }
        }
    }

    fn particles_below(&self, g: &Gfx, ox: f32) {
        // The glare at the edge of the fire.
        if self.mode == Mode::Escape {
            let x = self.front - ox;
            for i in 0..6 {
                let y = HULL_TOP + 10.0 + i as f32 * 26.0;
                let k = 0.30 + 0.12 * (self.time * (11.0 + i as f32 * 1.3)).sin();
                let c = Color::new(1.0, 0.38, 0.08, k);
                g.light(Fx::Glow, x + 6.0, y, vec2(46.0, 34.0), 0.0, c);
            }
        }
    }

    // -----------------------------------------------------------------------
    // Things in flight
    // -----------------------------------------------------------------------

    /// A jet of flame streaming back from a nozzle. `way` is the direction of travel.
    fn jet(&self, g: &Gfx, at: Vec2, way: Vec2, long: f32, wide: f32, seed: f32) {
        let flick = 0.90 + 0.10 * (self.time * 47.0 + seed).sin() * (self.time * 31.0 + seed).cos();
        let long = long * flick;
        let angle = way.y.atan2(way.x);
        let mid = |k: f32| at - way * long * k;
        let (a, b) = (mid(0.92), mid(0.52));
        let orange = Color::new(1.0, 0.42, 0.10, 0.95);
        let white = Color::new(1.0, 0.93, 0.75, 1.0);
        // Over a pale hull light alone would not show, so lay down some colour first.
        g.paint(
            Fx::Flame,
            a.x,
            a.y,
            vec2(long, wide * 1.25),
            angle,
            fade(orange, 0.75),
        );
        g.light(Fx::Flame, a.x, a.y, vec2(long, wide * 1.3), angle, orange);
        g.light(
            Fx::Flame,
            b.x,
            b.y,
            vec2(long * 0.55, wide * 0.7),
            angle,
            white,
        );
        g.light(
            Fx::Glow,
            at.x,
            at.y,
            Vec2::splat(wide * 2.6),
            0.0,
            fade(orange, 0.5),
        );
    }

    fn draw_flyer(&self, g: &Gfx, e: &Enemy, ox: f32) {
        let x = e.x - ox;
        if !(-26.0..=SCREEN_W + 26.0).contains(&x) {
            return;
        }
        let (sprite, pose) = e.look();
        if e.kind == EnemyKind::Fighter {
            let way = Vec2::from_angle(pose.angle) * e.vx.signum();
            self.jet(g, vec2(x, e.y) - way * 7.6, way, 5.5, 1.9, e.x);
        } else {
            let way = Vec2::from_angle(pose.angle);
            for side in [-1.7, 1.7] {
                let at = vec2(x, e.y) - way * 7.4 + way.perp() * side;
                self.jet(g, at, way, 6.0, 1.6, side);
            }
        }
        g.sprite(sprite, x, e.y, pose);
        if e.kind == EnemyKind::Elite {
            let way = Vec2::from_angle(pose.angle);
            let k = 0.35 + 0.25 * (self.time * 9.0).sin();
            let c = Color::new(1.0, 0.85, 0.25, k);
            let at = vec2(x, e.y) + way * 1.6;
            g.light(Fx::Glow, at.x, at.y, Vec2::splat(9.0), 0.0, c);
        }
    }

    fn draw_drone(&self, g: &Gfx, d: &Drone, ox: f32) {
        let x = d.x - ox;
        // Swells up out of the drain, and flickers when it is about to go.
        let born = ((7.0 - d.life) * 3.5).clamp(0.0, 1.0);
        let dying = d.life < 1.6 && (self.time * 11.0) as i32 % 2 == 0;
        let pose = Pose {
            angle: d.spin,
            scale: 0.4 + 0.6 * born,
            flash: if dying { 0.65 } else { 0.0 },
            ..Default::default()
        };
        g.sprite(Sprite::Drone, x, d.y, pose);
        let k = 0.55 + 0.35 * (self.time * 12.0).sin();
        let c = Color::new(1.0, 0.42, 0.08, k);
        g.light(Fx::Glow, x, d.y, Vec2::splat(9.0), 0.0, c);
    }

    fn draw_bolt(&self, g: &Gfx, p: &Projectile, ox: f32) {
        let x = p.x - ox;
        let edge = Color::new(0.0, 0.05, 0.22, 0.75);
        g.paint(Fx::Streak, x, p.y, vec2(9.5, 2.9), 0.0, edge);
        g.paint(
            Fx::Streak,
            x,
            p.y,
            vec2(8.0, 2.2),
            0.0,
            Color::new(0.10, 0.62, 1.0, 1.0),
        );
        g.light(
            Fx::Glow,
            x,
            p.y,
            vec2(9.0, 4.0),
            0.0,
            Color::new(0.15, 0.6, 1.0, 0.7),
        );
        g.light(Fx::Streak, x, p.y, vec2(6.0, 1.4), 0.0, WHITE);
        g.light(Fx::Streak, x, p.y, vec2(6.0, 1.4), 0.0, WHITE);
    }

    fn draw_plasma(&self, g: &Gfx, p: &Projectile, ox: f32) {
        let x = p.x - ox;
        let k = 1.0 + 0.12 * (self.time * 30.0 + p.x).sin();
        let trail = vec2(p.vx, p.vy).normalize_or_zero();
        let angle = trail.y.atan2(trail.x);
        let ember = Color::new(1.0, 0.35, 0.05, 0.75);
        g.paint(
            Fx::Flame,
            x - trail.x * 4.5,
            p.y - trail.y * 4.5,
            vec2(5.5, 2.4),
            angle,
            ember,
        );
        g.paint(
            Fx::Disc,
            x,
            p.y,
            Vec2::splat(3.1 * k),
            0.0,
            Color::new(0.10, 0.01, 0.0, 0.85),
        );
        g.paint(
            Fx::Disc,
            x,
            p.y,
            Vec2::splat(2.4 * k),
            0.0,
            Color::new(1.0, 0.33, 0.03, 1.0),
        );
        g.paint(
            Fx::Disc,
            x,
            p.y,
            Vec2::splat(1.25),
            0.0,
            Color::new(1.0, 0.95, 0.70, 1.0),
        );
        g.light(
            Fx::Glow,
            x,
            p.y,
            Vec2::splat(8.0 * k),
            0.0,
            Color::new(1.0, 0.35, 0.05, 0.7),
        );
    }

    /// How solid the Manta looks. It flickers while nothing can touch it.
    fn shimmer(&self) -> f32 {
        let m = &self.manta;
        let faint = m.invuln > 0.0 && m.turning <= 0.0 && (self.time * 14.0) as i32 % 2 == 0;
        if faint && self.mode != Mode::Triumph {
            0.45
        } else {
            1.0
        }
    }

    fn draw_manta(&self, g: &Gfx, ox: f32) {
        let m = &self.manta;
        let Some(behind) = m.trailing() else { return };
        let (x, y) = (m.x + behind - ox, m.y);
        let (sprite, mut pose) = m.look();
        // Untouchable for a moment: shimmer rather than vanish.
        let turning = m.turning > 0.0;
        pose.alpha = self.shimmer();
        let push = (m.speed.abs() / 185.0).min(1.0);
        let facing = if pose.flip_x { -1.0 } else { 1.0 };
        let (sin, cos) = {
            let mut a = m.roll;
            if turning {
                a = 0.0;
            }
            a.sin_cos()
        };
        let way = vec2(facing, 0.0);
        if m.altitude > 0.05 {
            for side in [-2.4, 2.4] {
                // The nozzles go round with the ship.
                let at = vec2(x - facing * 9.0 * pose.stretch, y + side * cos - 0.7 * sin);
                let long = (3.5 + 6.5 * push) * pose.stretch * pose.alpha;
                self.jet(g, at, way, long, 1.55, side);
            }
        }
        g.sprite(sprite, x, y, pose);
        // Muzzle flash.
        if let Some(p) = self.projectiles.iter().rev().find(|p| p.life > 0.865) {
            let at = vec2(p.x - ox - p.vx * (0.9 - p.life), y);
            let c = Color::new(0.45, 0.85, 1.0, 0.9);
            for side in [-2.7, 2.7] {
                g.light(Fx::Glow, at.x, at.y + side, vec2(7.0, 4.0), 0.0, c);
            }
        }
    }

    // -----------------------------------------------------------------------
    // Readouts
    // -----------------------------------------------------------------------

    fn draw_hud(&self, g: &Gfx) {
        g.text(&format!("{:06}", self.score), 7.0, 5.0, 7.4, 0.0, WHITE);
        g.text(&format!("{:06}", self.hi), 313.0, 5.0, 7.4, 1.0, GOLD);
        g.text("HI", 265.0, 5.0, 7.4, 1.0, fade(GOLD, 0.6));
        for i in 0..self.manta.lives.min(8) {
            let pose = Pose {
                angle: -PI / 2.0,
                scale: 0.33,
                ..Default::default()
            };
            g.sprite(Sprite::Life, 60.0 + i as f32 * 9.0, 9.0, pose);
        }
        g.text(self.level.plan.theme.name, 172.0, 6.0, 5.6, 0.5, PALE);

        if self.mode == Mode::Escape {
            self.draw_chase(g);
        } else {
            let left = self.targets_left();
            let c = if left <= 3 { GOLD } else { PALE };
            g.text("TARGETS", 7.0, 189.0, 5.2, 0.0, DIM);
            g.text(&format!("{left:02}"), 43.0, 188.0, 6.6, 0.0, c);
        }
        self.draw_map(g);
        if self.debug {
            let m = &self.manta;
            let line = format!(
                "X{:.0} Y{:.0} V{:.0} E{} D{} TENSION {:.2}",
                m.x,
                m.y,
                m.speed,
                self.enemies.len(),
                self.drones.len(),
                self.tension
            );
            g.text(&line, 7.0, 16.0, 4.6, 0.0, LIME);
        }
    }

    /// The whole ship along the bottom: what is left to hit, and where we are.
    fn draw_map(&self, g: &Gfx) {
        let plan = &self.level.plan;
        let (x0, w, y) = (74.0, 238.0, 192.0);
        let (from, to) = (plan.stern() - 60.0, plan.bow() + 60.0);
        let at = |x: f32| x0 + ((x - from) / (to - from)).clamp(0.0, 1.0) * w;
        let hull = plan.theme.hull;
        let body = Color::new(
            hull.r * 0.38 + 0.19,
            hull.g * 0.38 + 0.20,
            hull.b * 0.38 + 0.23,
            0.9,
        );
        let burning = matches!(self.mode, Mode::Escape | Mode::Triumph);
        for s in &plan.sections {
            let end = if burning { s.x1.min(self.front) } else { s.x1 };
            if end > s.x0 {
                g.rect(at(s.x0), y - 2.2, at(end) - at(s.x0), 4.4, body);
            }
        }
        // The bites taken out of it.
        let space = Color::new(0.01, 0.01, 0.03, 1.0);
        for &(a, b, inner, top) in &plan.notches {
            let k = 4.4 / (HULL_BOTTOM - HULL_TOP);
            let inner = y - 2.2 + (inner - HULL_TOP) * k;
            let (from, tall) = if top {
                (y - 2.3, inner - y + 2.3)
            } else {
                (inner, y + 2.3 - inner)
            };
            g.rect(at(a), from, at(b) - at(a), tall, space);
        }
        for h in &plan.holes {
            g.rect(at(h.0), y - 0.7, at(h.0 + h.2) - at(h.0), 1.4, space);
        }
        for h in plan
            .gantries
            .iter()
            .filter(|h| !burning || h.1 < self.front)
        {
            g.rect(at(h.0), y - 0.6, at(h.1) - at(h.0), 1.2, body);
        }
        for wall in &plan.walls {
            if !burning || wall.0 < self.front {
                let k = 4.4 / (HULL_BOTTOM - HULL_TOP);
                let top = y - 2.2 + (wall.1 - HULL_TOP) * k;
                g.rect(
                    at(wall.0),
                    top,
                    1.1,
                    wall.3 * k,
                    Color::new(0.02, 0.02, 0.05, 0.9),
                );
            }
        }
        for t in self.level.targets.iter().filter(|t| !t.destroyed) {
            g.paint(Fx::Disc, at(t.x), y, Vec2::splat(1.15), 0.0, GOLD);
        }
        let r = plan.runway;
        let ready = self.can_land() && (self.time * 5.0).fract() < 0.6;
        let strip = if ready {
            LIME
        } else {
            Color::new(0.02, 0.02, 0.05, 0.9)
        };
        g.rect(at(r.0), y - 1.0, at(r.0 + r.2) - at(r.0), 2.0, strip);
        if burning {
            let c = Color::new(1.0, 0.45, 0.10, 1.0);
            g.light(Fx::Glow, at(self.front), y, vec2(6.0, 6.0), 0.0, c);
            g.light(Fx::Glow, at(self.front), y, vec2(3.0, 5.0), 0.0, WHITE);
        }
        if self.mode != Mode::GameOver {
            let x = at(self.manta.x);
            let s = if self.manta.facing > 0.0 { ">" } else { "<" };
            g.text(s, x, y - 7.6, 4.2, 0.5, CYAN);
            g.rect(x - 0.35, y - 3.4, 0.7, 6.8, CYAN);
        }
    }

    /// How close the fire is.
    fn draw_chase(&self, g: &Gfx) {
        let k = 1.0 - ((self.front - self.manta.x) / 170.0).clamp(0.0, 1.0);
        let c = if k > 0.6 && (self.time * 9.0).fract() < 0.5 {
            WHITE
        } else {
            WARN
        };
        g.text("FIRE", 7.0, 189.0, 5.2, 0.0, c);
        g.rect(28.0, 189.0, 38.0, 5.2, Color::new(0.20, 0.06, 0.03, 0.9));
        g.rect(28.8, 189.8, 36.4 * k, 3.6, c);
    }

    fn draw_messages(&self, g: &Gfx) {
        if self.mode == Mode::Surface && !self.can_land() {
            let m = &self.manta;
            let near = |&(x, _): &(f32, f32)| {
                let away = (x + 8.0 - m.x) * m.facing;
                (-6.0..200.0).contains(&away)
            };
            if self.level.plan.narrow.iter().any(near) && !m.edge_on {
                let k = 0.55 + 0.45 * (self.time * 9.0).sin();
                let c = Color::new(1.0, 0.80 + 0.2 * k, 0.16 + 0.7 * k, 1.0);
                g.label("NARROW GAP: LINE UP, THEN HOLD SHIFT", 160.0, 168.0, 5.4, c);
            }
        }
        if self.landing_progress > 0.0 && self.mode == Mode::Surface {
            let k = (self.landing_progress / LANDING_TIME).min(1.0);
            g.rect(119.0, 136.0, 82.0, 6.0, Color::new(0.02, 0.02, 0.05, 0.8));
            g.rect(120.0, 137.0, 80.0 * k, 4.0, LIME);
        }
        let Some(m) = &self.message else { return };
        // Arrive large and settle; leave by fading.
        let settle = (m.age * 7.0).min(1.0);
        let size = 13.0 + 9.0 * (1.0 - settle).powi(2);
        let leave = ((m.life - m.age) * 4.0).clamp(0.0, 1.0);
        let urgent = m.life.is_infinite();
        let blink = !urgent || m.age < 1.0 || (m.age * 2.4).fract() < 0.72;
        if blink {
            let y = 36.0;
            g.banner(
                m.text,
                160.0,
                y - size * 0.5 + 6.5,
                size,
                fade(GOLD, settle * leave),
            );
        }
        if urgent && self.landing_progress <= 0.0 {
            // Point the way.
            let way = self.level.plan.runway.0 + 95.0 - self.manta.x;
            if way.abs() > 150.0 {
                let (s, x) = if way > 0.0 { (">", 300.0) } else { ("<", 20.0) };
                for i in 0..3 {
                    let k = (self.time * 2.2 - i as f32 * 0.22).rem_euclid(1.0);
                    let dx = i as f32 * 8.0 * way.signum() - 8.0;
                    g.text(s, x + dx, 95.0, 10.0, 0.5, fade(LIME, 1.0 - k));
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Screens
    // -----------------------------------------------------------------------

    /// Dark at the top and bottom, so that words can be read over the ship.
    fn dim(&self, g: &Gfx, a: f32) {
        g.rect(-20.0, -20.0, 360.0, 240.0, Color::new(0.01, 0.01, 0.04, a));
    }

    fn draw_title(&self, g: &Gfx) {
        self.dim(g, 0.46);
        let sway = (self.time * 0.9).sin() * 1.2;
        g.draw_logo(160.0, 52.0 + sway, 224.0, 1.0);
        let k = 0.55 + 0.45 * (self.time * 4.2).sin();
        g.label(
            "PRESS SPACE TO LAUNCH",
            160.0,
            98.0,
            7.6,
            fade(WHITE, 0.45 + 0.55 * k),
        );

        let rows = [
            ("< >", "THROTTLE. PULL BACK TO TURN ROUND"),
            ("^ _", "MOVE ACROSS THE HULL"),
            ("SPACE", "FIRE"),
            ("SHIFT", "ROLL EDGE-ON TO FIT NARROW GAPS"),
        ];
        g.rect(38.0, 117.0, 244.0, 50.0, Color::new(0.01, 0.01, 0.04, 0.60));
        for (i, (key, does)) in rows.iter().enumerate() {
            let y = 124.0 + i as f32 * 10.6;
            g.text(key, 86.0, y, 4.8, 1.0, GOLD);
            g.text(does, 95.0, y, 4.8, 0.0, PALE);
        }
        g.text("P PAUSE   M SOUND ON/OFF", 160.0, 176.0, 4.2, 0.5, DIM);
        if self.hi > 0 {
            g.text(&format!("HI {:06}", self.hi), 160.0, 8.0, 6.4, 0.5, GOLD);
        }
    }

    fn draw_name(&self, g: &Gfx) {
        let t = self.mode_time;
        let a = (t * 3.0).min(1.0) * ((self.handover() - 0.35) * 2.6).clamp(0.0, 1.0);
        let plan = &self.level.plan;
        let slide = 26.0 * (1.0 - (t * 2.2).min(1.0)).powi(3);
        let line = format!("DREADNOUGHT {} OF {}", plan.index + 1, theme::THEMES.len());
        g.text(&line, 160.0 - slide, 34.0, 6.2, 0.5, fade(PALE, a));
        g.banner(plan.theme.name, 160.0 + slide, 45.0, 15.0, fade(GOLD, a));
        let w = text_width(plan.theme.name, 15.0) * (t * 1.6).min(1.0);
        g.rect(160.0 - w * 0.5, 66.0, w, 1.0, fade(GOLD, a * 0.8));
        let n = format!("{} TARGETS", self.level.targets.len());
        g.text(&n, 160.0 - slide, 71.0, 5.6, 0.5, fade(PALE, a));
    }

    fn draw_game_over(&self, g: &Gfx) {
        let k = ((self.mode_time - 0.9) * 1.6).clamp(0.0, 1.0);
        self.dim(g, 0.62 * k);
        let drop = 30.0 * (1.0 - k).powi(2);
        g.banner("GAME OVER", 160.0, 66.0 - drop, 22.0, fade(WARN, k));
        let line = format!("SCORE {:06}", self.score);
        g.text(&line, 160.0, 102.0, 8.0, 0.5, fade(WHITE, k));
        if self.score > 0 && self.score >= self.hi {
            g.text("A NEW HIGH SCORE", 160.0, 116.0, 5.6, 0.5, fade(GOLD, k));
        }
        if self.mode_time > 1.8 && (self.time * 1.8).fract() < 0.7 {
            g.text("PRESS SPACE TO TRY AGAIN", 160.0, 134.0, 6.0, 0.5, PALE);
        }
    }

    fn draw_tally(&self, g: &Gfx) {
        let t = self.mode_time - 2.2;
        if t < 0.0 {
            return;
        }
        let show = |from: f32| ((t - from) * 5.0).clamp(0.0, 1.0);
        let y = 62.0;
        g.banner(
            "DREADNOUGHT DESTROYED",
            160.0,
            y,
            12.5,
            fade(GOLD, show(0.0)),
        );
        let rows = [
            ("FUEL RODS", format!("{} X 500", self.rods_pulled), 0.5),
            ("ESCAPE BONUS", "2000".to_string(), 0.9),
        ];
        for (i, (name, value, from)) in rows.iter().enumerate() {
            let y = y + 28.0 + i as f32 * 13.0;
            g.text(name, 152.0, y, 6.4, 1.0, fade(PALE, show(*from)));
            g.text(value, 168.0, y, 6.4, 0.0, fade(WHITE, show(*from)));
        }
    }

    /// Inside: rods in their tank, a clock, and a marker to stop in the green.
    fn draw_reactor(&self, g: &Gfx) {
        g.to_screen(self.shake_offset());
        clear_background(BLACK);
        g.draw_room();
        let Some(it) = &self.interior else { return };
        let spent = 1.0 - (it.time_left / REACTOR_TIME).clamp(0.0, 1.0);
        let last = it.time_left < 5.0;
        // The light goes from cold blue to an angry red as time runs out.
        let calm = Color::new(0.12, 0.42, 0.85, 0.30);
        let pulse = (it.time_left.fract() * 1.0).powi(2);
        let k = if last { pulse * 0.55 } else { 0.0 };
        self.dim(g, 0.46);

        // The tank.
        let (tx, ty, tw, th) = (34.0, 47.0, 252.0, 60.0);
        g.rect(
            tx - 3.0,
            ty - 3.0,
            tw + 6.0,
            th + 6.0,
            Color::new(0.05, 0.06, 0.08, 1.0),
        );
        g.rect(
            tx - 2.0,
            ty - 2.0,
            tw + 4.0,
            th + 4.0,
            Color::new(0.32, 0.37, 0.42, 1.0),
        );
        g.rect(tx, ty, tw, th, Color::new(0.004, 0.022, 0.05, 1.0));
        let pitch = tw / CHAMBER_RODS as f32;
        for i in 0..CHAMBER_RODS {
            let x = tx + (i as f32 + 0.5) * pitch;
            let left = i >= it.rods;
            let glow = if left {
                0.55 + 0.12 * (self.time * 3.0 + i as f32).sin()
            } else {
                0.05
            };
            g.rect(
                x - 4.6,
                ty + 4.0,
                9.2,
                th - 8.0,
                Color::new(0.0, 0.008, 0.02, 0.9),
            );
            g.light(
                Fx::Glow,
                x,
                ty + th * 0.52,
                vec2(15.0, 40.0),
                0.0,
                fade(calm, glow * 2.4),
            );
        }
        for i in 0..CHAMBER_RODS {
            let x = tx + (i as f32 + 0.5) * pitch;
            let y = ty + th * 0.55;
            let latest = it.good && i + 1 == it.rods;
            let mut pose = Pose {
                scale: 1.28,
                ..Default::default()
            };
            if i < it.rods {
                if !latest || it.since > 0.5 {
                    continue;
                }
                // Out it comes, faster and faster.
                let up = (it.since / 0.5).powi(2);
                pose.alpha = 1.0 - up * up;
                g.sprite(Sprite::Rod, x, y - up * 38.0, pose);
                let c = Color::new(0.35, 1.0, 0.5, (1.0 - up) * 0.9);
                g.light(Fx::Glow, x, y - up * 34.0, vec2(16.0, 46.0), 0.0, c);
                continue;
            }
            g.sprite(Sprite::Rod, x, y, pose);
            let c = Color::new(
                0.20,
                1.0,
                0.42,
                0.24 + 0.08 * (self.time * 4.0 + i as f32 * 0.8).sin(),
            );
            g.light(Fx::Glow, x, y, vec2(9.0, 30.0), 0.0, c);
        }
        // Reflections on the glass.
        for (x, w) in [(60.0, 13.0), (82.0, 4.0), (214.0, 20.0)] {
            g.light(
                Fx::Streak,
                tx + x,
                ty + th * 0.5,
                vec2(90.0, w * 0.5),
                -1.05,
                Color::new(0.6, 0.8, 1.0, 0.05),
            );
        }

        // A plate over the slot that the rods go up into, with the clock on it.
        g.rect(31.0, 18.0, 258.0, 27.0, Color::new(0.02, 0.025, 0.035, 1.0));
        g.rect(31.6, 18.6, 256.8, 25.8, Color::new(0.30, 0.35, 0.40, 1.0));
        g.rect(32.4, 19.6, 255.4, 24.4, Color::new(0.085, 0.10, 0.13, 1.0));
        let c = if last { WARN } else { LIME };
        g.text("PULL THE FUEL RODS", 37.0, 26.0, 7.0, 0.0, GOLD);
        let big = if last { 11.0 + 3.0 * pulse } else { 11.0 };
        g.text(
            &format!("{:04.1}", it.time_left.max(0.0)),
            283.0,
            23.0,
            big,
            1.0,
            c,
        );
        g.rect(37.0, 38.6, 246.0, 2.6, Color::new(0.0, 0.0, 0.0, 0.7));
        g.rect(37.0, 38.6, 246.0 * (1.0 - spent), 2.6, c);

        // The track and its marker.
        let (sx, sw, sy) = (46.0, 228.0, 130.0);
        g.rect(
            sx - 8.0,
            sy - 9.5,
            sw + 16.0,
            19.0,
            Color::new(0.03, 0.035, 0.05, 0.95),
        );
        g.rect(
            sx - 7.0,
            sy - 8.5,
            sw + 14.0,
            17.0,
            Color::new(0.10, 0.12, 0.16, 1.0),
        );
        g.rect(sx, sy - 5.5, sw, 11.0, Color::new(0.015, 0.02, 0.03, 1.0));
        for i in 0..=20 {
            let h = if i % 5 == 0 { 3.0 } else { 1.6 };
            g.rect(
                sx + sw * i as f32 / 20.0 - 0.25,
                sy + 5.5 - h,
                0.5,
                h,
                fade(DIM, 0.8),
            );
        }
        let (zx, zw) = (sx + (it.zone - it.zone_half) * sw, it.zone_half * 2.0 * sw);
        let zone = Color::new(0.10, 0.75, 0.28, 0.75);
        g.rect(zx, sy - 5.5, zw, 11.0, zone);
        g.light(
            Fx::Glow,
            zx + zw * 0.5,
            sy,
            vec2(zw * 0.9 + 8.0, 15.0),
            0.0,
            fade(LIME, 0.35),
        );
        for x in [zx, zx + zw - 0.7] {
            g.rect(x, sy - 7.5, 0.7, 15.0, LIME);
        }
        let mx = sx + it.cursor * sw;
        g.light(Fx::Glow, mx, sy, vec2(8.0, 17.0), 0.0, fade(CYAN, 0.6));
        g.rect(mx - 1.0, sy - 9.0, 2.0, 18.0, WHITE);

        if it.since < 0.45 {
            let a = 1.0 - it.since / 0.45;
            let (s, c) = if it.good {
                ("PULLED!", LIME)
            } else {
                ("MISSED", WARN)
            };
            g.banner(s, 160.0, 148.0 - 5.0 * (1.0 - a), 9.5, fade(c, a.sqrt()));
        } else {
            let line = "SPACE WHEN THE MARKER IS IN THE GREEN";
            g.label(line, 160.0, 151.0, 5.0, PALE);
        }
        g.text("RODS", 34.0, 174.0, 5.6, 0.0, DIM);
        g.text(&format!("{:02}", it.rods), 58.0, 172.4, 8.0, 0.0, WHITE);
        let bonus = format!("BONUS {}", it.rods * 500);
        g.text(&bonus, 286.0, 173.0, 7.0, 1.0, GOLD);
        if k > 0.0 {
            g.rect(
                -20.0,
                -20.0,
                360.0,
                240.0,
                Color::new(0.75, 0.04, 0.0, k * 0.45),
            );
        }
    }

    fn draw_victory(&self, g: &Gfx) {
        g.to_screen(Vec2::ZERO);
        clear_background(BLACK);
        g.draw_space(self.mode_time * 60.0);
        for i in 0..14 {
            // A fly-past, in formation, for ever.
            let k = i as f32;
            let x = (self.mode_time * 46.0 + k * 34.0).rem_euclid(476.0) - 60.0;
            let y = 164.0 + (k * 1.9).sin() * 12.0 + (self.time * 1.3 + k).sin() * 3.0;
            let roll = if i % 3 == 0 {
                self.time * 2.0 + k
            } else {
                0.12 * (self.time + k).sin()
            };
            let (sprite, flip_y) = manta_frame(roll);
            for side in [-2.4, 2.4] {
                let at = vec2(x - 9.0, y + side * roll.cos() - 0.7 * roll.sin());
                self.jet(g, at, Vec2::X, 9.0, 1.55, k + side);
            }
            let pose = Pose {
                flip_y,
                ..Default::default()
            };
            g.sprite(sprite, x, y, pose);
        }
        g.draw_logo(160.0, 38.0, 150.0, 1.0);
        g.banner("ALL FIFTEEN FLUSHED", 160.0, 74.0, 15.0, GOLD);
        g.text("THE GALAXY IS SPOTLESS", 160.0, 98.0, 6.4, 0.5, PALE);
        let line = format!("FINAL SCORE {:06}", self.score);
        g.text(&line, 160.0, 114.0, 8.0, 0.5, WHITE);
        if (self.time * 1.8).fract() < 0.7 {
            g.text("PRESS SPACE", 160.0, 134.0, 6.0, 0.5, PALE);
        }
    }
}
