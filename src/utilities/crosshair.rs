//! Custom HUD Crosshair utility with 8 geometric styles (`CrosshairMixin`, `CrosshairHudMixin`, `q.java`).

use crate::config::CrosshairConfig;
use mod_api::DrawContext;

pub const STYLE_NAMES: [&str; 8] = [
    "Cross", "Dot", "Circle", "T", "X", "Square", "Arrow", "Diamond",
];

fn fill_outlined(draw: &mut dyn DrawContext, rect: [f32; 4], color: u32, outline: bool) {
    if outline {
        let alpha = (color >> 24) & 0xFF;
        let out_col = alpha << 24;
        draw.fill([rect[0] - 1.0, rect[1] - 1.0, rect[2] + 2.0, rect[3] + 2.0], out_col);
    }
    draw.fill(rect, color);
}

fn fill_px(draw: &mut dyn DrawContext, x: f32, y: f32, w: f32, h: f32, color: u32, outline: bool) {
    fill_outlined(draw, [x.floor(), y.floor(), w, h], color, outline);
}

pub fn draw_crosshair(draw: &mut dyn DrawContext, cfg: &CrosshairConfig) {
    if !cfg.enabled {
        return;
    }
    let [sw, sh] = draw.size();
    let cx = (sw * 0.5).floor();
    let cy = (sh * 0.5).floor();

    let sz = f32::from(cfg.size.clamp(1, 10)) * 1.4;
    let gap = f32::from(cfg.gap.min(8));
    let thick = f32::from(cfg.thickness.clamp(1, 4));
    let half_t = (thick * 0.5).floor();
    let col = if (cfg.argb >> 24) == 0 {
        cfg.argb | 0xFF00_0000
    } else {
        cfg.argb
    };

    match cfg.style {
        // 0: Cross
        0 => {
            fill_px(draw, cx - half_t, cy - gap - sz, thick, sz, col, cfg.outline);
            fill_px(draw, cx - half_t, cy + gap + 1.0, thick, sz, col, cfg.outline);
            fill_px(draw, cx - gap - sz, cy - half_t, sz, thick, col, cfg.outline);
            fill_px(draw, cx + gap + 1.0, cy - half_t, sz, thick, col, cfg.outline);
        }
        // 1: Dot
        1 => {
            let r = (thick + 1.0).max(2.0);
            fill_px(draw, cx - (r * 0.5).floor(), cy - (r * 0.5).floor(), r, r, col, cfg.outline);
        }
        // 2: Circle (Octagonal pixel ring)
        2 => {
            let rad = (gap + sz).max(3.0).round() as i32;
            let t = cfg.thickness.clamp(1, 4) as i32;
            for dy in -rad..=rad {
                for dx in -rad..=rad {
                    let d = ((dx * dx + dy * dy) as f32).sqrt();
                    if (d - rad as f32).abs() <= t as f32 * 0.55 {
                        fill_outlined(draw, [cx + dx as f32, cy + dy as f32, 1.0, 1.0], col, cfg.outline);
                    }
                }
            }
        }
        // 3: T-Shape (Left, Right, Bottom)
        3 => {
            fill_px(draw, cx - half_t, cy + gap + 1.0, thick, sz, col, cfg.outline);
            fill_px(draw, cx - gap - sz, cy - half_t, sz, thick, col, cfg.outline);
            fill_px(draw, cx + gap + 1.0, cy - half_t, sz, thick, col, cfg.outline);
        }
        // 4: X-Shape (4 diagonal arms)
        4 => {
            let steps = sz.round() as i32;
            let start = gap.round() as i32 + 1;
            for s in start..=(start + steps) {
                for (sx, sy) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
                    fill_outlined(
                        draw,
                        [cx + (s * sx) as f32, cy + (s * sy) as f32, thick, thick],
                        col,
                        cfg.outline,
                    );
                }
            }
        }
        // 5: Square bracket box
        5 => {
            let r = gap + sz * 0.8;
            fill_px(draw, cx - r, cy - r, r * 2.0 + thick, thick, col, cfg.outline);
            fill_px(draw, cx - r, cy + r, r * 2.0 + thick, thick, col, cfg.outline);
            fill_px(draw, cx - r, cy - r, thick, r * 2.0 + thick, col, cfg.outline);
            fill_px(draw, cx + r, cy - r, thick, r * 2.0 + thick, col, cfg.outline);
        }
        // 6: Chevron Arrow pointing up to center
        6 => {
            let steps = sz.round() as i32 + 2;
            for s in 1..=steps {
                fill_outlined(draw, [cx - s as f32, cy + s as f32, thick, thick], col, cfg.outline);
                fill_outlined(draw, [cx + s as f32, cy + s as f32, thick, thick], col, cfg.outline);
            }
        }
        // 7: Painted / Diamond
        _ => {
            let r = gap + sz * 0.85;
            let steps = r.round() as i32;
            for i in 0..=steps {
                let j = steps - i;
                for (sx, sy) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
                    fill_outlined(
                        draw,
                        [cx + (i * sx) as f32, cy + (j * sy) as f32, thick, thick],
                        col,
                        cfg.outline,
                    );
                }
            }
        }
    }

    if cfg.center_dot && cfg.style != 1 {
        fill_px(draw, cx, cy, 1.0, 1.0, col, cfg.outline);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_count_matches_8() {
        assert_eq!(STYLE_NAMES.len(), 8);
    }
}
