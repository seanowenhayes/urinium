//! Resource loading and management

use macroquad::prelude::*;
use std::collections::HashMap;

pub struct Resources {
    // Textures
    pub player_sprite: Option<Texture2D>,
    pub enemy_sprites: HashMap<String, Texture2D>,
    pub dreadnought_textures: HashMap<usize, Texture2D>,
    pub particle_texture: Option<Texture2D>,
    pub font: Option<Font>,

    // State
    loaded: bool,
    load_progress: f32,
}

impl Resources {
    pub async fn load() -> Self {
        let mut resources = Self {
            player_sprite: None,
            enemy_sprites: HashMap::new(),
            dreadnought_textures: HashMap::new(),
            particle_texture: None,
            font: None,
            loaded: false,
            load_progress: 0.0,
        };

        // Load in background - for now create placeholder assets
        resources.create_placeholders().await;
        resources.loaded = true;
        resources.load_progress = 1.0;

        resources
    }

    async fn create_placeholders(&mut self) {
        // Create a simple player sprite (triangle ship)
        self.player_sprite = Some(create_player_sprite());

        // Create enemy sprites
        self.enemy_sprites.insert("skimmer".to_string(), create_skimmer_sprite());
        self.enemy_sprites.insert("patrol".to_string(), create_patrol_sprite());
        self.enemy_sprites.insert("mine".to_string(), create_mine_sprite());
        self.enemy_sprites.insert("turret".to_string(), create_turret_sprite());

        // Create particle texture
        self.particle_texture = Some(create_particle_texture());

        // Load font (use default for now)
        self.font = Some(Font::default());

        // TODO: Load actual assets from disk
        // self.load_assets_from_disk().await;
    }

    pub fn is_loaded(&self) -> bool {
        self.loaded
    }

    pub fn load_progress(&self) -> f32 {
        self.load_progress
    }

    /// Get texture for dreadnought by index
    pub fn get_dreadnought_texture(&self, index: usize) -> Option<&Texture2D> {
        self.dreadnought_textures.get(&index)
    }
}

/// Create a simple player sprite (Manta fighter)
fn create_player_sprite() -> Texture2D {
    let size = 32;
    let mut image = Image::gen_image_color(size, size, Color::new(0.0, 0.0, 0.0, 0.0));

    // Draw a simple wireframe Manta shape
    let center = size as f32 / 2.0;
    let color = WHITE;

    // Body
    draw_triangle_on_image(&mut image,
        (center, 4.0),
        (center - 10.0, size as f32 - 4.0),
        (center + 10.0, size as f32 - 4.0),
        color
    );

    // Cockpit
    draw_line_on_image(&mut image,
        center, 8.0,
        center, size as f32 - 8.0,
        color
    );

    // Engine glow
    draw_triangle_on_image(&mut image,
        (center - 4.0, size as f32 - 4.0),
        (center, size as f32 + 4.0),
        (center + 4.0, size as f32 - 4.0),
        YELLOW
    );

    Texture2D::from_image(&image)
}

/// Create skimmer enemy sprite
fn create_skimmer_sprite() -> Texture2D {
    let size = 24;
    let mut image = Image::gen_image_color(size, size, Color::new(0.0, 0.0, 0.0, 0.0));
    let center = size as f32 / 2.0;

    // Diamond shape
    draw_triangle_on_image(&mut image,
        (center, 2.0),
        (center - 8.0, center),
        (center, size as f32 - 2.0),
        RED
    );
    draw_triangle_on_image(&mut image,
        (center, 2.0),
        (center + 8.0, center),
        (center, size as f32 - 2.0),
        RED
    );

    Texture2D::from_image(&image)
}

/// Create patrol ship sprite
fn create_patrol_sprite() -> Texture2D {
    let size = 28;
    let mut image = Image::gen_image_color(size, size, Color::new(0.0, 0.0, 0.0, 0.0));
    let center = size as f32 / 2.0;

    // Wider ship
    draw_triangle_on_image(&mut image,
        (center, 3.0),
        (center - 12.0, size as f32 - 3.0),
        (center + 12.0, size as f32 - 3.0),
        ORANGE
    );

    Texture2D::from_image(&image)
}

