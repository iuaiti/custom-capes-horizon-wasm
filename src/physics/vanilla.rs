//! Exact Vanilla Minecraft cape kinematics ported from Horizon's `AvatarBob`, `ClientAvatarState`, and `ElytraAnimation`.

use std::f32::consts::PI as PI_F32;
use std::f64::consts::PI;

pub const ELYTRA_RESTING: [f32; 3] = [PI_F32 / 12.0, 0.0, -PI_F32 / 12.0];

/// Cape simulation mode selectable in Wardrobe, Mod Options, and `/capes physics`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum CapePhysicsMode {
    Vanilla = 0,
    Stick = 1,
    Cloth = 2,
}

impl CapePhysicsMode {
    pub const LABELS: [&'static str; 3] = ["Vanilla", "Classic Stick", "Cloth 11x17"];

    pub fn from_index(idx: usize) -> Self {
        match idx {
            1 => Self::Stick,
            2 => Self::Cloth,
            _ => Self::Vanilla,
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "vanilla" | "mc" | "rigid" => Some(Self::Vanilla),
            "stick" | "classic" | "simple" => Some(Self::Stick),
            "cloth" | "verlet" | "physics" => Some(Self::Cloth),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        Self::LABELS[self as usize]
    }
}

/// Vanilla Minecraft `ClientAvatarState` / `AvatarBob` cloak lag, walk bobbing, swim blend, and glide ramp.
#[derive(Clone, Debug)]
pub struct VanillaCapeState {
    pub initialized: bool,
    pub pos: [f64; 3],
    pub pos_o: [f64; 3],
    pub cloak: [f64; 3],
    pub cloak_o: [f64; 3],
    pub walk_dist: f32,
    pub walk_dist_o: f32,
    pub bob: f32,
    pub bob_o: f32,
    pub swim: f32,
    pub swim_o: f32,
    pub elytra_old: [f32; 3],
    pub elytra_angles: [f32; 3],
    pub fall_fly_ticks: u32,
    pub last_tick_stepped: u64,
}

impl Default for VanillaCapeState {
    fn default() -> Self {
        Self::new()
    }
}

impl VanillaCapeState {
    pub fn new() -> Self {
        Self {
            initialized: false,
            pos: [0.0; 3],
            pos_o: [0.0; 3],
            cloak: [0.0; 3],
            cloak_o: [0.0; 3],
            walk_dist: 0.0,
            walk_dist_o: 0.0,
            bob: 0.0,
            bob_o: 0.0,
            swim: 0.0,
            swim_o: 0.0,
            elytra_old: ELYTRA_RESTING,
            elytra_angles: ELYTRA_RESTING,
            fall_fly_ticks: 0,
            last_tick_stepped: 0,
        }
    }

    /// Advances vanilla cloak & elytra simulation by one 20 Hz game tick.
    /// Idempotent per `tick_count` so remote players rendered at high FPS still step cleanly at 20 Hz.
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        tick_count: u64,
        pos: [f64; 3],
        vel: [f32; 3],
        on_ground: bool,
        alive: bool,
        crouching: bool,
        swimming: bool,
        riding: bool,
        gliding: bool,
    ) {
        if self.initialized && self.last_tick_stepped == tick_count {
            return;
        }
        self.last_tick_stepped = tick_count;

        if !self.initialized || !pos.iter().all(|c| c.is_finite()) {
            self.initialized = true;
            self.pos = pos;
            self.pos_o = pos;
            self.cloak = pos;
            self.cloak_o = pos;
            self.walk_dist = 0.0;
            self.walk_dist_o = 0.0;
            self.bob = 0.0;
            self.bob_o = 0.0;
            self.swim = if swimming { 1.0 } else { 0.0 };
            self.swim_o = self.swim;
            self.elytra_old = ELYTRA_RESTING;
            self.elytra_angles = ELYTRA_RESTING;
            self.fall_fly_ticks = 0;
            return;
        }

        let prev_pos = self.pos;
        self.pos_o = prev_pos;
        self.pos = pos;
        self.walk_dist_o = self.walk_dist;
        self.cloak_o = self.cloak;

        let dx = (pos[0] - prev_pos[0]) as f32;
        let dz = (pos[2] - prev_pos[2]) as f32;
        let horiz = (dx * dx + dz * dz).sqrt();
        if horiz.is_finite() && horiz < 10.0 && !riding {
            self.walk_dist += horiz * 0.6;
        }

        // `ClientAvatarState.moveCloak`: ease a quarter toward current position, or snap if > 10 blocks.
        let teleported = (0..3).any(|i| {
            let dp = pos[i] - prev_pos[i];
            !dp.is_finite() || dp.abs() > 10.0
        });
        if teleported {
            self.pos_o = pos;
            self.cloak = pos;
            self.cloak_o = pos;
        } else {
            for i in 0..3 {
                let d = pos[i] - self.cloak[i];
                if !d.is_finite() || d.abs() > 10.0 {
                    self.cloak[i] = pos[i];
                    self.cloak_o[i] = pos[i];
                } else {
                    self.cloak[i] += d * 0.25;
                }
            }
        }

        // `AbstractClientPlayer.updateBob` / `rideTick.resetBob`
        if riding {
            self.bob_o = self.bob;
            self.bob = 0.0;
        } else {
            let horiz_vel = (vel[0] * vel[0] + vel[2] * vel[2]).sqrt();
            let speed = if horiz.is_finite() && horiz < 10.0 {
                horiz_vel.max(horiz)
            } else {
                horiz_vel
            };
            let target = if on_ground && alive && !swimming {
                speed.clamp(0.0, 0.1)
            } else {
                0.0
            };
            self.bob_o = self.bob;
            self.bob += (target - self.bob) * 0.4;
        }

        // `SwimAnimation.tick`
        self.swim_o = self.swim;
        self.swim = if swimming {
            (self.swim + 0.09).min(1.0)
        } else {
            (self.swim - 0.09).max(0.0)
        };

        // `ElytraAnimation.tick` (`mobs.rs:5099-5127`)
        self.elytra_old = self.elytra_angles;
        let elytra_target = if gliding {
            let len = (vel[0] * vel[0] + vel[1] * vel[1] + vel[2] * vel[2]).sqrt();
            let ratio = if vel[1] < 0.0 && len > 0.0 {
                1.0 - (-vel[1] / len).clamp(0.0, 1.0).powf(1.5)
            } else {
                1.0
            };
            [
                PI_F32 / 12.0 + (PI_F32 / 9.0 - PI_F32 / 12.0) * ratio,
                0.0,
                -PI_F32 / 12.0 + (-PI_F32 / 2.0 + PI_F32 / 12.0) * ratio,
            ]
        } else if crouching {
            [PI_F32 * 2.0 / 9.0, 0.087_266_46, -PI_F32 / 4.0]
        } else {
            ELYTRA_RESTING
        };
        for (angle, target) in self.elytra_angles.iter_mut().zip(elytra_target) {
            *angle += (target - *angle) * 0.3;
        }

        // `LivingEntityRenderState.fallFlyingTicks`
        self.fall_fly_ticks = if gliding {
            self.fall_fly_ticks.saturating_add(1)
        } else {
            0
        };
    }

    pub fn fall_flying_scale(&self, partial: f32) -> f32 {
        if self.fall_fly_ticks > 0 {
            let p = partial.clamp(0.0, 1.0);
            let ticks = self.fall_fly_ticks as f32 + p;
            (ticks * ticks / 100.0).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    pub fn elytra_angles(&self, partial: f32) -> [f32; 3] {
        let p = partial.clamp(0.0, 1.0);
        std::array::from_fn(|i| self.elytra_old[i] + (self.elytra_angles[i] - self.elytra_old[i]) * p)
    }

    /// Computes `[cape_flap, cape_lean, cape_lean2]` in degrees using frame-interpolated `partial`.
    pub fn cape_angles(&self, partial: f32, body_yaw_deg: f32, motion_scale: f32) -> [f32; 3] {
        if !self.initialized {
            return [0.0; 3];
        }
        let p = partial.clamp(0.0, 1.0);
        let a = f64::from(p);
        let d: [f64; 3] = std::array::from_fn(|i| {
            let at_i = self.pos_o[i] + (self.pos[i] - self.pos_o[i]) * a;
            let cloak_i = self.cloak_o[i] + (self.cloak[i] - self.cloak_o[i]) * a;
            cloak_i - at_i
        });

        let fall_flying_scale = self.fall_flying_scale(p);

        let rad = f64::from(body_yaw_deg) * (PI / 180.0);
        let sin = rad.sin();
        let cos = -rad.cos();

        let mut flap = (d[1] as f32 * 10.0).clamp(-6.0, 32.0);
        let lean = ((d[0] * sin + d[2] * cos) as f32 * 100.0 * (1.0 - fall_flying_scale))
            .clamp(0.0, 150.0);
        let lean2 = ((d[0] * cos - d[2] * sin) as f32 * 100.0).clamp(-20.0, 20.0);

        let bob = self.bob_o + (self.bob - self.bob_o) * p;
        let walk = self.walk_dist_o + (self.walk_dist - self.walk_dist_o) * p;
        flap += (walk * 6.0).sin() * 32.0 * bob;

        let m = motion_scale.clamp(0.0, 1.5);
        [flap * m, lean * m, lean2 * m]
    }

    pub fn swim_amount(&self, partial: f32) -> f32 {
        let p = partial.clamp(0.0, 1.0);
        (self.swim_o + (self.swim - self.swim_o) * p).clamp(0.0, 1.0)
    }

    /// Instantaneous movement speed in cape pixels/sec for rustle audio & trail triggers.
    pub fn speed_px_s(&self) -> f32 {
        if !self.initialized {
            return 0.0;
        }
        let dx = (self.pos[0] - self.pos_o[0]) as f32;
        let dy = (self.pos[1] - self.pos_o[1]) as f32;
        let dz = (self.pos[2] - self.pos_o[2]) as f32;
        let dist = (dx * dx + dy * dy + dz * dz).sqrt();
        if dist.is_finite() && dist < 10.0 {
            dist * 20.0 * 16.0
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vanilla_rest_pose_has_zero_angles() {
        let mut st = VanillaCapeState::new();
        st.tick(1, [0.0, 64.0, 0.0], [0.0; 3], true, true, false, false, false, false);
        st.tick(2, [0.0, 64.0, 0.0], [0.0; 3], true, true, false, false, false, false);
        let [flap, lean, lean2] = st.cape_angles(0.5, 0.0, 1.0);
        assert!(flap.abs() < 1e-5);
        assert!(lean.abs() < 1e-5);
        assert!(lean2.abs() < 1e-5);
    }

    #[test]
    fn vanilla_sprint_forward_produces_positive_lean_across_cardinals() {
        // Yaw degrees -> forward unit vector `(dx, dz) = (-sin(yaw), cos(yaw))`
        for yaw in [0.0f32, 90.0, 180.0, 270.0] {
            let rad = (yaw as f64).to_radians();
            let dir_x = -rad.sin();
            let dir_z = rad.cos();
            let mut st = VanillaCapeState::new();
            let mut pos = [0.0, 64.0, 0.0];
            for t in 1..=20u64 {
                pos[0] += dir_x * 0.28;
                pos[2] += dir_z * 0.28;
                st.tick(
                    t,
                    pos,
                    [(dir_x * 0.28) as f32, 0.0, (dir_z * 0.28) as f32],
                    true,
                    true,
                    false,
                    false,
                    false,
                    false,
                );
            }
            let [_, lean0, lean2_0] = st.cape_angles(0.0, yaw, 1.0);
            let [_, lean5, _] = st.cape_angles(0.5, yaw, 1.0);
            let [_, lean1, _] = st.cape_angles(1.0, yaw, 1.0);
            assert!(lean0 > 60.0 && lean0 <= 150.0, "yaw={yaw} lean={lean0}");
            assert!((lean0 - lean5).abs() < 5.0 && (lean5 - lean1).abs() < 5.0);
            assert!(lean2_0.abs() < 1e-3, "pure forward should have ~0 sideways lean, got {lean2_0}");
        }
    }

    #[test]
    fn vanilla_falling_and_jumping_flap_bounds() {
        let mut st = VanillaCapeState::new();
        st.tick(1, [0.0, 100.0, 0.0], [0.0; 3], false, true, false, false, false, false);
        for t in 2..=15u64 {
            st.tick(t, [0.0, 100.0 - (t as f64) * 1.2, 0.0], [0.0, -1.2, 0.0], false, true, false, false, false, false);
        }
        let [fall_flap, _, _] = st.cape_angles(0.5, 0.0, 1.0);
        assert!(fall_flap > 20.0 && fall_flap <= 32.0, "fall_flap={fall_flap}");

        let mut jump = VanillaCapeState::new();
        jump.tick(1, [0.0, 64.0, 0.0], [0.0; 3], false, true, false, false, false, false);
        for t in 2..=8u64 {
            jump.tick(t, [0.0, 64.0 + (t as f64) * 0.4, 0.0], [0.0, 0.4, 0.0], false, true, false, false, false, false);
        }
        let [jump_flap, _, _] = jump.cape_angles(0.5, 0.0, 1.0);
        assert!(jump_flap >= -6.0 && jump_flap < 0.0, "jump_flap={jump_flap}");
    }

    #[test]
    fn vanilla_teleport_over_10_blocks_snaps_cloak() {
        let mut st = VanillaCapeState::new();
        st.tick(1, [0.0, 64.0, 0.0], [0.0; 3], true, true, false, false, false, false);
        st.tick(2, [500.0, 64.0, -300.0], [0.0; 3], true, true, false, false, false, false);
        let [flap, lean, lean2] = st.cape_angles(0.5, 0.0, 1.0);
        assert!(flap.abs() < 1e-5 && lean.abs() < 1e-5 && lean2.abs() < 1e-5);
        assert!((st.cloak[0] - 500.0).abs() < 1e-9);
    }

    #[test]
    fn vanilla_strafe_clamps_lean2() {
        let mut st = VanillaCapeState::new();
        st.tick(1, [0.0, 64.0, 0.0], [0.0; 3], true, true, false, false, false, false);
        for t in 2..=12u64 {
            st.tick(t, [t as f64 * 0.5, 64.0, 0.0], [0.5, 0.0, 0.0], true, true, false, false, false, false);
        }
        let [_, _, lean2] = st.cape_angles(0.5, 0.0, 1.0);
        assert!((lean2 - 20.0).abs() < 1e-3, "expected clamped +20, got {lean2}");
    }

    #[test]
    fn vanilla_gliding_reduces_lean() {
        let mut st = VanillaCapeState::new();
        for t in 1..=20u64 {
            st.tick(t, [0.0, 100.0, t as f64 * 0.5], [0.0, 0.0, 0.5], false, true, false, false, false, true);
        }
        let [_, lean, _] = st.cape_angles(0.5, 0.0, 1.0);
        assert!(lean.abs() < 1e-3, "full fall_flying_scale should clamp lean to 0, got {lean}");
    }

    #[test]
    fn vanilla_elytra_angles_rest_crouch_and_glide() {
        let mut st = VanillaCapeState::new();
        st.tick(1, [0.0, 64.0, 0.0], [0.0; 3], true, true, false, false, false, false);
        assert!((st.elytra_angles(0.5)[2] - ELYTRA_RESTING[2]).abs() < 1e-5);

        for t in 2..=25u64 {
            st.tick(t, [0.0, 64.0, 0.0], [0.0; 3], true, true, true, false, false, false);
        }
        let crouch = st.elytra_angles(1.0);
        assert!(crouch[0] > 0.6 && crouch[2] < -0.7, "crouch={crouch:?}");

        for t in 26..=55u64 {
            st.tick(t, [0.0, 80.0, t as f64], [0.0, 0.0, 1.0], false, true, false, false, false, true);
        }
        let glide = st.elytra_angles(1.0);
        assert!(glide[2] < -1.5, "level glide should spread z_rot near -PI/2, got {glide:?}");
    }
}
