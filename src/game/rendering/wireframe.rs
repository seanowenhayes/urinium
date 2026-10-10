//! Wireframe 3D rendering for Dreadnoughts
//!
//! Implements perspective projection with painter's algorithm for occlusion

use macroquad::prelude::*;
use crate::game::config::{DreadnoughtGeometry, Face, DreadnoughtPalette, Vec3};

/// Projected 2D vertex with depth for sorting
#[derive(Debug, Clone, Copy)]
pub struct ProjectedVertex {
    pub x: f32,
    pub y: f32,
    pub z: f32, // Average Z for face sorting
}

/// A face ready for drawing
#[derive(Debug, Clone)]
pub struct DrawFace {
    pub v1: ProjectedVertex,
    pub v2: ProjectedVertex,
    pub v3: ProjectedVertex,
    pub color: Color,
    pub avg_z: f32,
}

/// Wireframe renderer for a single dreadnought
#[derive(Debug, Clone)]
pub struct DreadnoughtRenderer {
    /// Base geometry (shared across instances)
    pub geometry: DreadnoughtGeometry,
    /// Current transform state
    pub position: Vec3,
    pub rotation_y: f32,
    pub scale: f32,
    /// Cached projected faces
    projected_faces: Vec<DrawFace>,
    /// Palette for face colors
    pub palette: DreadnoughtPalette,
}

impl DreadnoughtRenderer {
    pub fn new(geometry: DreadnoughtGeometry, palette: DreadnoughtPalette) -> Self {
        Self {
            geometry,
            position: Vec3::new(0.0, 0.0, 2000.0), // Start far away
            rotation_y: 0.0,
            scale: 1.0,
            projected_faces: Vec::new(),
            palette,
        }
    }

    /// Update position and rotation (called each fixed timestep)
    pub fn update(&mut self, dt: f32) {
        // Approach: move toward camera
        self.position.z -= 20.0 * dt * 60.0; // 20 units per frame at 60Hz

        // Slow rotation for visual interest
        self.rotation_y += 0.3 * dt; // ~0.3 rad/s

        // Reproject faces
        self.project_faces();
    }

    /// Project all faces with current transform
    pub fn project_faces(&mut self) {
        self.projected_faces.clear();

        // Screen center (320x200 logical)
        let cx = 160.0;
        let cy = 100.0;
        let fov = 256.0; // Field of view factor

        // Transform all vertices once
        let mut transformed = Vec::with_capacity(self.geometry.vertices.len());
        for v in &self.geometry.vertices {
            let mut tv = *v;
            tv = tv.scale(self.scale);
            tv = tv.rotate_y(self.rotation_y);
            tv = tv.translate(self.position.x, self.position.y, self.position.z);
            transformed.push(tv);
        }

        // Project each face
        for face in &self.geometry.faces {
            let v1 = &transformed[face.indices[0]];
            let v2 = &transformed[face.indices[1]];
            let v3 = &transformed[face.indices[2]];

            // Skip faces behind camera
            if v1.z <= 1.0 || v2.z <= 1.0 || v3.z <= 1.0 {
                continue;
            }

            // Perspective projection
            let p1 = ProjectedVertex {
                x: v1.x * fov / v1.z + cx,
                y: -v1.y * fov / v1.z + cy, // Flip Y for screen coords
                z: v1.z,
            };
            let p2 = ProjectedVertex {
                x: v2.x * fov / v2.z + cx,
                y: -v2.y * fov / v2.z + cy,
                z: v2.z,
            };
            let p3 = ProjectedVertex {
                x: v3.x * fov / v3.z + cx,
                y: -v3.y * fov / v3.z + cy,
                z: v3.z,
            };

            // Average Z for painter's algorithm
            let avg_z = (v1.z + v2.z + v3.z) / 3.0;

            // Get color from palette
            let color = self.palette_color(face.color_index);

            self.projected_faces.push(DrawFace {
                v1: p1,
                v2: p2,
                v3: p3,
                color,
                avg_z,
            });
        }

        // Sort by depth (far to near) for painter's algorithm
        self.projected_faces.sort_by(|a, b| b.avg_z.partial_cmp(&a.avg_z).unwrap());
    }

