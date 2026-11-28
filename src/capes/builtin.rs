//! 100% Clean-room procedural 64x32 RGBA8 built-in cape textures and glow masks.

pub struct BuiltinCape {
    pub id: &'static str,
    pub name: &'static str,
    pub accent_rgb: u32,
}

pub const BUILTIN_CAPES: &[BuiltinCape] = &[
    BuiltinCape {
        id: "royal",
        name: "Royal Crest",
        accent_rgb: 0xE6B848,
    },
    BuiltinCape {
        id: "sunset",
        name: "Solar Sunset",
        accent_rgb: 0xFF7B38,
    },
    BuiltinCape {
        id: "forest",
        name: "Emerald Canopy",
        accent_rgb: 0x4CE07A,
    },
    BuiltinCape {
        id: "ocean",
        name: "Abyssal Tide",
        accent_rgb: 0x3BD5F0,
    },
    BuiltinCape {
        id: "starlight",
        name: "Starlight Nebula",
        accent_rgb: 0xB894FF,
    },
    BuiltinCape {
        id: "crimson",
        name: "Crimson Velvet",
        accent_rgb: 0xF04D5E,
    },
];

pub fn is_builtin(id: &str) -> bool {
    BUILTIN_CAPES.iter().any(|c| c.id == id)
}

#[inline]
fn set_px(buf: &mut [u8], w: usize, x: usize, y: usize, rgba: [u8; 4]) {
    if x < w && y * w + x < buf.len() / 4 {
        let idx = (y * w + x) * 4;
        buf[idx..idx + 4].copy_from_slice(&rgba);
    }
}

#[inline]
fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t).round().clamp(0.0, 255.0) as u8
}

/// Fill the shared 64x32 edge strips and elytra wing rectangle (`x=22..35, y=0..21`).
fn fill_edges_and_elytra(
    buf: &mut [u8],
    glow: &mut [u8],
    base: [u8; 4],
    trim: [u8; 4],
    emissive: bool,
) {
    // Top / bottom cape edge strips (x=1..21, y=0)
    for x in 1..=20 {
        set_px(buf, 64, x, 0, trim);
    }
    // Left / right side edges
    for y in 1..=16 {
        set_px(buf, 64, 0, y, trim);
        set_px(buf, 64, 11, y, trim);
    }
    // Elytra region in standard 64x32 cape sheet (x=22..35, y=0..21)
    for y in 0..=21 {
        for x in 22..=35 {
            let is_border = x == 22 || x == 35 || y == 0 || y == 21;
            let is_rib = y == 7 || (y > 7 && (x == 25 || x == 32) && y % 2 == 0);
            let px = if is_border || is_rib { trim } else { base };
            set_px(buf, 64, x, y, px);
            if emissive && (is_border || is_rib) {
                set_px(glow, 64, x, y, trim);
            }
        }
    }
}

