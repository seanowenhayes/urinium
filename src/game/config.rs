//! Game configuration and constants - all tuning parameters
//!
//! Extracted from original C64 Uridium for authentic recreation

use serde::{Deserialize, Serialize};

/// Screen dimensions (C64: 320x200, we scale up)
pub const BASE_WIDTH: f32 = 320.0;
pub const BASE_HEIGHT: f32 = 200.0;
pub const SCALE_FACTOR: f32 = 3.0; // 960x600 default window
pub const WINDOW_WIDTH: f32 = BASE_WIDTH * SCALE_FACTOR;
pub const WINDOW_HEIGHT: f32 = BASE_HEIGHT * SCALE_FACTOR;

/// Fixed timestep for deterministic physics (60Hz)
pub const FIXED_DT: f32 = 1.0 / 60.0;
pub const MAX_FRAME_TIME: f32 = 1.0 / 10.0; // Cap at 10 FPS min

/// Player physics constants (matching C64 original)
pub mod player {
    /// Maximum speed (pixels/frame at 60Hz)
    pub const MAX_SPEED: f32 = 4.0;
    /// Afterburner multiplier
    pub const AFTERBURNER_MULT: f32 = 2.0;
    /// Acceleration per frame
    pub const ACCELERATION: f32 = 0.15;
    /// Deceleration (drag) per frame
    pub const DRAG: f32 = 0.02;
    /// Roll rate (radians/frame)
    pub const ROLL_RATE: f32 = 3.0;
    /// Pitch rate (radians/frame)
    pub const PITCH_RATE: f32 = 2.5;
    /// Barrel roll duration (frames)
    pub const BARREL_ROLL_FRAMES: u32 = 8;
    /// Barrel roll invulnerability frames
    pub const BARREL_ROLL_IFRAMES: u32 = 8;
    /// Retro-rocket deceleration
    pub const RETRO_DECEL: f32 = 0.3;

    /// Fuel consumption per frame (normal flight)
    pub const FUEL_IDLE: f32 = 0.02;
    /// Fuel consumption per frame (afterburner)
    pub const FUEL_AFTERBURNER: f32 = 0.15;
    /// Fuel consumption per frame (retro)
    pub const FUEL_RETRO: f32 = 0.05;
    /// Fuel consumption per frame (barrel roll)
    pub const FUEL_BARREL_ROLL: f32 = 0.5;
    /// Maximum fuel
    pub const MAX_FUEL: f32 = 1000.0;
    /// Fuel gained from fuel pod
    pub const FUEL_POD_REFILL: f32 = 200.0;
    /// Fuel gained from Mastertron dock
    pub const FUEL_MASTERTRON_REFILL: f32 = 1000.0;
}

/// Enemy constants
pub mod enemy {
    /// Skimmer speed
    pub const SKIMMER_SPEED: f32 = 3.5;
    /// Skimmer fire rate (frames)
    pub const SKIMMER_FIRE_RATE: u32 = 60;
    /// Patrol ship speed
    pub const PATROL_SPEED: f32 = 2.0;
    /// Homing mine speed
    pub const MINE_SPEED: f32 = 1.5;
    /// Homing mine turn rate (radians/frame)
    pub const MINE_TURN_RATE: f32 = 1.5;
    /// Reactor mine speed (faster)
    pub const REACTOR_MINE_SPEED: f32 = 2.5;
    /// Reactor mine turn rate
    pub const REACTOR_MINE_TURN_RATE: f32 = 3.0;
    /// Turret rotation speed (radians/frame)
    pub const TURRET_ROTATE_SPEED: f32 = 1.0;
    /// Turret fire rate (frames)
    pub const TURRET_FIRE_RATE: u32 = 90;
}

/// Scoring constants (exact from original)
pub mod scoring {
    pub const SKIMMER_KILL: u32 = 100;
    pub const PATROL_KILL: u32 = 100;
    pub const TURRET_KILL: u32 = 200;
    pub const TOILET_BRUSH: u32 = 500;
    pub const PLUNGER: u32 = 300;
    pub const AIR_FRESHENER: u32 = 200;
    pub const TP_ROLL: u32 = 100;
    pub const RUBBER_DUCK: u32 = 400;
    pub const SCRUBBER_BOT: u32 = 250;
    pub const REACTOR_MINE_KILL: u32 = 200;
    pub const MASTERTRON_DOCK: u32 = 5000;
    pub const DREADNOUGHT_BASE: u32 = 10000; // × dreadnought number
    pub const EXTRA_LIFE_INTERVAL: u32 = 50000;
}

