//! Cape silhouette shapes (6 variants), materials (4 types), wear patterns, and Minecraft 64x32 cape UVs.

use super::math::hash01;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum CapeShape {
    Classic = 0,
    Tattered = 1,
    Pointed = 2,
    Short = 3,
    Royal = 4,
    Tassels = 5,
}

impl CapeShape {
    pub const ALL: [Self; 6] = [
        Self::Classic,
        Self::Tattered,
        Self::Pointed,
        Self::Short,
        Self::Royal,
        Self::Tassels,
    ];

    pub fn from_index(idx: usize) -> Self {
        match idx {
            1 => Self::Tattered,
            2 => Self::Pointed,
            3 => Self::Short,
            4 => Self::Royal,
            5 => Self::Tassels,
            _ => Self::Classic,
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "classic" => Some(Self::Classic),
            "tattered" => Some(Self::Tattered),
            "pointed" => Some(Self::Pointed),
            "short" => Some(Self::Short),
            "royal" => Some(Self::Royal),
            "tassels" => Some(Self::Tassels),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Tattered => "tattered",
            Self::Pointed => "pointed",
            Self::Short => "short",
            Self::Royal => "royal",
            Self::Tassels => "tassels",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => "Classic",
            Self::Tattered => "Tattered",
            Self::Pointed => "Pointed",
            Self::Short => "Short",
            Self::Royal => "Royal",
            Self::Tassels => "Tassels",
        }
    }

    pub fn stretch(self) -> f32 {
        match self {
            Self::Royal => 1.45,
            _ => 1.0,
        }
    }

    pub fn hem(self, col: usize) -> usize {
        let center_dist = (col as f32 - 4.5).abs();
        match self {
            Self::Classic | Self::Royal => 15,
            Self::Tattered => {
                // Jagged tattered hem matching TORN mask.
                const HEM: [usize; 10] = [13, 15, 12, 14, 15, 13, 15, 14, 12, 14];
                HEM[col.min(9)]
            }
            Self::Pointed => (15.0 - center_dist * 1.1).round().clamp(10.0, 15.0) as usize,
            Self::Short => 9,
            Self::Tassels => 13,
        }
    }

    pub fn rows(self) -> usize {
        match self {
            Self::Short => 10,
            _ => 16,
        }
    }

    pub fn is_tassel_column(self, col: usize) -> bool {
        self == Self::Tassels && matches!(col, 0 | 3 | 6 | 9)
    }

    /// Whether cell `(col in 0..10, row in 0..16)` is solid for this shape and wear amount (0..100).
    pub fn solid(self, col: usize, row: usize, wear: u8, seed: u32) -> bool {
        if col >= 10 || row >= 16 {
            return false;
        }
        if row > self.hem(col) {
            return false;
        }
        if self == Self::Tattered {
            // Intrinsic tattered notches near edges/bottom.
            let h = hash01(seed ^ ((row as u32) << 8) ^ (col as u32));
            if row >= 11 && h < 0.28 {
                return false;
            }
            if (col == 0 || col == 9) && row >= 6 && h < 0.22 {
                return false;
            }
        }
        if wear > 0 && row >= 4 {
            let edge_boost = if col == 0 || col == 9 || row >= 12 {
                1.4
            } else {
                0.75
            };
            let threshold = (wear as f32 / 100.0) * 0.42 * edge_boost;
            let n = hash01(seed ^ ((col as u32).wrapping_mul(7919)) ^ ((row as u32).wrapping_mul(65537)));
            if n < threshold {
                return false;
            }
        }
        true
    }
}

/// Physical fabric parameters for the cape simulation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialProps {
    pub weight: f32,
    pub catch_air: f32,
    pub slide: f32,
    pub bend: f32,
    pub shear: f32,
    pub flutter: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum CapeMaterial {
    Cloth = 0,
    Silk = 1,
    Leather = 2,
    Chainmail = 3,
}

impl CapeMaterial {
    pub const ALL: [Self; 4] = [Self::Cloth, Self::Silk, Self::Leather, Self::Chainmail];

    pub fn from_index(idx: usize) -> Self {
        match idx {
            1 => Self::Silk,
            2 => Self::Leather,
            3 => Self::Chainmail,
            _ => Self::Cloth,
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "cloth" => Some(Self::Cloth),
            "silk" => Some(Self::Silk),
            "leather" => Some(Self::Leather),
            "chainmail" => Some(Self::Chainmail),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Cloth => "cloth",
            Self::Silk => "silk",
            Self::Leather => "leather",
            Self::Chainmail => "chainmail",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Cloth => "Cloth",
            Self::Silk => "Silk",
            Self::Leather => "Leather",
            Self::Chainmail => "Chainmail",
        }
    }