/// Create mine sprite
fn create_mine_sprite() -> Texture2D {
    let size = 16;
    let mut image = Image::gen_image_color(size, size, Color::new(0.0, 0.0, 0.0, 0.0));
    let center = size as f32 / 2.0;
    let radius = 6.0;

    // Circle approximation
    for angle in 0..360 {
        let rad = angle as f32 * std::f32::consts::PI / 180.0;
        let x = center + radius * rad.cos();
        let y = center + radius * rad.sin();
        if x >= 0.0 && x < size as f32 && y >= 0.0 && y < size as f32 {
            image.set_pixel(x as u32, y as u32, WHITE);
        }
    }

    Texture2D::from_image(&image)
}

/// Create turret sprite
fn create_turret_sprite() -> Texture2D {
    let size = 20;
    let mut image = Image::gen_image_color(size, size, Color::new(0.0, 0.0, 0.0, 0.0));
    let center = size as f32 / 2.0;

    // Base
    draw_rect_on_image(&mut image,
        center - 8.0, center - 2.0,
        16.0, 4.0,
        GRAY
    );

    // Barrel
    draw_rect_on_image(&mut image,
        center - 1.0, 2.0,
        2.0, center - 4.0,
        DARKGRAY
    );

    Texture2D::from_image(&image)
}

/// Create particle texture
fn create_particle_texture() -> Texture2D {
    let size = 8;
    let mut image = Image::gen_image_color(size, size, Color::new(0.0, 0.0, 0.0, 0.0));
    let center = size as f32 / 2.0;

    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 - center;
            let dy = y as f32 - center;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist < center {
                let alpha = 1.0 - (dist / center);
                image.set_pixel(x as u32, y as u32, Color::new(1.0, 1.0, 0.5, alpha));
            }
        }
    }

    Texture2D::from_image(&image)
}

// Helper functions for drawing on Image (since macroquad doesn't expose these directly)
fn draw_triangle_on_image(image: &mut Image, p1: (f32, f32), p2: (f32, f32), p3: (f32, f32), color: Color) {
    // Simple triangle fill using barycentric coordinates
    let min_x = p1.0.min(p2.0).min(p3.0).floor() as i32;
    let max_x = p1.0.max(p2.0).max(p3.0).ceil() as i32;
    let min_y = p1.1.min(p2.1).min(p3.1).floor() as i32;
    let max_y = p1.1.max(p2.1).max(p3.1).ceil() as i32;

    for y in min_y..=max_y {
        for x in min_x..=max_x {
            if point_in_triangle((x as f32, y as f32), p1, p2, p3) {
                if x >= 0 && y >= 0 && x < image.width() as i32 && y < image.height() as i32 {
                    image.set_pixel(x as u32, y as u32, color);
                }
            }
        }
    }
}

fn draw_line_on_image(image: &mut Image, x1: f32, y1: f32, x2: f32, y2: f32, color: Color) {
    let dx = (x2 - x1).abs();
    let dy = (y2 - y1).abs();
    let steps = dx.max(dy).ceil() as i32;

    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let x = x1 + (x2 - x1) * t;
        let y = y1 + (y2 - y1) * t;
        if x >= 0.0 && y >= 0.0 && x < image.width() as f32 && y < image.height() as f32 {
            image.set_pixel(x as u32, y as u32, color);
        }
    }
}

fn draw_rect_on_image(image: &mut Image, x: f32, y: f32, w: f32, h: f32, color: Color) {
    let x1 = x.floor() as i32;
    let y1 = y.floor() as i32;
    let x2 = (x + w).ceil() as i32;
    let y2 = (y + h).ceil() as i32;

    for yy in y1..y2 {
        for xx in x1..x2 {
            if xx >= 0 && yy >= 0 && xx < image.width() as i32 && yy < image.height() as i32 {
                image.set_pixel(xx as u32, yy as u32, color);
            }
        }
    }
}

fn point_in_triangle(p: (f32, f32), a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    let (x, y) = p;
    let (x1, y1) = a;
    let (x2, y2) = b;
    let (x3, y3) = c;

    let denom = (y2 - y3) * (x1 - x3) + (x3 - x2) * (y1 - y3);
    if denom == 0.0 { return false; }

    let u = ((y2 - y3) * (x - x3) + (x3 - x2) * (y - y3)) / denom;
    let v = ((y3 - y1) * (x - x3) + (x1 - x3) * (y - y3)) / denom;
    let w = 1.0 - u - v;

    u >= 0.0 && v >= 0.0 && w >= 0.0
}