    fn palette_color(&self, index: u8) -> Color {
        let (r, g, b) = match index {
            0 => (self.palette.hull_primary[0], self.palette.hull_primary[1], self.palette.hull_primary[2]),
            1 => (self.palette.hull_secondary[0], self.palette.hull_secondary[1], self.palette.hull_secondary[2]),
            2 => (self.palette.accent[0], self.palette.accent[1], self.palette.accent[2]),
            _ => (255, 255, 255),
        };
        Color::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0)
    }

    /// Draw the dreadnought
    pub fn draw(&self, shake_offset: Vec2) {
        for face in &self.projected_faces {
            draw_triangle(
                Vec2::new(face.v1.x + shake_offset.x, face.v1.y + shake_offset.y),
                Vec2::new(face.v2.x + shake_offset.x, face.v2.y + shake_offset.y),
                Vec2::new(face.v3.x + shake_offset.x, face.v3.y + shake_offset.y),
                face.color,
            );
            // Draw wireframe edges
            draw_triangle_lines(
                Vec2::new(face.v1.x + shake_offset.x, face.v1.y + shake_offset.y),
                Vec2::new(face.v2.x + shake_offset.x, face.v2.y + shake_offset.y),
                Vec2::new(face.v3.x + shake_offset.x, face.v3.y + shake_offset.y),
                1.0,
                Color::new(1.0, 1.0, 1.0, 0.5),
            );
        }
    }

    /// Check if dreadnought has reached surface phase distance
    pub fn is_at_surface(&self) -> bool {
        self.position.z < 400.0
    }

    /// Get current Z distance
    pub fn distance(&self) -> f32 {
        self.position.z
    }

    /// Reset for new dreadnought
    pub fn reset(&mut self, geometry: DreadnoughtGeometry, palette: DreadnoughtPalette) {
        self.geometry = geometry;
        self.palette = palette;
        self.position = Vec3::new(0.0, 0.0, 2000.0);
        self.rotation_y = 0.0;
        self.scale = 1.0;
        self.project_faces();
    }
}

/// Create a snake-like dreadnought geometry (procedural)
/// Based on Uridium's long, segmented dreadnought shape
pub fn create_dreadnought_geometry(_index: usize) -> DreadnoughtGeometry {
    // Create a long, multi-segmented polyhedron resembling a dreadnought
    let mut vertices = Vec::new();
    let mut faces = Vec::new();

    // Parameters for the dreadnought shape
    let length = 120.0;
    let width = 30.0;
    let height = 20.0;
    let segments = 8; // Number of cross-sections

    // Generate vertices for each cross-section
    for seg in 0..=segments {
        let t = seg as f32 / segments as f32;
        let z = (t - 0.5) * length;

        // Width/height taper toward ends
        let w = width * (1.0 - (t - 0.5).abs() * 0.6);
        let h = height * (1.0 - (t - 0.5).abs() * 0.4);

        // 8 vertices per cross-section (octagon)
        for i in 0..8 {
            let angle = (i as f32 / 8.0) * std::f32::consts::TAU;
            let x = w * angle.cos();
            let y = h * angle.sin();
            vertices.push(Vec3::new(x, y, z));
        }
    }

    // Generate faces connecting adjacent cross-sections
    for seg in 0..segments {
        let base = seg * 8;
        let next_base = (seg + 1) * 8;

        for i in 0..8 {
            let next_i = (i + 1) % 8;

            // Two triangles per quad
            // Face 1
            faces.push(Face {
                indices: [base + i, base + next_i, next_base + i],
                color_index: if seg < segments / 2 { 0 } else { 1 },
            });
            // Face 2
            faces.push(Face {
                indices: [base + next_i, next_base + next_i, next_base + i],
                color_index: if seg < segments / 2 { 1 } else { 0 },
            });
        }
    }

    // Cap faces at front and back
    // Front cap (seg = segments)
    let front_base = segments * 8;
    let front_center = vertices.len();
    vertices.push(Vec3::new(0.0, 0.0, length / 2.0));
    for i in 0..8 {
        let next_i = (i + 1) % 8;
        faces.push(Face {
            indices: [front_center, front_base + next_i, front_base + i],
            color_index: 2, // Accent color for nose
        });
    }

    // Back cap (seg = 0)
    let back_center = vertices.len();
    vertices.push(Vec3::new(0.0, 0.0, -length / 2.0));
    let back_base = 0; // First cross-section vertices
    for i in 0..8 {
        let next_i = (i + 1) % 8;
        faces.push(Face {
            indices: [back_center, back_base + i, back_base + next_i],
            color_index: 1,
        });
    }

    DreadnoughtGeometry { vertices, faces }
}