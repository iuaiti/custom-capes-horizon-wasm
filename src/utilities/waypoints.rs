//! Waypoints utility (up to 500, Nether 8x conversion, 3D beacon/diamond/ring/label, compass HUD, death markers).

use crate::config::{WaypointsConfig, WAYPOINTS_FILE};
use crate::physics::math::deg_to_rad;
use mod_api::{
    ClientHost, ConfigFiles, ConfigPath, DrawContext, WorldDepth, WorldDrawContext, WorldLine,
    WorldQuad,
};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

pub const MAX_WAYPOINTS: usize = 500;
pub const MAX_NAME_LEN: usize = 32;

pub const WAYPOINT_PALETTE: [u32; 8] = [
    0x4AEED9, // Aqua
    0xFF5555, // Crimson
    0x55FF55, // Emerald
    0xFFDD44, // Gold
    0xAA77FF, // Violet
    0xFF77BB, // Rose
    0x55AAFF, // Azure
    0xFFFFFF, // White
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Waypoint {
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub dimension: String,
    pub rgb: u32,
    pub visible: bool,
    pub is_death: bool,
    pub created_ms: u64,
}

impl Waypoint {
    pub fn display_coords_for(&self, cur_dim: &str) -> Option<(f64, f64, f64, bool)> {
        if self.dimension == cur_dim {
            return Some((self.x, self.y, self.z, false));
        }
        let ow = "minecraft:overworld";
        let nether = "minecraft:the_nether";
        if self.dimension == ow && cur_dim == nether {
            Some((self.x / 8.0, self.y, self.z / 8.0, true))
        } else if self.dimension == nether && cur_dim == ow {
            Some((self.x * 8.0, self.y, self.z * 8.0, true))
        } else {
            None
        }
    }
}

pub fn sanitize_name(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        let ok = ch.is_alphanumeric()
            || matches!(
                ch,
                ' ' | '_' | '.' | ',' | ':' | ';' | '\'' | '!' | '?' | '&' | '(' | ')' | '#' | '+' | '-'
            );
        if ok {
            out.push(ch);
        }
    }
    let trimmed = out.trim();
    let final_str: String = trimmed.chars().take(MAX_NAME_LEN).collect();
    if final_str.is_empty() {
        "Waypoint".to_owned()
    } else {
        final_str
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WaypointStore {
    pub items: Vec<Waypoint>,
    #[serde(skip)]
    pub was_alive: bool,
}

impl WaypointStore {
    pub fn load_from_files(&mut self, files: &dyn ConfigFiles) {
        let Ok(path) = ConfigPath::new(WAYPOINTS_FILE) else {
            return;
        };
        if let Ok(bytes) = files.read(&path) {
            if let Ok(list) = serde_json::from_slice::<Vec<Waypoint>>(&bytes) {
                self.items = list.into_iter().take(MAX_WAYPOINTS).collect();
            }
        }
    }

    pub fn save_to_files(&self, files: &dyn ConfigFiles) {
        if let (Ok(path), Ok(bytes)) = (
            ConfigPath::new(WAYPOINTS_FILE),
            serde_json::to_vec_pretty(&self.items),
        ) {
            let _ = files.write(&path, &bytes);
        }
    }

    pub fn add(&mut self, wp: Waypoint) -> bool {
        if self.items.len() >= MAX_WAYPOINTS {
            return false;
        }
        let clean = sanitize_name(&wp.name);
        if let Some(existing) = self.items.iter_mut().find(|w| w.name.eq_ignore_ascii_case(&clean)) {
            *existing = Waypoint { name: clean, ..wp };
            return true;
        }
        self.items.push(Waypoint { name: clean, ..wp });
        true
    }

    pub fn remove_by_name(&mut self, name: &str) -> bool {
        let before = self.items.len();
        self.items.retain(|w| !w.name.eq_ignore_ascii_case(name.trim()));
        self.items.len() != before
    }

    pub fn track_death_transition(
        &mut self,
        health: f32,
        pos: [f64; 3],
        dimension: &str,
        now_ms: u64,
        cfg: &WaypointsConfig,
        files: &dyn ConfigFiles,
    ) -> bool {
        let alive = health > 0.0;
        let died = self.was_alive && !alive;
        self.was_alive = alive;
        if died && cfg.auto_death_waypoint {
            self.items.retain(|w| !w.is_death);
            let added = self.add(Waypoint {
                name: "Death".to_owned(),
                x: pos[0],
                y: pos[1],
                z: pos[2],
                dimension: dimension.to_owned(),
                rgb: 0xFF3A3A,
                visible: true,
                is_death: true,
                created_ms: now_ms,
            });
            if added {
                self.save_to_files(files);
            }
            return added;
        }
        false
    }

    pub fn submit_world_markers(
        &self,
        draw: &mut dyn WorldDrawContext,
        cam_pos: [f64; 3],
        dim_id: &str,
        game_time: i64,
        cfg: &WaypointsConfig,
    ) {
        if !cfg.enabled || self.items.is_empty() {
            return;
        }

        let mut lines = Vec::new();
        let mut quads = Vec::new();
        let spin = (game_time as f64) * 0.06;

        for wp in &self.items {
            if !wp.visible {
                continue;
            }
            let Some((wx, wy, wz, _scaled)) = wp.display_coords_for(dim_id) else {
                continue;
            };
            let dx = wx - cam_pos[0];
            let dy = wy - cam_pos[1];
            let dz = wz - cam_pos[2];
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            if dist > f64::from(cfg.max_distance) {
                continue;
            }

            let rgb = wp.rgb & 0x00FF_FFFF;
            let beam_col = 0x4400_0000 | rgb;
            let core_col = 0x8800_0000 | rgb;
            let line_col = 0xEE00_0000 | rgb;
            let fill_col = 0x4400_0000 | rgb;

            if cfg.show_beams {
                let bx = wx;
                let by = (wy.floor() - 4.0).max(-64.0);
                let top_y = (by + 192.0).min(320.0);
                let bz = wz;
                let outer_r = 0.18;
                let core_r = 0.08;
                // Crossed translucent WorldQuad beacon columns (WorldBeam is post-f1bb66f)
                quads.push(WorldQuad::new(
                    [
                        [bx - outer_r, top_y, bz],
                        [bx - outer_r, by, bz],
                        [bx + outer_r, by, bz],
                        [bx + outer_r, top_y, bz],
                    ],
                    beam_col,
                    WorldDepth::Tested,
                ));
                quads.push(WorldQuad::new(
                    [
                        [bx, top_y, bz - outer_r],
                        [bx, by, bz - outer_r],
                        [bx, by, bz + outer_r],
                        [bx, top_y, bz + outer_r],
                    ],
                    beam_col,
                    WorldDepth::Tested,
                ));
                quads.push(WorldQuad::new(
                    [
                        [bx - core_r, top_y, bz - core_r],
                        [bx - core_r, by, bz - core_r],
                        [bx + core_r, by, bz + core_r],
                        [bx + core_r, top_y, bz + core_r],
                    ],
                    core_col,
                    WorldDepth::Tested,
                ));
            }

            // Spinning wireframe diamond + horizontal ring at waypoint height + 1.2
            let cy = wy + 1.25;
            let r = (0.38 * (dist * 0.04).clamp(1.0, 4.0)).min(1.6);
            let h = r * 1.45;
            let top = [wx, cy + h, wz];
            let bot = [wx, cy - h, wz];
            let mut ring = [[0.0f64; 3]; 4];
            for (k, slot) in ring.iter_mut().enumerate() {
                let a = spin + (k as f64) * (PI * 0.5);
                *slot = [wx + a.cos() * r, cy, wz + a.sin() * r];
            }
            for k in 0..4 {
                let next = ring[(k + 1) % 4];
                lines.push(WorldLine::new(top, ring[k], line_col, 2.0, WorldDepth::ThroughWalls));
                lines.push(WorldLine::new(bot, ring[k], line_col, 2.0, WorldDepth::ThroughWalls));
                lines.push(WorldLine::new(ring[k], next, line_col, 2.0, WorldDepth::ThroughWalls));
            }
            quads.push(WorldQuad::new(ring, fill_col, WorldDepth::ThroughWalls));
        }

        if !lines.is_empty() {
            let _ = draw.lines(&lines);
        }
        if !quads.is_empty() {
            let _ = draw.quads(&quads);
        }
    }

    pub fn draw_hud(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, cfg: &WaypointsConfig) {
        if !cfg.enabled || self.items.is_empty() {
            return;
        }
        let Some(cam) = host.camera() else {
            return;
        };
        let [sw, sh] = draw.size();
        let dim_id = cam.dimension.as_str();

        // Top compass bar + waypoint pips
        if cfg.show_compass {
            let bar_w = (sw * 0.42).clamp(160.0, 260.0);
            let bar_x = (sw - bar_w) * 0.5;
            let bar_y = 8.0;
            draw.fill([bar_x, bar_y, bar_w, 14.0], 0x7200_0000);
            draw.fill([sw * 0.5 - 0.5, bar_y, 1.0, 14.0], 0xAAFF_FFFF);

            let cardinals = [(180.0f32, "N"), (-90.0, "E"), (0.0, "S"), (90.0, "W")];
            for (yaw_deg, label) in cardinals {
                let mut diff = yaw_deg - cam.yaw;
                while diff > 180.0 { diff -= 360.0; }
                while diff < -180.0 { diff += 360.0; }
                if diff.abs() <= 75.0 {
                    let px = sw * 0.5 + (diff / 75.0) * (bar_w * 0.46);
                    draw.text(label, [px - 3.0, bar_y + 3.0], 0xCCFF_FFFF, true);
                }
            }

            for wp in &self.items {
                if !wp.visible {
                    continue;
                }
                let Some((wx, _wy, wz, _)) = wp.display_coords_for(dim_id) else {
                    continue;
                };
                let dx = wx - cam.position[0];
                let dz = wz - cam.position[2];
                let dist = (dx * dx + dz * dz).sqrt();
                if dist > f64::from(cfg.max_distance) {
                    continue;
                }
                // Minecraft yaw: 0 = +Z (south), 90 = -X (west)
                let wp_yaw = (-dx).atan2(dz).to_degrees() as f32;
                let mut diff = wp_yaw - cam.yaw;
                while diff > 180.0 { diff -= 360.0; }
                while diff < -180.0 { diff += 360.0; }
                if diff.abs() <= 75.0 {
                    let px = sw * 0.5 + (diff / 75.0) * (bar_w * 0.46);
                    draw.fill([px - 2.0, bar_y + 1.0, 4.0, 4.0], 0xFF00_0000 | (wp.rgb & 0x00FF_FFFF));
                }
            }
        }

        // Projected floating labels & off-screen edge indicator arrows using ClientHost::project NDC -> GUI pixels
        let cx = sw * 0.5;
        let cy = sh * 0.5;
        let yaw_rad = f64::from(deg_to_rad(cam.yaw));
        let fwd_x = -yaw_rad.sin();
        let fwd_z = yaw_rad.cos();
        let right_x = -yaw_rad.cos();
        let right_z = -yaw_rad.sin();

        for wp in &self.items {
            if !wp.visible {
                continue;
            }
            let Some((wx, wy, wz, _)) = wp.display_coords_for(dim_id) else {
                continue;
            };
            let dx = wx - cam.position[0];
            let dy = wy + 1.2 - cam.position[1];
            let dz = wz - cam.position[2];
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            if dist > f64::from(cfg.max_distance) {
                continue;
            }

            let rgb = wp.rgb & 0x00FF_FFFF;
            let mut sx = 0.0f32;
            let mut sy = 0.0f32;
            let mut in_front = false;
            if let Some([ndc_x, ndc_y, _ndc_z]) = host.project([wx, wy + 2.35, wz]) {
                let px = (ndc_x + 1.0) * 0.5 * sw;
                let py = (1.0 - ndc_y) * 0.5 * sh;
                if px >= 14.0 && px <= sw - 14.0 && py >= 14.0 && py <= sh - 14.0 {
                    let label = format!("{} ({:.0}m)", wp.name, dist);
                    let lw = draw.text_width(&label) + 12.0;
                    draw.fill([px - lw * 0.5, py - 11.0, lw, 12.0], 0x8800_0000);
                    draw.fill([px - lw * 0.5 + 2.0, py - 8.0, 4.0, 6.0], 0xFF00_0000 | rgb);
                    draw.text(&label, [px - lw * 0.5 + 9.0, py - 9.0], 0xFFFF_FFFF, true);
                    continue;
                }
                sx = px;
                sy = py;
                in_front = true;
            }

            if !cfg.show_offscreen_arrows || dist < 4.0 {
                continue;
            }

            let dot_fwd = dx * fwd_x + dz * fwd_z;
            let dot_right = dx * right_x + dz * right_z;
            let (dir_x, dir_y) = if !in_front || dot_fwd <= 0.0 {
                (dot_right as f32, (-dy * 0.6) as f32)
            } else {
                (sx - cx, sy - cy)
            };
            let len = (dir_x * dir_x + dir_y * dir_y).sqrt().max(1e-3);
            let nx = dir_x / len;
            let ny = dir_y / len;
            let margin = 22.0;
            let rx = (cx + nx * (cx - margin)).clamp(margin, sw - margin);
            let ry = (cy + ny * (cy - margin)).clamp(margin, sh - margin);

            let col = 0xEE00_0000 | rgb;
            draw.fill([rx - 3.0, ry - 3.0, 6.0, 6.0], col);
            draw.text(&format!("{} ({:.0}m)", wp.name, dist), [rx - 18.0, ry + 5.0], col, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_waypoint_name_limits_and_cleans() {
        assert_eq!(sanitize_name("  Home/Base#1!  "), "HomeBase#1!");
        assert_eq!(sanitize_name("$$$"), "Waypoint");
        let long = "a".repeat(60);
        assert_eq!(sanitize_name(&long).len(), MAX_NAME_LEN);
    }

    #[test]
    fn nether_overworld_8x_conversion() {
        let wp = Waypoint {
            name: "Portal".to_owned(),
            x: 800.0,
            y: 64.0,
            z: -1600.0,
            dimension: "minecraft:overworld".to_owned(),
            rgb: 0xFFFFFF,
            visible: true,
            is_death: false,
            created_ms: 0,
        };
        let nether = wp.display_coords_for("minecraft:the_nether").unwrap();
        assert!((nether.0 - 100.0).abs() < 1e-6);
        assert!((nether.2 - (-200.0)).abs() < 1e-6);
        assert!(nether.3);
        assert!(wp.display_coords_for("minecraft:the_end").is_none());
    }
}