/// Starting lives
pub const STARTING_LIVES: u32 = 3;

/// 3D vertex for dreadnought geometry
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    /// Rotate around Y axis (for dreadnought spinning)
    pub fn rotate_y(self, angle: f32) -> Self {
        let cos = angle.cos();
        let sin = angle.sin();
        Self {
            x: self.x * cos + self.z * sin,
            y: self.y,
            z: -self.x * sin + self.z * cos,
        }
    }

    /// Translate
    pub fn translate(self, dx: f32, dy: f32, dz: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            z: self.z + dz,
        }
    }

    /// Scale uniformly
    pub fn scale(self, s: f32) -> Self {
        Self {
            x: self.x * s,
            y: self.y * s,
            z: self.z * s,
        }
    }
}

/// Triangular face with vertex indices and color index
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Face {
    pub indices: [usize; 3],
    pub color_index: u8, // 0=primary, 1=secondary, 2=accent
}

/// Complete dreadnought 3D geometry
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DreadnoughtGeometry {
    pub vertices: Vec<Vec3>,
    pub faces: Vec<Face>,
}

/// Dreadnought color palette
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DreadnoughtPalette {
    pub hull_primary: [u8; 3],
    pub hull_secondary: [u8; 3],
    pub accent: [u8; 3],
    pub background: [u8; 3],
}

/// Surface detail type
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SurfaceDetailType {
    ToiletBrush,
    Plunger,
    AirFreshener,
    ToiletPaperRoll,
    RubberDuck,
    ScrubberBot,
}

/// Surface detail definition (relative position on hull)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SurfaceDetailDef {
    pub detail_type: SurfaceDetailType,
    pub x: f32, // Normalized 0.0-1.0 along hull length
    pub y: f32, // Normalized 0.0-1.0 across hull width
}

/// Runtime surface detail instance
#[derive(Debug, Clone)]
pub struct SurfaceDetail {
    pub detail_type: SurfaceDetailType,
    pub world_pos: Vec3,      // 3D position on dreadnought
    pub screen_pos: (f32, f32), // Projected 2D position
    pub health: u32,
    pub max_health: u32,
    pub destroyed: bool,
    pub score_value: u32,
}

impl SurfaceDetail {
    pub fn from_def(def: &SurfaceDetailDef, geometry: &DreadnoughtGeometry, _dreadnought_index: usize) -> Self {
        // Map normalized position to actual vertex position
        // For now, place along the top spine of the dreadnought
        let vertex_idx = (def.x * (geometry.vertices.len() / 8) as f32) as usize * 8; // Top center-ish
        let vertex_idx = vertex_idx.min(geometry.vertices.len() - 1);
        let v = &geometry.vertices[vertex_idx];

        // Offset slightly above hull
        let world_pos = Vec3 {
            x: v.x + def.y * 15.0 - 7.5, // Spread across width
            y: v.y + 12.0, // Above hull
            z: v.z,
        };

        let (health, score) = match def.detail_type {
            SurfaceDetailType::ToiletBrush => (2, scoring::TOILET_BRUSH),
            SurfaceDetailType::Plunger => (2, scoring::PLUNGER),
            SurfaceDetailType::AirFreshener => (1, scoring::AIR_FRESHENER),
            SurfaceDetailType::ToiletPaperRoll => (1, scoring::TP_ROLL),
            SurfaceDetailType::RubberDuck => (1, scoring::RUBBER_DUCK),
            SurfaceDetailType::ScrubberBot => (3, scoring::SCRUBBER_BOT),
        };

        Self {
            detail_type: def.detail_type,
            world_pos,
            screen_pos: (0.0, 0.0),
            health,
            max_health: health,
            destroyed: false,
            score_value: score,
        }
    }
}

