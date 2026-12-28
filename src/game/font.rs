//! Our own lettering: square, chamfered strokes in the spirit of 1986 score lines.
//!
//! Each letter is one or more lines through points on a grid 4 wide and 6 tall, written as pairs
//! of digits. They are drawn into textures at load time.

use super::sdf::segment2;
use macroquad::prelude::{vec2, Vec2};

/// Advance from one letter to the next, and the height of a capital, both in grid units.
pub const ADVANCE: f32 = 5.7;
pub const CAPITAL: f32 = 6.0;
/// Clear space round a letter in its cell.
pub const PAD: f32 = 1.2;

pub const FIRST: u8 = b' ';
pub const COUNT: usize = 64;

fn strokes(c: char) -> &'static str {
    match c {
        'A' => "06 02 20 42 46|04 44",
        'B' => "03 33 42 41 30 00 06 36 45 44 33",
        'C' => "41 30 10 01 05 16 36 45",
        'D' => "00 30 41 45 36 06 00",
        'E' => "40 00 06 46|03 33",
        'F' => "40 00 06|03 33",
        'G' => "41 30 10 01 05 16 36 45 43 23",
        'H' => "00 06|40 46|03 43",
        'I' => "10 30|20 26|16 36",
        'J' => "40 45 36 16 05 04",
        'K' => "00 06|40 13 46|03 13",
        'L' => "00 06 46",
        'M' => "06 00 23 40 46",
        'N' => "06 00 46 40",
        'O' => "10 30 41 45 36 16 05 01 10",
        'P' => "06 00 30 41 42 33 03",
        'Q' => "10 30 41 45 36 16 05 01 10|24 46",
        'R' => "06 00 30 41 42 33 03|23 46",
        'S' => "41 30 10 01 02 13 33 44 45 36 16 05",
        'T' => "00 40|20 26",
        'U' => "00 05 16 36 45 40",
        'V' => "00 03 26 43 40",
        'W' => "00 06 23 46 40",
        'X' => "00 46|40 06",
        'Y' => "00 23 40|23 26",
        'Z' => "00 40 06 46",
        '0' => "10 30 41 45 36 16 05 01 10|22 24",
        '1' => "11 20 26|16 36",
        '2' => "01 10 30 41 42 06 46",
        '3' => "01 10 30 41 42 33 13|33 44 45 36 16 05",
        '4' => "36 30 04 44",
        '5' => "40 00 03 33 44 45 36 06",
        '6' => "40 10 01 05 16 36 45 44 33 03",
        '7' => "00 40 41 16",
        '8' => "13 02 01 10 30 41 42 33 13 04 05 16 36 45 44 33",
        '9' => "43 13 02 01 10 30 41 45 36 06",
        '-' => "13 33",
        '.' => "26 26",
        ',' => "25 16",
        '!' => "20 24|26 26",
        ':' => "22 22|25 25",
        '\'' => "20 21",
        '/' => "40 06",
        '+' => "13 33|22 24",
        '%' => "40 06|11 11|35 35",
        '?' => "01 10 30 41 42 23 24|26 26",
        '(' => "30 21 25 36",
        ')' => "10 21 25 16",
        // Arrow keys.
        '<' => "43 03|20 03 26",
        '>' => "03 43|20 43 26",
        '^' => "26 20|02 20 42",
        '_' => "20 26|04 26 44",
        _ => "",
    }
}

/// The lines that make up a letter, in grid units.
pub fn lines(c: char) -> Vec<(Vec2, Vec2)> {
    let point = |s: &str| {
        let b = s.as_bytes();
        vec2((b[0] - b'0') as f32, (b[1] - b'0') as f32)
    };
    let mut out = Vec::new();
    for stroke in strokes(c).split('|').filter(|s| !s.is_empty()) {
        let pts: Vec<Vec2> = stroke.split(' ').map(point).collect();
        out.extend(pts.windows(2).map(|w| (w[0], w[1])));
    }
    out
}

pub fn distance(lines: &[(Vec2, Vec2)], p: Vec2) -> f32 {
    lines
        .iter()
        .fold(f32::MAX, |d, &(a, b)| d.min(segment2(p, a, b)))
}

/// Size in pixels of one letter's cell at `scale` pixels per grid unit.
pub fn cell(scale: f32) -> (usize, usize) {
    (
        ((4.0 + PAD * 2.0) * scale) as usize,
        ((6.0 + PAD * 2.0) * scale) as usize,
    )
}

/// Every letter side by side in rows of 16: how much of each pixel is covered.
pub fn sheet(scale: f32) -> (usize, usize, Vec<f32>) {
    let (cw, ch) = cell(scale);
    let (w, h) = (cw * 16, ch * COUNT.div_ceil(16));
    let mut out = vec![0.0; w * h];
    for i in 0..COUNT {
        let lines = lines((FIRST + i as u8) as char);
        if lines.is_empty() {
            continue;
        }
        let (ox, oy) = ((i % 16) * cw, (i / 16) * ch);
        for y in 0..ch {
            for x in 0..cw {
                let p = vec2(x as f32 + 0.5, y as f32 + 0.5) / scale - Vec2::splat(PAD);
                let d = distance(&lines, p) - 0.52;
                out[(oy + y) * w + ox + x] = (0.5 - d * scale).clamp(0.0, 1.0);
            }
        }
    }
    (w, h, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_letter_and_digit_can_be_drawn() {
        for c in ('A'..='Z').chain('0'..='9') {
            assert!(!lines(c).is_empty(), "{c} is missing");
        }
    }
}
