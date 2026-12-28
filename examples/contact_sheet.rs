//! Renders every model to one picture, without opening a window.
//!
//! `cargo run --release --example contact_sheet -- sheet.png 12`

use macroquad::prelude::*;
use std::time::Instant;
use urinium::game::{models::*, sdf::*};

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().unwrap_or("contact_sheet.png".into());
    let scale: f32 = args.next().and_then(|s| s.parse().ok()).unwrap_or(8.0);
    let half = vec2(18.0, 18.0);
    let mut tiles: Vec<Baked> = Vec::new();
    let mut add = |name: &str, b: &dyn Fn() -> Baked| {
        let t = Instant::now();
        tiles.push(b());
        println!("{name:14} {:6.1} ms", t.elapsed().as_secs_f32() * 1000.0);
    };
    let above = |roll: f32| View::Above {
        roll: roll.to_radians(),
    };
    let o = 0.45;
    for roll in [0.0, 30.0, 60.0, 90.0, 135.0, 180.0] {
        add("manta", &|| bake(&Manta, above(roll), half, scale, o));
    }
    let red = Fighter {
        paint: mat(0.70, 0.05, 0.05, 0.5),
        trim: mat(0.9, 0.88, 0.84, 0.4),
    };
    add("fighter", &|| bake(&red, above(0.0), half, scale, o));
    add("fighter", &|| bake(&red, above(25.0), half, scale, o));
    add("elite", &|| bake(&Elite, above(0.0), half, scale, o));
    add("drone", &|| bake(&Drone, above(0.0), half, scale, o));
    add("shard", &|| bake(&Shard(2), above(0.0), half, scale, o));
    add("rod", &|| {
        bake(&Rod, above(0.0), vec2(18.0, 20.0), scale, o)
    });
    add("paper", &|| {
        bake(&ToiletPaper, View::Standing, half, scale, o)
    });
    add("duck", &|| {
        bake(&RubberDuck, View::Standing, half, scale, o)
    });
    add("can", &|| {
        bake(&AirFreshener, View::Standing, half, scale, o)
    });
    add("plunger", &|| {
        bake(&Plunger, View::Standing, half, scale, o)
    });
    add("brush", &|| {
        bake(&ToiletBrush, View::Standing, half, scale, o)
    });
    add("bot", &|| {
        bake(&ScrubberBot, View::Standing, half, scale, o)
    });

    let (tw, th) = ((36.0 * scale) as usize, (40.0 * scale) as usize);
    let (w, h) = (tw * 6, th * 3);
    let mut sheet = Image::gen_image_color(w as u16, h as u16, Color::new(0.74, 0.75, 0.78, 1.0));
    for (i, b) in tiles.iter().enumerate() {
        let (ox, oy) = ((i % 6) * tw, (i / 6) * th);
        for y in 0..b.h.min(th) {
            for x in 0..b.w.min(tw) {
                let (c, n) = (b.color[y * b.w + x], b.normal[y * b.w + x]);
                let a = c[3];
                if a <= 0.001 {
                    continue;
                }
                let m = Mat {
                    color: vec3(c[0], c[1], c[2]) / a,
                    gloss: n[3] / a,
                    glow: n[2] / a,
                };
                let nxy = vec2(n[0], n[1]) / a * 2.0 - Vec2::ONE;
                let n = nxy.extend((1.0 - nxy.length_squared()).max(0.0).sqrt());
                let lit = relight(&m, n, 1.0).clamp(Vec3::ZERO, Vec3::ONE);
                let (px, py) = ((ox + x) as u32, (oy + y) as u32);
                let under = sheet.get_pixel(px, py);
                let c = vec3(under.r, under.g, under.b).lerp(lit, a);
                sheet.set_pixel(px, py, Color::new(c.x, c.y, c.z, 1.0));
            }
        }
    }
    sheet.export_png(&path);
}