    pub fn props(self) -> MaterialProps {
        match self {
            Self::Cloth => MaterialProps {
                weight: 1.0,
                catch_air: 1.0,
                slide: 0.90,
                bend: 0.12,
                shear: 0.35,
                flutter: 1.0,
            },
            Self::Silk => MaterialProps {
                weight: 0.65,
                catch_air: 1.45,
                slide: 0.94,
                bend: 0.05,
                shear: 0.20,
                flutter: 1.35,
            },
            Self::Leather => MaterialProps {
                weight: 1.45,
                catch_air: 0.60,
                slide: 0.84,
                bend: 0.36,
                shear: 0.65,
                flutter: 0.55,
            },
            Self::Chainmail => MaterialProps {
                weight: 1.85,
                catch_air: 0.42,
                slide: 0.80,
                bend: 0.28,
                shear: 0.55,
                flutter: 0.35,
            },
        }
    }
}

/// UV constants on a standard 64x32 Minecraft cape sheet, scaled by 16 for Horizon's `BlockEntityDrawContext::quad`.
pub const TEX_W: f32 = 64.0;
pub const TEX_H: f32 = 32.0;

#[inline]
pub fn cape_uv_back(col: usize, row: usize) -> [f32; 4] {
    // Back face: x in 1..11, y in 1..17
    let u0 = (1.0 + col as f32) / TEX_W * 16.0;
    let v0 = (1.0 + row as f32) / TEX_H * 16.0;
    let u1 = (2.0 + col as f32) / TEX_W * 16.0;
    let v1 = (2.0 + row as f32) / TEX_H * 16.0;
    [u0, v0, u1, v1]
}

#[inline]
pub fn cape_uv_front(col: usize, row: usize) -> [f32; 4] {
    // Front face (player back facing viewer): x in 12..22, y in 1..17
    let u0 = (12.0 + (9 - col) as f32) / TEX_W * 16.0;
    let v0 = (1.0 + row as f32) / TEX_H * 16.0;
    let u1 = (13.0 + (9 - col) as f32) / TEX_W * 16.0;
    let v1 = (2.0 + row as f32) / TEX_H * 16.0;
    [u0, v0, u1, v1]
}

#[inline]
pub fn cape_uv_edge_left(row: usize) -> [f32; 4] {
    let u0 = 0.0 / TEX_W * 16.0;
    let u1 = 1.0 / TEX_W * 16.0;
    let v0 = (1.0 + row as f32) / TEX_H * 16.0;
    let v1 = (2.0 + row as f32) / TEX_H * 16.0;
    [u0, v0, u1, v1]
}

#[inline]
pub fn cape_uv_edge_right(row: usize) -> [f32; 4] {
    let u0 = 11.0 / TEX_W * 16.0;
    let u1 = 12.0 / TEX_W * 16.0;
    let v0 = (1.0 + row as f32) / TEX_H * 16.0;
    let v1 = (2.0 + row as f32) / TEX_H * 16.0;
    [u0, v0, u1, v1]
}

#[inline]
pub fn cape_uv_edge_top(col: usize) -> [f32; 4] {
    let u0 = (1.0 + col as f32) / TEX_W * 16.0;
    let u1 = (2.0 + col as f32) / TEX_W * 16.0;
    let v0 = 0.0;
    let v1 = 1.0 / TEX_H * 16.0;
    [u0, v0, u1, v1]
}

#[inline]
pub fn cape_uv_edge_bottom(col: usize) -> [f32; 4] {
    let u0 = (11.0 + col as f32) / TEX_W * 16.0;
    let u1 = (12.0 + col as f32) / TEX_W * 16.0;
    let v0 = 0.0;
    let v1 = 1.0 / TEX_H * 16.0;
    [u0, v0, u1, v1]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_rows_and_stretch() {
        assert_eq!(CapeShape::Short.rows(), 10);
        assert_eq!(CapeShape::Royal.rows(), 16);
        assert!((CapeShape::Royal.stretch() - 1.45).abs() < 1e-5);
        assert!(CapeShape::Tassels.is_tassel_column(0));
        assert!(CapeShape::Tassels.is_tassel_column(9));
        assert!(!CapeShape::Tassels.is_tassel_column(1));
    }

    #[test]
    fn uvs_stay_within_16_unit_space() {
        for r in 0..16 {
            for c in 0..10 {
                let b = cape_uv_back(c, r);
                let f = cape_uv_front(c, r);
                for v in b.into_iter().chain(f) {
                    assert!((0.0..=16.0).contains(&v));
                }
            }
        }
    }
}
