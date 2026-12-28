//! Paints whole dreadnoughts to pictures, without opening a window.
//!
//! `cargo run --release --example hull_sheet -- out_dir 3 0 1 2` paints ships 0, 1 and 2 at three
//! pixels per unit, each cut into rows.

use macroquad::prelude::*;
use std::time::Instant;
use urinium::game::{hull, levels};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = args.first().map_or(".", |s| s.as_str());
    let scale: f32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(3.0);
    for index in args.iter().skip(2).filter_map(|s| s.parse().ok()) {
        let l = levels::build(index);
        let t = Instant::now();
        let n = hull::strips(&l);
        let per_row = 10;
        let rows = n.div_ceil(per_row);
        let (sw, sh) = (
            (hull::STRIP * scale) as usize,
            (hull::HEIGHT * scale) as usize,
        );
        let mut img =
            Image::gen_image_color((sw * per_row) as u16, (sh * rows) as u16, l.theme.space);
        for i in 0..n {
            let s = hull::paint(&l, i, scale);
            for y in 0..s.h.min(sh) {
                for x in 0..s.w.min(sw) {
                    let c = &s.rgba[(y * s.w + x) * 4..][..4];
                    let a = 1.0 - c[3] as f32 / 255.0;
                    let v = |k: usize, sp: f32| c[k] as f32 / 255.0 + sp * a;
                    let sp = l.theme.space;
                    img.set_pixel(
                        ((i % per_row) * sw + x) as u32,
                        ((rows - 1 - i / per_row) * sh + sh - 1 - y) as u32,
                        Color::new(v(0, sp.r), v(1, sp.g), v(2, sp.b), 1.0),
                    );
                }
            }
        }
        let ms = t.elapsed().as_secs_f32() * 1000.0;
        println!(
            "{index} {}: {:.0} long, {n} strips, {ms:.0} ms",
            l.theme.name, l.length
        );
        img.export_png(&format!("{dir}/hull{index:02}.png"));
    }
}
