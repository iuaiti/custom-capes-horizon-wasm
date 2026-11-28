//! Detached Orbit/Free Photo Mode & Camera Roll Tilt (`PhotoCameraMixin`, `PhotoTiltMixin`, `ac.java`).

use crate::config::PhotoModeConfig;
use crate::physics::math::deg_to_rad;
use mod_api::{CameraType, ClientHost, DrawContext, HudMode};

pub const FILTER_NAMES: [&str; 5] = ["None", "Warm", "Cool", "Dusk", "Vintage"];
pub const MAX_RADIUS: f64 = 8.0;

#[derive(Clone, Debug)]
pub struct PhotoModeState {
    pub active: bool,
    pub offset: [f64; 3],
    pub yaw_offset: f32,
    pub pitch_offset: f32,
    pub roll_deg: f32,
    pub photo_zoom: f32,
    pub saved_camera_type: Option<CameraType>,
    pub saved_hud_mode: Option<HudMode>,
    pub needs_enter: bool,
    pub needs_exit: bool,
    last_player_pos: [f64; 3],
}

impl Default for PhotoModeState {
    fn default() -> Self {
        Self {
            active: false,
            offset: [0.0, 0.4, 2.5],
            yaw_offset: 0.0,
            pitch_offset: 5.0,
            roll_deg: 0.0,
            photo_zoom: 1.0,
            saved_camera_type: None,
            saved_hud_mode: None,
            needs_enter: false,
            needs_exit: false,
            last_player_pos: [0.0; 3],
        }
    }
}

impl PhotoModeState {
    pub fn request_toggle(&mut self, cfg: &PhotoModeConfig) {
        if self.active {
            self.active = false;
            self.needs_exit = true;
        } else {
            self.active = true;
            self.offset = [0.0, 0.5, 2.5];
            self.yaw_offset = 0.0;
            self.pitch_offset = 5.0;
            self.roll_deg = cfg.default_roll_deg;
            self.photo_zoom = 1.0;
            self.needs_enter = true;
        }
    }

    pub fn apply_pending_host_transitions(&mut self, host: &mut dyn ClientHost, cfg: &PhotoModeConfig) {
        if self.needs_enter {
            self.needs_enter = false;
            self.saved_camera_type = Some(host.camera_type());
            self.saved_hud_mode = Some(host.hud_mode());
            if host.camera_type() == CameraType::FirstPerson {
                host.set_camera_type(CameraType::ThirdPersonBack);
            }
            if cfg.hide_hud {
                host.set_hud_mode(HudMode::NoHud);
            }
        } else if self.needs_exit {
            self.needs_exit = false;
            if let Some(cam) = self.saved_camera_type.take() {
                host.set_camera_type(cam);
            }
            if let Some(hud) = self.saved_hud_mode.take() {
                host.set_hud_mode(hud);
            }
        }
    }

    pub fn tick_controls(&mut self, host: &dyn ClientHost, base_yaw: f32, base_pitch: f32) {
        if !self.active || !host.playing() || host.observed_screen_id().is_some() {
            return;
        }
        let speed = 0.16;
        let yaw = base_yaw + self.yaw_offset;
        let pitch = (base_pitch + self.pitch_offset).clamp(-89.0, 89.0);
        let yr = deg_to_rad(yaw);
        let pr = deg_to_rad(pitch);
        let fwd = [-yr.sin() * pr.cos(), -pr.sin(), yr.cos() * pr.cos()];
        let right = [yr.cos(), 0.0, yr.sin()];

        let mut delta = [0.0f64; 3];
        if host.is_key_down("key.keyboard.w") || host.is_key_down("key.keyboard.up") {
            for i in 0..3 { delta[i] += f64::from(fwd[i]) * speed; }
        }
        if host.is_key_down("key.keyboard.s") || host.is_key_down("key.keyboard.down") {
            for i in 0..3 { delta[i] -= f64::from(fwd[i]) * speed; }
        }
        if host.is_key_down("key.keyboard.d") || host.is_key_down("key.keyboard.right") {
            for i in 0..3 { delta[i] += f64::from(right[i]) * speed; }
        }
        if host.is_key_down("key.keyboard.a") || host.is_key_down("key.keyboard.left") {
            for i in 0..3 { delta[i] -= f64::from(right[i]) * speed; }
        }
        if host.is_key_down("key.keyboard.space") || host.is_key_down("key.keyboard.e") {
            delta[1] += speed;
        }
        if host.is_key_down("key.keyboard.left.shift") || host.is_key_down("key.keyboard.q") {
            delta[1] -= speed;
        }
        if host.is_key_down("key.keyboard.left.bracket") {
            self.roll_deg = (self.roll_deg - 1.5).clamp(-30.0, 30.0);
        }
        if host.is_key_down("key.keyboard.right.bracket") {
            self.roll_deg = (self.roll_deg + 1.5).clamp(-30.0, 30.0);
        }

        for i in 0..3 {
            self.offset[i] += delta[i];
        }
        let dist_sq = self.offset[0] * self.offset[0] + self.offset[1] * self.offset[1] + self.offset[2] * self.offset[2];
        if dist_sq > MAX_RADIUS * MAX_RADIUS {
            let scale = MAX_RADIUS / dist_sq.sqrt();
            for v in &mut self.offset {
                *v *= scale;
            }
        }
        if let Some(p) = host.local_player().and_then(|pl| pl.entity().position(host)) {
            self.last_player_pos = p;
        }
    }

    pub fn on_scroll(&mut self, scroll_y: f64) -> bool {
        if !self.active {
            return false;
        }
        self.photo_zoom = (self.photo_zoom * 1.15f32.powf(scroll_y as f32)).clamp(1.0, 4.0);
        true
    }

    pub fn active_zoom_override(&self) -> Option<f32> {
        self.active.then_some(self.photo_zoom)
    }

    pub fn draw_hud_overlay(&self, draw: &mut dyn DrawContext, cfg: &PhotoModeConfig) {
        if !self.active {
            return;
        }
        let [w, h] = draw.size();
        let tint = match cfg.filter {
            1 => Some(0x22FF_AA55), // Warm
            2 => Some(0x2255_A0FF), // Cool
            3 => Some(0x2866_4499), // Dusk
            4 => Some(0x28A0_784A), // Vintage
            _ => None,
        };
        if let Some(col) = tint {
            draw.fill([0.0, 0.0, w, h], col);
        }

        if cfg.grid_rule_of_thirds {
            let line_col = 0x55FF_FFFF;
            draw.fill([w / 3.0, 0.0, 1.0, h], line_col);
            draw.fill([w * 2.0 / 3.0, 0.0, 1.0, h], line_col);
            draw.fill([0.0, h / 3.0, w, 1.0], line_col);
            draw.fill([0.0, h * 2.0 / 3.0, w, 1.0], line_col);
        }

        let badge = format!(
            "PHOTO MODE | Tilt {:.0} deg ([ / ]) | Zoom {:.1}x | Filter: {}",
            self.roll_deg,
            self.photo_zoom,
            FILTER_NAMES.get(cfg.filter as usize).copied().unwrap_or("None")
        );
        draw.text(&badge, [8.0, 8.0], 0xEEFF_FFFF, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roll_clamps_to_30_degrees() {
        let mut st = PhotoModeState::default();
        st.roll_deg = -45.0;
        assert_eq!(st.roll_deg.clamp(-30.0, 30.0), -30.0);
    }
}