/// Dreadnought definition
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DreadnoughtConfig {
    pub index: usize,
    pub name: String,
    pub palette: DreadnoughtPalette,
    pub surface_details: u32,
    pub reactor_pods: u32,
    /// Approach phase duration (seconds)
    pub approach_duration: f32,
    /// Surface detail layout (relative positions)
    pub surface_layout: Vec<SurfaceDetailDef>,
    /// Reactor shaft width (narrower = harder)
    pub reactor_shaft_width: f32,
    /// Mine spawn rate in reactor (per second)
    pub reactor_mine_spawn_rate: f32,
    /// 3D geometry (vertices + faces)
    pub geometry: DreadnoughtGeometry,
}

/// Main game configuration
#[derive(Debug, Clone)]
pub struct Config {
    pub dreadnoughts: Vec<DreadnoughtConfig>,
    pub player_start_lives: u32,
}

impl Config {
    pub fn default() -> Self {
        Self {
            dreadnoughts: Self::create_dreadnoughts(),
            player_start_lives: STARTING_LIVES,
        }
    }

    fn create_dreadnoughts() -> Vec<DreadnoughtConfig> {
        use crate::game::rendering::create_dreadnought_geometry;

        vec![
            DreadnoughtConfig {
                index: 0,
                name: "Porcelain Throne".to_string(),
                palette: DreadnoughtPalette {
                    hull_primary: [0xF0, 0xF0, 0xF5], // Porcelain white
                    hull_secondary: [0xD0, 0xD0, 0xD8],
                    accent: [0xFF, 0xD7, 0x00], // Gold trim
                    background: [0x10, 0x10, 0x20],
                },
                surface_details: 18,
                reactor_pods: 6,
                approach_duration: 30.0,
                surface_layout: Self::generate_layout(18, 0),
                reactor_shaft_width: 120.0,
                reactor_mine_spawn_rate: 0.5,
                geometry: create_dreadnought_geometry(0),
            },
            DreadnoughtConfig {
                index: 1,
                name: "Avocado Bowl".to_string(),
                palette: DreadnoughtPalette {
                    hull_primary: [0x6B, 0x8E, 0x23], // Avocado green
                    hull_secondary: [0x4A, 0x6B, 0x1A],
                    accent: [0xFF, 0xA5, 0x00], // Orange
                    background: [0x0A, 0x15, 0x05],
                },
                surface_details: 20,
                reactor_pods: 7,
                approach_duration: 30.0,
                surface_layout: Self::generate_layout(20, 1),
                reactor_shaft_width: 115.0,
                reactor_mine_spawn_rate: 0.6,
                geometry: create_dreadnought_geometry(1),
            },
            DreadnoughtConfig {
                index: 2,
                name: "Harvest Gold".to_string(),
                palette: DreadnoughtPalette {
                    hull_primary: [0xDA, 0xA5, 0x20], // Harvest gold
                    hull_secondary: [0xA8, 0x7D, 0x18],
                    accent: [0x8B, 0x45, 0x13], // Brown
                    background: [0x1A, 0x10, 0x05],
                },
                surface_details: 20,
                reactor_pods: 7,
                approach_duration: 35.0,
                surface_layout: Self::generate_layout(20, 2),
                reactor_shaft_width: 110.0,
                reactor_mine_spawn_rate: 0.7,
                geometry: create_dreadnought_geometry(2),
            },
            DreadnoughtConfig {
                index: 3,
                name: "Pink Palace".to_string(),
                palette: DreadnoughtPalette {
                    hull_primary: [0xFF, 0xB6, 0xC1], // Pink
                    hull_secondary: [0xDB, 0x70, 0x93],
                    accent: [0xFF, 0xFF, 0xFF], // White
                    background: [0x20, 0x0A, 0x10],
                },
                surface_details: 22,
                reactor_pods: 8,
                approach_duration: 35.0,
                surface_layout: Self::generate_layout(22, 3),
                reactor_shaft_width: 105.0,
                reactor_mine_spawn_rate: 0.8,
                geometry: create_dreadnought_geometry(3),
            },
            DreadnoughtConfig {
                index: 4,
                name: "Baby Blue Bowl".to_string(),
                palette: DreadnoughtPalette {
                    hull_primary: [0x87, 0xCE, 0xEB], // Sky blue
                    hull_secondary: [0x5D, 0xA0, 0xC0],
                    accent: [0xFF, 0xFF, 0xE0], // Cream
                    background: [0x05, 0x10, 0x18],
                },
                surface_details: 22,
                reactor_pods: 8,
                approach_duration: 40.0,
                surface_layout: Self::generate_layout(22, 4),
                reactor_shaft_width: 100.0,
                reactor_mine_spawn_rate: 0.9,
                geometry: create_dreadnought_geometry(4),
            },
            DreadnoughtConfig {
                index: 5,
                name: "Chocolate Thunder".to_string(),
                palette: DreadnoughtPalette {
                    hull_primary: [0x4B, 0x2A, 0x1A], // Dark brown
                    hull_secondary: [0x2D, 0x1A, 0x0F],
                    accent: [0xD2, 0x69, 0x1E], // Chocolate orange
                    background: [0x0A, 0x05, 0x03],
                },
                surface_details: 24,
                reactor_pods: 9,
                approach_duration: 40.0,
                surface_layout: Self::generate_layout(24, 5),
                reactor_shaft_width: 95.0,
                reactor_mine_spawn_rate: 1.0,
                geometry: create_dreadnought_geometry(5),
            },
            DreadnoughtConfig {
                index: 6,
                name: "Seafoam Seat".to_string(),
                palette: DreadnoughtPalette {
                    hull_primary: [0x98, 0xFB, 0x98], // Pale green
                    hull_secondary: [0x6B, 0xB8, 0x6B],
                    accent: [0xFF, 0xFF, 0x00], // Yellow
                    background: [0x05, 0x10, 0x08],
                },
                surface_details: 24,
                reactor_pods: 9,
                approach_duration: 45.0,
                surface_layout: Self::generate_layout(24, 6),
                reactor_shaft_width: 90.0,
                reactor_mine_spawn_rate: 1.1,
                geometry: create_dreadnought_geometry(6),
            },
            DreadnoughtConfig {
                index: 7,
                name: "Coral Commode".to_string(),
                palette: DreadnoughtPalette {
                    hull_primary: [0xFF, 0x7F, 0x50], // Coral
                    hull_secondary: [0xCD, 0x5C, 0x3C],
                    accent: [0xFF, 0xFF, 0x00], // Yellow
                    background: [0x18, 0x08, 0x05],
                },
                surface_details: 24,
                reactor_pods: 9,
                approach_duration: 45.0,
                surface_layout: Self::generate_layout(24, 7),
                reactor_shaft_width: 85.0,
                reactor_mine_spawn_rate: 1.2,
                geometry: create_dreadnought_geometry(7),
            },
            DreadnoughtConfig {
                index: 8,
                name: "Minty Fresh".to_string(),
                palette: DreadnoughtPalette {
                    hull_primary: [0x98, 0xFF, 0x98], // Mint green
                    hull_secondary: [0x60, 0xC0, 0x60],
                    accent: [0x00, 0xFF, 0xFF], // Cyan
                    background: [0x05, 0x10, 0x05],
                },
                surface_details: 24,
                reactor_pods: 10,
                approach_duration: 50.0,
                surface_layout: Self::generate_layout(24, 8),
                reactor_shaft_width: 80.0,
                reactor_mine_spawn_rate: 1.3,
                geometry: create_dreadnought_geometry(8),
            },
            DreadnoughtConfig {
                index: 9,
                name: "Sunshine Sitter".to_string(),
                palette: DreadnoughtPalette {
                    hull_primary: [0xFF, 0xFF, 0x00], // Bright yellow
                    hull_secondary: [0xCC, 0xCC, 0x00],
                    accent: [0x00, 0x00, 0x00], // Black
                    background: [0x15, 0x15, 0x00],
                },
                surface_details: 24,
                reactor_pods: 10,
                approach_duration: 50.0,
                surface_layout: Self::generate_layout(24, 9),
                reactor_shaft_width: 75.0,
                reactor_mine_spawn_rate: 1.4,
                geometry: create_dreadnought_geometry(9),
            },
            DreadnoughtConfig {
                index: 10,
                name: "Copper Crapper".to_string(),
                palette: DreadnoughtPalette {
                    hull_primary: [0xB8, 0x73, 0x33], // Copper
                    hull_secondary: [0x5C, 0x39, 0x19],
                    accent: [0xFF, 0xD7, 0x00], // Gold
                    background: [0x18, 0x0C, 0x06],
                },
                surface_details: 24,
                reactor_pods: 10,
                approach_duration: 55.0,
                surface_layout: Self::generate_layout(24, 10),
                reactor_shaft_width: 70.0,
                reactor_mine_spawn_rate: 1.5,
                geometry: create_dreadnought_geometry(10),
            },
            DreadnoughtConfig {
                index: 11,
                name: "Ivory Tower".to_string(),
                palette: DreadnoughtPalette {
                    hull_primary: [0xFF, 0xFF, 0xF0], // Ivory
                    hull_secondary: [0xE0, 0xE0, 0xD0],
                    accent: [0x00, 0x00, 0xFF], // Blue
                    background: [0x10, 0x10, 0x10],
                },
                surface_details: 24,
                reactor_pods: 11,
                approach_duration: 55.0,
                surface_layout: Self::generate_layout(24, 11),
                reactor_shaft_width: 65.0,
                reactor_mine_spawn_rate: 1.6,
                geometry: create_dreadnought_geometry(11),
            },
            DreadnoughtConfig {
                index: 12,
                name: "Crimson Can".to_string(),
                palette: DreadnoughtPalette {
                    hull_primary: [0x8B, 0x00, 0x00], // Dark red
                    hull_secondary: [0x50, 0x00, 0x00],
                    accent: [0xFF, 0xFF, 0x00], // Yellow
                    background: [0x10, 0x00, 0x00],
                },
                surface_details: 24,
                reactor_pods: 11,
                approach_duration: 60.0,
                surface_layout: Self::generate_layout(24, 12),
                reactor_shaft_width: 60.0,
                reactor_mine_spawn_rate: 1.7,
                geometry: create_dreadnought_geometry(12),
            },
            DreadnoughtConfig {
                index: 13,
                name: "Olive Oasis".to_string(),
                palette: DreadnoughtPalette {
                    hull_primary: [0x55, 0x6B, 0x2F], // Olive drab
                    hull_secondary: [0x3A, 0x4A, 0x1F],
                    accent: [0xFF, 0xD7, 0x00], // Gold
                    background: [0x05, 0x08, 0x00],
                },
                surface_details: 24,
                reactor_pods: 12,
                approach_duration: 60.0,
                surface_layout: Self::generate_layout(24, 13),
                reactor_shaft_width: 55.0,
                reactor_mine_spawn_rate: 1.8,
                geometry: create_dreadnought_geometry(13),
            },
            DreadnoughtConfig {
                index: 14,
                name: "Obsidian Oval".to_string(),
                palette: DreadnoughtPalette {
                    hull_primary: [0x1C, 0x1C, 0x1C], // Near black
                    hull_secondary: [0x0A, 0x0A, 0x0A],
                    accent: [0xFF, 0xD7, 0x00], // Gold
                    background: [0x00, 0x00, 0x00],
                },
                surface_details: 24,
                reactor_pods: 12,
                approach_duration: 65.0,
                surface_layout: Self::generate_layout(24, 14),
                reactor_shaft_width: 50.0,
                reactor_mine_spawn_rate: 2.0,
                geometry: create_dreadnought_geometry(14),
            },
        ]
    }

    fn generate_layout(count: u32, seed: usize) -> Vec<SurfaceDetailDef> {
        use crate::game::rng::{Rng, RngState};

        let mut rng = RngState::seed_from_u64(seed as u64);
        let mut layout = Vec::new();

        let types = [
            SurfaceDetailType::ToiletBrush,
            SurfaceDetailType::Plunger,
            SurfaceDetailType::AirFreshener,
            SurfaceDetailType::ToiletPaperRoll,
            SurfaceDetailType::RubberDuck,
            SurfaceDetailType::ScrubberBot,
        ];

        for i in 0..count {
            layout.push(SurfaceDetailDef {
                detail_type: types[rng.gen_range(0..types.len())],
                x: (i as f32 + rng.gen_range(-0.3..0.3)) / count as f32,
                y: rng.gen_range(0.15..0.85),
            });
        }
        layout
    }
}