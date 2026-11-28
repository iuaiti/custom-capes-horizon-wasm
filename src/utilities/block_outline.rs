//! Custom Block Outline + Translucent Fill + 11-tier Ore Classifier (`BlockOutlineMixin`, `aj.java`).

use crate::config::BlockOutlineConfig;
use mod_api::{BlockState, ClientHost, WorldDepth, WorldDrawContext, WorldLine, WorldQuad};

pub const ORE_TIERS: [&str; 11] = [
    "coal",
    "iron",
    "copper",
    "gold",
    "redstone",
    "lapis",
    "diamond",
    "emerald",
    "quartz",
    "debris",
    "other",
];

#[derive(Clone, Copy, Debug)]
pub struct PendingHighlight {
    pub pos: [i32; 3],
    pub state: BlockState,
}

/// Classifies a block identifier (`"minecraft:deepslate_diamond_ore"`) into ore tier `0..11` (`aj.b`).
pub fn classify_ore(block_id: &str) -> Option<usize> {
    let path = block_id.split_once(':').map_or(block_id, |(_, p)| p);
    if path == "ancient_debris" {
        return Some(9);
    }
    if (path.ends_with("_ore") || path.contains("_ore_"))
        && !path.contains("raw_")
        && !path.ends_with("_block")
    {
        for (i, tier) in ORE_TIERS.iter().enumerate().take(9) {
            if path.contains(&format!("{tier}_ore")) || (i == 8 && path.contains("quartz_ore")) {
                return Some(i);
            }
        }
        return Some(10);
    }
    None
}

pub fn active_outline_color(cfg: &BlockOutlineConfig, ore_tier: Option<usize>) -> Option<u32> {
    if let Some(idx) = ore_tier {
        if cfg.ore_highlights {
            let alpha = if cfg.enabled { cfg.alpha.max(153) } else { 255 };
            return Some((u32::from(alpha) << 24) | (cfg.ore_colors[idx] & 0x00FF_FFFF));
        }
    }
    if cfg.enabled {
        Some((u32::from(cfg.alpha.max(40)) << 24) | (cfg.rgb & 0x00FF_FFFF))
    } else {
        None
    }
}

pub fn active_fill_color(cfg: &BlockOutlineConfig, ore_tier: Option<usize>) -> Option<u32> {
    if !cfg.fill {
        return None;
    }
    if let Some(idx) = ore_tier {
        if cfg.ore_highlights {
            let a = (cfg.fill_argb >> 24).max(36);
            return Some((a << 24) | (cfg.ore_colors[idx] & 0x00FF_FFFF));
        }
    }
    if cfg.enabled {
        Some(cfg.fill_argb)
    } else {
        None
    }
}

fn push_box_wireframe(lines: &mut Vec<WorldLine>, b: [f64; 6], color: u32, width: f32) {
    let e = 0.002;
    let [x0, y0, z0, x1, y1, z1] = [b[0] - e, b[1] - e, b[2] - e, b[3] + e, b[4] + e, b[5] + e];
    let c = [
        [x0, y0, z0],
        [x1, y0, z0],
        [x1, y0, z1],
        [x0, y0, z1],
        [x0, y1, z0],
        [x1, y1, z0],
        [x1, y1, z1],
        [x0, y1, z1],
    ];
    const EDGES: [(usize, usize); 12] = [
        (0, 1), (1, 2), (2, 3), (3, 0),
        (4, 5), (5, 6), (6, 7), (7, 4),
        (0, 4), (1, 5), (2, 6), (3, 7),
    ];
    for (a, b_idx) in EDGES {
        lines.push(WorldLine::new(c[a], c[b_idx], color, width, WorldDepth::Tested));
    }
}

fn push_box_fill(quads: &mut Vec<WorldQuad>, b: [f64; 6], color: u32) {
    let e = 0.0025;
    let [x0, y0, z0, x1, y1, z1] = [b[0] - e, b[1] - e, b[2] - e, b[3] + e, b[4] + e, b[5] + e];
    let faces = [
        [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]], // +Z
        [[x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0]], // -Z
        [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]], // +Y
        [[x0, y0, z1], [x0, y0, z0], [x1, y0, z0], [x1, y0, z1]], // -Y
        [[x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1]], // +X
        [[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]], // -X
    ];
    for f in faces {
        quads.push(WorldQuad::new(f, color, WorldDepth::Tested));
    }
}

pub fn submit_outline(
    host: &dyn ClientHost,
    draw: &mut dyn WorldDrawContext,
    pending: Option<PendingHighlight>,
    cfg: &BlockOutlineConfig,
) {
    let Some(target) = pending else {
        return;
    };
    let ore_tier = host
        .block_state_string(target.state)
        .and_then(|s| {
            let id = s.split('[').next().unwrap_or(&s);
            classify_ore(id)
        });

    let outline_col = active_outline_color(cfg, ore_tier);
    let fill_col = active_fill_color(cfg, ore_tier);
    if outline_col.is_none() && fill_col.is_none() {
        return;
    }

    let boxes = host
        .state_outline(target.state)
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| vec![[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]]);

    let ox = f64::from(target.pos[0]);
    let oy = f64::from(target.pos[1]);
    let oz = f64::from(target.pos[2]);

    if let Some(col) = outline_col {
        let mut lines = Vec::with_capacity(boxes.len() * 12);
        for b in &boxes {
            push_box_wireframe(
                &mut lines,
                [ox + b[0], oy + b[1], oz + b[2], ox + b[3], oy + b[4], oz + b[5]],
                col,
                cfg.thickness.clamp(1.0, 5.0),
            );
        }
        let _ = draw.lines(&lines);
    }

    if let Some(col) = fill_col {
        let mut quads = Vec::with_capacity(boxes.len() * 6);
        for b in &boxes {
            push_box_fill(
                &mut quads,
                [ox + b[0], oy + b[1], oz + b[2], ox + b[3], oy + b[4], oz + b[5]],
                col,
            );
        }
        let _ = draw.quads(&quads);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ore_classifier_matches_original_rules() {
        assert_eq!(classify_ore("minecraft:coal_ore"), Some(0));
        assert_eq!(classify_ore("minecraft:deepslate_diamond_ore"), Some(6));
        assert_eq!(classify_ore("minecraft:nether_quartz_ore"), Some(8));
        assert_eq!(classify_ore("minecraft:ancient_debris"), Some(9));
        assert_eq!(classify_ore("modid:mithril_ore"), Some(10));
        assert_eq!(classify_ore("minecraft:raw_iron_block"), None);
        assert_eq!(classify_ore("minecraft:diamond_block"), None);
        assert_eq!(classify_ore("minecraft:stone"), None);
    }
}
