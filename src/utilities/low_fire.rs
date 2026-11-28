//! Low-fire & recolored first-person fire screen overlay (`LowFireMixin`, `aj.java`).

use crate::config::LowFireConfig;
use mod_api::CameraDrawContext;

/// Vertical shift downward matching decompiled `aj.H()`: `(100 - height) * 0.005F`.
#[inline]
pub fn low_fire_y_offset(fire_height_pct: u8) -> f32 {
    f32::from(100u8.saturating_sub(fire_height_pct.min(100))) * 0.005
}

pub fn should_customize(cfg: &LowFireConfig) -> bool {
    cfg.fire_height < 100 || cfg.mode != 0
}

pub fn draw_fire_overlay(draw: &mut dyn CameraDrawContext, cfg: &LowFireConfig) {
    let y_drop = low_fire_y_offset(cfg.fire_height);
    let top = 0.0 - y_drop;
    let bottom = -1.0 - y_drop;
    let z = -0.35;

    let sprite = match cfg.mode {
        1 => "block/soul_fire_1",
        _ => "block/fire_1",
    };

    let argb = match cfg.mode {
        2 => (u32::from(cfg.alpha.max(64)) << 24) | (cfg.rgb & 0x00FF_FFFF),
        _ => 0xE6FF_FFFF,
    };

    let uv = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]];

    // Two overlapping flame sheets left/right of the first-person viewport matching vanilla ScreenEffectRenderer.
    for (x0, x1) in [(-0.85, 0.25), (-0.25, 0.85)] {
        let corners = [
            [x0, top, z],
            [x0, bottom, z],
            [x1, bottom, z],
            [x1, top, z],
        ];
        if cfg.mode == 2 {
            let _ = draw.sprite(sprite, corners, uv, argb);
        } else {
            let _ = draw.sprite(sprite, corners, uv, argb);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fire_offset_formula_matches_aj_h() {
        assert!((low_fire_y_offset(100) - 0.0).abs() < 1e-6);
        assert!((low_fire_y_offset(50) - 0.25).abs() < 1e-6);
        assert!((low_fire_y_offset(0) - 0.50).abs() < 1e-6);
    }
}
