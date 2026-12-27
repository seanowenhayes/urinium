//! Per-dreadnought themes.
//!
//! The original had fifteen carriers, each named after a metal. Urinium keeps
//! fifteen, each themed after a different bathroom fixture/colour. This data is
//! used by the scrolling game to colour each hull.

use macroquad::prelude::Color;

/// A dreadnought's colour scheme and name.
#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub name: &'static str,
    /// Main hull colour.
    pub hull: Color,
    /// Secondary hull / panel colour.
    pub hull_dark: Color,
    /// Trim / highlight colour.
    pub accent: Color,
    /// Space background behind the hull.
    pub space: Color,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0)
}

const fn theme(
    name: &'static str,
    hull: (u8, u8, u8),
    hull_dark: (u8, u8, u8),
    accent: (u8, u8, u8),
    space: (u8, u8, u8),
) -> Theme {
    Theme {
        name,
        hull: rgb(hull.0, hull.1, hull.2),
        hull_dark: rgb(hull_dark.0, hull_dark.1, hull_dark.2),
        accent: rgb(accent.0, accent.1, accent.2),
        space: rgb(space.0, space.1, space.2),
    }
}

/// All fifteen dreadnoughts, in play order.
pub const THEMES: [Theme; 15] = [
    theme(
        "PORCELAIN THRONE",
        (0xF0, 0xF0, 0xF5),
        (0xD0, 0xD0, 0xD8),
        (0xFF, 0xD7, 0x00),
        (0x10, 0x10, 0x20),
    ),
    theme(
        "AVOCADO BOWL",
        (0x6B, 0x8E, 0x23),
        (0x4A, 0x6B, 0x1A),
        (0xFF, 0xA5, 0x00),
        (0x0A, 0x15, 0x05),
    ),
    theme(
        "HARVEST GOLD",
        (0xDA, 0xA5, 0x20),
        (0xA8, 0x7D, 0x18),
        (0x8B, 0x45, 0x13),
        (0x1A, 0x10, 0x05),
    ),
    theme(
        "PINK PALACE",
        (0xFF, 0xB6, 0xC1),
        (0xDB, 0x70, 0x93),
        (0xFF, 0xFF, 0xFF),
        (0x20, 0x0A, 0x10),
    ),
    theme(
        "BABY BLUE BOWL",
        (0x87, 0xCE, 0xEB),
        (0x5D, 0xA0, 0xC0),
        (0xFF, 0xFF, 0xE0),
        (0x05, 0x10, 0x18),
    ),
    theme(
        "CHOCOLATE THUNDER",
        (0x4B, 0x2A, 0x1A),
        (0x2D, 0x1A, 0x0F),
        (0xD2, 0x69, 0x1E),
        (0x0A, 0x05, 0x03),
    ),
    theme(
        "SEAFOAM SEAT",
        (0x98, 0xFB, 0x98),
        (0x6B, 0xB8, 0x6B),
        (0xFF, 0xFF, 0x00),
        (0x05, 0x10, 0x08),
    ),
    theme(
        "CORAL COMMODE",
        (0xFF, 0x7F, 0x50),
        (0xCD, 0x5C, 0x3C),
        (0xFF, 0xFF, 0x00),
        (0x18, 0x08, 0x05),
    ),
    theme(
        "MINTY FRESH",
        (0x98, 0xFF, 0x98),
        (0x60, 0xC0, 0x60),
        (0x00, 0xFF, 0xFF),
        (0x05, 0x10, 0x05),
    ),
    theme(
        "SUNSHINE SITTER",
        (0xFF, 0xFF, 0x00),
        (0xCC, 0xCC, 0x00),
        (0x00, 0x00, 0x00),
        (0x15, 0x15, 0x00),
    ),
    theme(
        "COPPER CRAPPER",
        (0xB8, 0x73, 0x33),
        (0x5C, 0x39, 0x19),
        (0xFF, 0xD7, 0x00),
        (0x18, 0x0C, 0x06),
    ),
    theme(
        "IVORY TOWER",
        (0xFF, 0xFF, 0xF0),
        (0xE0, 0xE0, 0xD0),
        (0x00, 0x00, 0xFF),
        (0x10, 0x10, 0x10),
    ),
    theme(
        "CRIMSON CAN",
        (0x8B, 0x00, 0x00),
        (0x50, 0x00, 0x00),
        (0xFF, 0xFF, 0x00),
        (0x10, 0x00, 0x00),
    ),
    theme(
        "OLIVE OASIS",
        (0x55, 0x6B, 0x2F),
        (0x3A, 0x4A, 0x1F),
        (0xFF, 0xD7, 0x00),
        (0x05, 0x08, 0x00),
    ),
    theme(
        "OBSIDIAN OVAL",
        (0x1C, 0x1C, 0x1C),
        (0x0A, 0x0A, 0x0A),
        (0xFF, 0xD7, 0x00),
        (0x00, 0x00, 0x00),
    ),
];

/// Theme for a level index (wraps around).
pub fn theme_for(index: usize) -> Theme {
    THEMES[index % THEMES.len()]
}