/// Generates a clean-room 64x32 RGBA8 cape texture + corresponding emissive glow mask.
pub fn generate_builtin_cape(id: &str) -> (Vec<u8>, Vec<u8>) {
    let mut rgba = vec![0u8; 64 * 32 * 4];
    let mut glow = vec![0u8; 64 * 32 * 4];

    let fill_panel = |buf: &mut [u8], col: usize, row: usize, px: [u8; 4]| {
        set_px(buf, 64, 1 + col, 1 + row, px);
        set_px(buf, 64, 12 + col, 1 + row, px);
    };
    let fill_glow = |buf: &mut [u8], col: usize, row: usize, px: [u8; 4]| {
        set_px(buf, 64, 1 + col, 1 + row, px);
        set_px(buf, 64, 12 + col, 1 + row, px);
    };

    match id {
        "sunset" => {
            let gold = [255, 224, 120, 255];
            let rim = [255, 164, 62, 255];
            for row in 0..16 {
                let t = row as f32 / 15.0;
                let r = lerp_u8(255, 108, t);
                let g = lerp_u8(168, 32, t);
                let b = lerp_u8(62, 74, t);
                for col in 0..10 {
                    fill_panel(&mut rgba, col, row, [r, g, b, 255]);
                }
            }
            // Rising sun arc + horizon shimmer
            for row in 2..=6 {
                for col in 3..=6 {
                    let dx = col as f32 - 4.5;
                    let dy = row as f32 - 4.2;
                    if dx * dx + dy * dy <= 3.6 {
                        fill_panel(&mut rgba, col, row, gold);
                        fill_glow(&mut glow, col, row, gold);
                    }
                }
            }
            for col in 1..=8 {
                if (col + 1) % 3 != 0 {
                    fill_panel(&mut rgba, col, 11, rim);
                    fill_glow(&mut glow, col, 11, rim);
                }
            }
            fill_edges_and_elytra(&mut rgba, &mut glow, [182, 58, 52, 255], rim, true);
        }
        "forest" => {
            let gold_leaf = [220, 232, 98, 255];
            let trunk = [110, 74, 48, 255];
            let border = [76, 178, 92, 255];
            for row in 0..16 {
                let t = row as f32 / 15.0;
                let r = lerp_u8(18, 34, t);
                let g = lerp_u8(74, 118, t);
                let b = lerp_u8(34, 48, t);
                for col in 0..10 {
                    fill_panel(&mut rgba, col, row, [r, g, b, 255]);
                }
            }
            for row in 10..=14 {
                fill_panel(&mut rgba, 4, row, trunk);
                fill_panel(&mut rgba, 5, row, trunk);
            }
            for row in 3..=9 {
                let half = ((row - 2) / 2).min(3);
                for col in (4 - half)..=(5 + half) {
                    let px = if (col + row) % 4 == 0 {
                        gold_leaf
                    } else {
                        [52, 166, 78, 255]
                    };
                    fill_panel(&mut rgba, col, row, px);
                    if px == gold_leaf {
                        fill_glow(&mut glow, col, row, gold_leaf);
                    }
                }
            }
            fill_edges_and_elytra(&mut rgba, &mut glow, [24, 92, 42, 255], border, false);
        }
        "ocean" => {
            let foam = [196, 248, 255, 255];
            let pearl = [120, 224, 248, 255];
            for row in 0..16 {
                let t = row as f32 / 15.0;
                let r = lerp_u8(14, 10, t);
                let g = lerp_u8(138, 44, t);
                let b = lerp_u8(192, 102, t);
                for col in 0..10 {
                    fill_panel(&mut rgba, col, row, [r, g, b, 255]);
                }
            }
            for wave_row in [4usize, 9, 13] {
                for col in 0..10 {
                    let y_off = if (col + wave_row) % 3 == 0 { 0 } else { 1 };
                    let y = (wave_row + y_off).min(15);
                    fill_panel(&mut rgba, col, y, foam);
                    fill_glow(&mut glow, col, y, pearl);
                }
            }
            // Trident pearl core
            fill_panel(&mut rgba, 4, 6, foam);
            fill_panel(&mut rgba, 5, 6, foam);
            fill_glow(&mut glow, 4, 6, foam);
            fill_glow(&mut glow, 5, 6, foam);
            fill_edges_and_elytra(&mut rgba, &mut glow, [12, 86, 140, 255], pearl, true);
        }
        "starlight" => {
            let star = [234, 214, 255, 255];
            let nebula = [154, 102, 246, 255];
            for row in 0..16 {
                let t = row as f32 / 15.0;
                let r = lerp_u8(18, 42, t);
                let g = lerp_u8(14, 22, t);
                let b = lerp_u8(40, 82, t);
                for col in 0..10 {
                    fill_panel(&mut rgba, col, row, [r, g, b, 255]);
                }
            }
            for &(c, r, bright) in &[
                (2, 2, true),
                (7, 3, false),
                (4, 6, true),
                (5, 7, true),
                (1, 9, false),
                (8, 10, true),
                (3, 13, false),
                (6, 14, true),
            ] {
                let px = if bright { star } else { nebula };
                fill_panel(&mut rgba, c, r, px);
                fill_glow(&mut glow, c, r, px);
            }
            fill_edges_and_elytra(&mut rgba, &mut glow, [28, 18, 60, 255], nebula, true);
        }
        "crimson" => {
            let silver = [226, 232, 244, 255];
            for row in 0..16 {
                let t = row as f32 / 15.0;
                let r = lerp_u8(152, 92, t);
                let g = lerp_u8(24, 14, t);
                let b = lerp_u8(42, 32, t);
                for col in 0..10 {
                    fill_panel(&mut rgba, col, row, [r, g, b, 255]);
                }
            }
            for col in 0..10 {
                fill_panel(&mut rgba, col, 0, silver);
                fill_panel(&mut rgba, col, 15, silver);
            }
            for row in 0..16 {
                fill_panel(&mut rgba, 0, row, silver);
                fill_panel(&mut rgba, 9, row, silver);
            }
            // Central ruby diamond
            for &(c, r) in &[(4, 6), (5, 6), (3, 7), (6, 7), (4, 8), (5, 8)] {
                fill_panel(&mut rgba, c, r, [255, 88, 108, 255]);
                fill_glow(&mut glow, c, r, [255, 88, 108, 255]);
            }
            fill_edges_and_elytra(&mut rgba, &mut glow, [120, 18, 36, 255], silver, false);
        }
        _ => {
            // "royal": midnight indigo velvet + gold border + diamond emblem
            let gold = [238, 194, 72, 255];
            let gem = [98, 206, 255, 255];
            for row in 0..16 {
                let t = row as f32 / 15.0;
                let r = lerp_u8(36, 18, t);
                let g = lerp_u8(28, 22, t);
                let b = lerp_u8(102, 72, t);
                for col in 0..10 {
                    fill_panel(&mut rgba, col, row, [r, g, b, 255]);
                }
            }
            for col in 0..10 {
                fill_panel(&mut rgba, col, 0, gold);
                fill_panel(&mut rgba, col, 15, gold);
            }
            for row in 0..16 {
                fill_panel(&mut rgba, 0, row, gold);
                fill_panel(&mut rgba, 9, row, gold);
            }
            // Gold chevron & gem
            for &(c, r) in &[(4, 5), (5, 5), (3, 6), (6, 6), (4, 7), (5, 7), (4, 10), (5, 10)] {
                fill_panel(&mut rgba, c, r, gold);
                fill_glow(&mut glow, c, r, gold);
            }
            fill_panel(&mut rgba, 4, 6, gem);
            fill_panel(&mut rgba, 5, 6, gem);
            fill_glow(&mut glow, 4, 6, gem);
            fill_glow(&mut glow, 5, 6, gem);
            fill_edges_and_elytra(&mut rgba, &mut glow, [28, 24, 88, 255], gold, true);
        }
    }

    (rgba, glow)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_builtins_generate_64x32_rgba() {
        for c in BUILTIN_CAPES {
            let (rgba, glow) = generate_builtin_cape(c.id);
            assert_eq!(rgba.len(), 64 * 32 * 4);
            assert_eq!(glow.len(), 64 * 32 * 4);
            // Center back pixel (col=4 -> x=5, row=6 -> y=7) should be opaque.
            let idx = (7 * 64 + 5) * 4;
            assert_eq!(rgba[idx + 3], 255, "{} missing opaque pixel", c.id);
        }
    }
}
