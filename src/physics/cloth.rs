//! 11x17 Verlet cloth mesh simulation + 16-point stick fallback + bilinear surface & motion trail.

use super::math::{Vec2, Vec3, angle_diff_deg, clamp_f32, deg_to_rad, lerp_f32, smooth_noise};
use super::style::{CapeMaterial, CapeShape};

pub const CLOTH_COLS: usize = 11;
pub const CLOTH_ROWS: usize = 17;
pub const CLOTH_COUNT: usize = CLOTH_COLS * CLOTH_ROWS; // 187 vertices

pub const STICK_POINTS: usize = 16;

/// Submergence states matching decompiled StickSimulation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Medium {
    Air = 0,
    Wading = 1,
    Underwater = 2,
    Swimming = 3,
}

#[derive(Clone, Copy, Debug)]
pub struct StepEnv {
    pub dt: f32,
    pub body_yaw_deg: f32,
    pub head_yaw_rel_deg: f32,
    pub crouching: bool,
    pub sprinting: bool,
    pub gliding: bool,
    pub riding: bool,
    pub medium: Medium,
    pub world_pos: [f64; 3],
    pub velocity: [f32; 3],
    pub wind_x: f32,
    pub wind_z: f32,
    pub wetness: f32,
    pub nether_heat: f32,
    pub end_float: f32,
    pub music_pulse: f32,
    pub shape: CapeShape,
    pub material: CapeMaterial,
    pub motion_scale: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpringKind {
    Structural,
    Shear,
    Bend,
}

#[derive(Clone, Copy, Debug)]
struct Spring {
    a: u16,
    b: u16,
    rest: f32,
    kind: SpringKind,
}

/// 11x17 Verlet cloth grid (`CapeCloth.java`). Coordinates are in cape pixels
/// (`16 px = 1 block` in standard units; `col in 0..10` spans `[-5..+5]`, `row in 0..16` spans `[0..16 * stretch]`).
#[derive(Clone, Debug)]
pub struct CapeCloth {
    pub cur: Vec<Vec3>,
    pub prev: Vec<Vec3>,
    springs: Vec<Spring>,
    last_yaw: f32,
    last_lean: f32,
    last_world_pos: [f64; 3],
    stretch: f32,
    initialized: bool,
    phase: f32,
    pub avg_speed: f32,
}

impl CapeCloth {
    #[inline]
    pub fn idx(col: usize, row: usize) -> usize {
        row * CLOTH_COLS + col
    }

    pub fn new(shape: CapeShape) -> Self {
        let stretch = shape.stretch();
        let mut cloth = Self {
            cur: vec![Vec3::ZERO; CLOTH_COUNT],
            prev: vec![Vec3::ZERO; CLOTH_COUNT],
            springs: Vec::with_capacity(CLOTH_COUNT * 6),
            last_yaw: 0.0,
            last_lean: 0.0,
            last_world_pos: [0.0; 3],
            stretch,
            initialized: false,
            phase: 0.0,
            avg_speed: 0.0,
        };
        cloth.reset_shape(shape);
        cloth
    }

    pub fn reset_shape(&mut self, shape: CapeShape) {
        self.stretch = shape.stretch();
        self.springs.clear();
        for row in 0..CLOTH_ROWS {
            for col in 0..CLOTH_COLS {
                let p = Self::rest_vertex(col, row, self.stretch);
                let i = Self::idx(col, row);
                self.cur[i] = p;
                self.prev[i] = p;
            }
        }
        let add_spring = |springs: &mut Vec<Spring>, cur: &[Vec3], a: usize, b: usize, kind: SpringKind| {
            let rest = cur[a].sub(cur[b]).len().max(0.05);
            springs.push(Spring {
                a: a as u16,
                b: b as u16,
                rest,
                kind,
            });
        };
        for r in 0..CLOTH_ROWS {
            for c in 0..CLOTH_COLS {
                let i = Self::idx(c, r);
                if c + 1 < CLOTH_COLS {
                    add_spring(&mut self.springs, &self.cur, i, Self::idx(c + 1, r), SpringKind::Structural);
                }
                if r + 1 < CLOTH_ROWS {
                    add_spring(&mut self.springs, &self.cur, i, Self::idx(c, r + 1), SpringKind::Structural);
                }
                if c + 1 < CLOTH_COLS && r + 1 < CLOTH_ROWS {
                    add_spring(&mut self.springs, &self.cur, i, Self::idx(c + 1, r + 1), SpringKind::Shear);
                    add_spring(&mut self.springs, &self.cur, Self::idx(c + 1, r), Self::idx(c, r + 1), SpringKind::Shear);
                }
                if c + 2 < CLOTH_COLS {
                    add_spring(&mut self.springs, &self.cur, i, Self::idx(c + 2, r), SpringKind::Bend);
                }
                if r + 2 < CLOTH_ROWS {
                    add_spring(&mut self.springs, &self.cur, i, Self::idx(c, r + 2), SpringKind::Bend);
                }
            }
        }
    }

    #[inline]
    fn rest_vertex(col: usize, row: usize, stretch: f32) -> Vec3 {
        let x = col as f32 - 5.0;
        let y = (row as f32) * stretch;
        Vec3::new(x, y, 0.0)
    }

    /// Transform non-pinned vertices around the torso pivot when player body yaw or crouch lean changes rapidly.
    fn apply_frame_rotation(&mut self, yaw_delta_deg: f32, lean_delta_deg: f32) {
        let dy = deg_to_rad(yaw_delta_deg);
        let dl = deg_to_rad(lean_delta_deg);
        let (sy, cy) = dy.sin_cos();
        let (sl, cl) = dl.sin_cos();

        for i in CLOTH_COLS..CLOTH_COUNT {
            for v in [&mut self.cur[i], &mut self.prev[i]] {
                // Rotate about Y (yaw lag)
                let rx = v.x * cy - v.z * sy;
                let rz = v.x * sy + v.z * cy;
                // Rotate about X (crouch lean change)
                let ry = v.y * cl - rz * sl;
                let rz2 = v.y * sl + rz * cl;
                v.x = rx;
                v.y = ry;
                v.z = rz2;
            }
        }
    }

    pub fn step(&mut self, env: &StepEnv, stick: Option<&StickSimulation>) {
        if (env.shape.stretch() - self.stretch).abs() > 1e-4 {
            self.reset_shape(env.shape);
        }
        let target_lean = if env.crouching { 25.0 } else { 0.0 };
        if !self.initialized {
            self.initialized = true;
            self.last_yaw = env.body_yaw_deg;
            self.last_lean = target_lean;
            self.last_world_pos = env.world_pos;
            return;
        }

        // Convert world movement delta into cape pixels (16 px = 1 block).
        let dx_w = (env.world_pos[0] - self.last_world_pos[0]) as f32 * 16.0;
        let dy_w = (env.world_pos[1] - self.last_world_pos[1]) as f32 * 16.0;
        let dz_w = (env.world_pos[2] - self.last_world_pos[2]) as f32 * 16.0;
        self.last_world_pos = env.world_pos;

        // Teleport > 128 px (8 blocks) -> snap rest pose immediately.
        if dx_w * dx_w + dy_w * dy_w + dz_w * dz_w > 128.0 * 128.0 || !dx_w.is_finite() {
            self.reset_shape(env.shape);
            self.last_yaw = env.body_yaw_deg;
            self.last_lean = target_lean;
            self.avg_speed = 0.0;
            return;
        }

        let dyaw = angle_diff_deg(self.last_yaw, env.body_yaw_deg);
        let dlean = target_lean - self.last_lean;
        self.last_yaw = env.body_yaw_deg;
        self.last_lean = target_lean;

        if dyaw.abs() > 60.0 {
            self.reset_shape(env.shape);
            if let Some(st) = stick {
                self.seed_from_stick(st);
            }
            return;
        }

        self.apply_frame_rotation(dyaw * 0.72, dlean * 0.6);

        let dt = clamp_f32(env.dt, 0.002, 0.05);
        self.phase += dt;
        let mat = env.material.props();
        let motion = clamp_f32(env.motion_scale, 0.0, 1.5);

        // Rotate world displacement into cape-local frame (yaw 0 = south/+Z, 90 = west/-X).
        let yaw_rad = deg_to_rad(env.body_yaw_deg);
        let (sy, cy) = yaw_rad.sin_cos();
        let local_fwd = -dx_w * sy + dz_w * cy;
        let local_right = dx_w * cy + dz_w * sy;
        let wind_fwd = (-env.wind_x * sy + env.wind_z * cy) * 16.0;
        let wind_right = (env.wind_x * cy + env.wind_z * sy) * 16.0;

        let wet_weight = 1.0 + env.wetness * 0.48;
        let gravity = match env.medium {
            Medium::Air => 25.0 * mat.weight * wet_weight * (1.0 - env.end_float * 0.65),
            Medium::Wading => 18.0 * mat.weight,
            Medium::Underwater | Medium::Swimming => 5.5,
        };
        let damping = match env.medium {
            Medium::Underwater | Medium::Swimming => 0.84,
            _ => lerp_f32(0.955, 0.88, 1.0 - mat.slide.min(0.99)),
        };

        let sprint_boost = if env.sprinting { 1.32 } else { 1.0 };
        let head_sway = clamp_f32(env.head_yaw_rel_deg / 90.0, -1.0, 1.0);
        let horiz_speed = (env.velocity[0] * env.velocity[0] + env.velocity[2] * env.velocity[2]).sqrt();
        let vert_vel = clamp_f32(env.velocity[1], -1.5, 1.5);

        let mut speed_sum = 0.0f32;
        for row in 0..CLOTH_ROWS {
            let row_frac = row as f32 / (CLOTH_ROWS - 1) as f32;
            for col in 0..CLOTH_COLS {
                let i = Self::idx(col, row);
                if row == 0 {
                    // Top collar row is pinned cleanly to the player's shoulders.
                    let pin = Self::rest_vertex(col, 0, self.stretch);
                    self.cur[i] = pin;
                    self.prev[i] = pin;
                    continue;
                }

                let cur = self.cur[i];
                let mut vel = cur.sub(self.prev[i]).scale(damping);
                // Inertial drag from player displacement & velocity relative to world.
                vel.x -= local_right * 0.55 * row_frac * motion;
                vel.y += (dy_w * 0.35 - vert_vel * 0.45) * row_frac * motion;
                vel.z += local_fwd * 0.62 * mat.catch_air * sprint_boost * row_frac * motion;

                let flutter_seed = ((col * 31 + row * 17) as u32) ^ 0xA511_E9B3;
                let n1 = smooth_noise(flutter_seed, self.phase * 5.2 + row_frac * 2.5) - 0.5;
                let n2 = smooth_noise(flutter_seed ^ 0x5555, self.phase * 3.8 + col as f32 * 0.4) - 0.5;

                let flutter_amp = mat.flutter
                    * motion
                    * (0.4 + env.music_pulse * 0.8 + (local_fwd.abs() + wind_fwd.abs() + horiz_speed * 6.0) * 0.35)
                    * sprint_boost;
                let ax = wind_right * mat.catch_air + head_sway * 4.0 * row_frac * motion + n1 * flutter_amp * 28.0;
                let ay = gravity - env.nether_heat * 18.0 * row_frac + (if env.medium == Medium::Swimming { -6.0 } else { 0.0 });
                let az = wind_fwd * mat.catch_air + n2 * flutter_amp * 36.0 + if env.gliding { 42.0 * row_frac } else { 0.0 };

                let next = Vec3::new(
                    cur.x + vel.x + ax * dt * dt,
                    cur.y + vel.y + ay * dt * dt,
                    cur.z + vel.z + az * dt * dt,
                )
                .sanitize();

                speed_sum += next.sub(cur).len() / dt;
                self.prev[i] = cur;
                self.cur[i] = next;
            }
        }
        self.avg_speed = self.avg_speed * 0.8 + (speed_sum / (CLOTH_COUNT - CLOTH_COLS) as f32) * 0.2;

        // Constraint relaxation iterations (structural -> shear -> bend) + body collider.
        let shear_k = mat.shear;
        let bend_k = mat.bend;
        for iter in 0..5 {
            for s in &self.springs {
                let a = s.a as usize;
                let b = s.b as usize;
                let stiff = match s.kind {
                    SpringKind::Structural => 0.92,
                    SpringKind::Shear => shear_k,
                    SpringKind::Bend => bend_k,
                };
                let diff = self.cur[b].sub(self.cur[a]);
                let len = diff.len();
                if len < 1e-5 {
                    continue;
                }
                let corr = diff.scale(((len - s.rest) / len) * stiff);
                let pin_a = a < CLOTH_COLS;
                let pin_b = b < CLOTH_COLS;
                if pin_a && !pin_b {
                    self.cur[b] = self.cur[b].sub(corr);
                } else if pin_b && !pin_a {
                    self.cur[a] = self.cur[a].add(corr);
                } else if !pin_a && !pin_b {
                    let half = corr.scale(0.5);
                    self.cur[a] = self.cur[a].add(half);
                    self.cur[b] = self.cur[b].sub(half);
                }
            }
            if iter >= 2 {
                self.solve_body_collision(env);
            }
        }
    }

    fn solve_body_collision(&mut self, env: &StepEnv) {
        // Keep cape vertices cleanly outside player torso (front = -Z in cape local frame, back = +Z).
        // Torso sits around z in [-4.5 .. 0.3], x in [-4.5 .. +4.5], y in [0..14].
        let min_z = if env.riding { 1.4 } else if env.crouching { 0.8 } else { 0.15 };
        for row in 1..CLOTH_ROWS {
            for col in 0..CLOTH_COLS {
                let i = Self::idx(col, row);
                let p = &mut self.cur[i];
                if p.x.abs() < 4.6 && p.y < 14.5 && p.z < min_z {
                    p.z = min_z;
                }
                if p.y < 0.05 * row as f32 {
                    p.y = 0.05 * row as f32;
                }
            }
        }
    }

    fn seed_from_stick(&mut self, stick: &StickSimulation) {
        for r in 0..CLOTH_ROWS {
            let p = stick.sample((r as f32 / (CLOTH_ROWS - 1) as f32).clamp(0.0, 1.0));
            for c in 0..CLOTH_COLS {
                let i = Self::idx(c, r);
                let v = Vec3::new(c as f32 - 5.0 + p.x, r as f32 * self.stretch, p.y.max(0.0));
                self.cur[i] = v;
                self.prev[i] = v;
            }
        }
    }

    pub fn vertex(&self, col: usize, row: usize) -> Vec3 {
        self.cur[Self::idx(col.min(CLOTH_COLS - 1), row.min(CLOTH_ROWS - 1))]
    }
}

/// 16-point Verlet spine stick simulation (`StickSimulation.java`) for Classic mode.
#[derive(Clone, Debug)]
pub struct StickSimulation {
    pub cur: [Vec2; STICK_POINTS],
    pub prev: [Vec2; STICK_POINTS],
    pub last_world_pos: [f64; 3],
    pub last_yaw: f32,
    pub speed: f32,
    initialized: bool,
    segment_len: f32,
}

impl Default for StickSimulation {
    fn default() -> Self {
        Self::new()
    }
}

impl StickSimulation {
    pub fn new() -> Self {
        let mut cur = [Vec2::ZERO; STICK_POINTS];
        for (i, p) in cur.iter_mut().enumerate() {
            *p = Vec2::new(0.0, i as f32);
        }
        Self {
            cur,
            prev: cur,
            last_world_pos: [0.0; 3],
            last_yaw: 0.0,
            speed: 0.0,
            initialized: false,
            segment_len: 1.0,
        }
    }

    pub fn step(&mut self, env: &StepEnv) {
        self.segment_len = env.shape.stretch();
        if !self.initialized {
            self.initialized = true;
            self.last_world_pos = env.world_pos;
            self.last_yaw = env.body_yaw_deg;
            return;
        }
        let dx = (env.world_pos[0] - self.last_world_pos[0]) as f32 * 16.0;
        let dy = (env.world_pos[1] - self.last_world_pos[1]) as f32 * 16.0;
        let dz = (env.world_pos[2] - self.last_world_pos[2]) as f32 * 16.0;
        self.last_world_pos = env.world_pos;
        if dx * dx + dy * dy + dz * dz > 128.0 * 128.0 {
            for (i, p) in self.cur.iter_mut().enumerate() {
                *p = Vec2::new(0.0, i as f32 * self.segment_len);
            }
            self.prev = self.cur;
            return;
        }

        let dt = clamp_f32(env.dt, 0.002, 0.05);
        let yaw_rad = deg_to_rad(env.body_yaw_deg);
        let (sy, cy) = yaw_rad.sin_cos();
        let fwd = -dx * sy + dz * cy;
        let wind_fwd = (-env.wind_x * sy + env.wind_z * cy) * 16.0;
        let gravity = 25.0 * env.material.props().weight;
        let motion = clamp_f32(env.motion_scale, 0.0, 1.5);

        self.cur[0] = Vec2::ZERO;
        self.prev[0] = Vec2::ZERO;
        let mut s_acc = 0.0f32;
        for i in 1..STICK_POINTS {
            let cur = self.cur[i];
            let prev = self.prev[i];
            let vx = (cur.x - prev.x) * 0.92 + (fwd + wind_fwd) * 0.03 * motion;
            let vy = (cur.y - prev.y) * 0.92 + (gravity - dy * 1.5) * dt * dt;
            let next = Vec2::new((cur.x + vx).max(0.0), cur.y + vy);
            s_acc += Vec2::new(next.x - cur.x, next.y - cur.y).length() / dt;
            self.prev[i] = cur;
            self.cur[i] = next;
        }
        self.speed = s_acc / (STICK_POINTS - 1) as f32;

        for _ in 0..8 {
            for i in 0..(STICK_POINTS - 1) {
                let d = Vec2::new(
                    self.cur[i + 1].x - self.cur[i].x,
                    self.cur[i + 1].y - self.cur[i].y,
                );
                let l = d.length().max(1e-5);
                let corr = (l - self.segment_len) / l;
                let cx = d.x * corr;
                let cy = d.y * corr;
                if i == 0 {
                    self.cur[1].x -= cx;
                    self.cur[1].y -= cy;
                } else {
                    self.cur[i].x += cx * 0.5;
                    self.cur[i].y += cy * 0.5;
                    self.cur[i + 1].x -= cx * 0.5;
                    self.cur[i + 1].y -= cy * 0.5;
                }
            }
        }
    }

    /// Sample `[back_z_px, down_y_px]` along normalized `t in [0.0, 1.0]`.
    pub fn sample(&self, t: f32) -> Vec2 {
        let f = clamp_f32(t, 0.0, 1.0) * (STICK_POINTS - 1) as f32;
        let i0 = (f.floor() as usize).min(STICK_POINTS - 1);
        let i1 = (i0 + 1).min(STICK_POINTS - 1);
        let a = f - i0 as f32;
        Vec2::new(
            lerp_f32(self.cur[i0].x, self.cur[i1].x, a),
            lerp_f32(self.cur[i0].y, self.cur[i1].y, a),
        )
    }
}

/// Snapshot ring buffer for translucent cape motion trails (`CapeTrail.java`).
#[derive(Clone, Debug)]
pub struct TrailFrame {
    pub corners_world: [[f64; 3]; 4],
    pub color: u32,
    pub age_ms: u32,
}

#[derive(Clone, Debug, Default)]
pub struct CapeTrail {
    pub frames: Vec<TrailFrame>,
    last_emit_ms: u64,
}

impl CapeTrail {
    pub const MAX_FRAMES: usize = 10;

    pub fn push_if_fast(&mut self, now_ms: u64, speed_px_s: f32, quad_world: [[f64; 3]; 4], accent_rgb: u32) {
        if speed_px_s < 14.0 || now_ms.saturating_sub(self.last_emit_ms) < 45 {
            return;
        }
        self.last_emit_ms = now_ms;
        let alpha = ((clamp_f32((speed_px_s - 14.0) / 14.0, 0.15, 0.65)) * 140.0) as u32;
        self.frames.push(TrailFrame {
            corners_world: quad_world,
            color: (alpha << 24) | (accent_rgb & 0x00FF_FFFF),
            age_ms: 0,
        });
        if self.frames.len() > Self::MAX_FRAMES {
            self.frames.remove(0);
        }
    }

    pub fn tick(&mut self, dt_ms: u32) {
        for f in &mut self.frames {
            f.age_ms = f.age_ms.saturating_add(dt_ms);
        }
        self.frames.retain(|f| f.age_ms < 280);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloth_stays_finite_over_200_steps() {
        let mut cloth = CapeCloth::new(CapeShape::Classic);
        let mut stick = StickSimulation::new();
        let mut env = StepEnv {
            dt: 0.05,
            body_yaw_deg: 0.0,
            head_yaw_rel_deg: 0.0,
            crouching: false,
            sprinting: true,
            gliding: false,
            riding: false,
            medium: Medium::Air,
            world_pos: [0.0, 64.0, 0.0],
            velocity: [0.0, 0.0, 0.25],
            wind_x: 0.2,
            wind_z: 0.5,
            wetness: 0.2,
            nether_heat: 0.0,
            end_float: 0.0,
            music_pulse: 0.0,
            shape: CapeShape::Classic,
            material: CapeMaterial::Cloth,
            motion_scale: 1.0,
        };
        for tick in 0..200 {
            env.world_pos[2] += 0.22;
            env.body_yaw_deg = (tick as f32) * 1.5;
            stick.step(&env);
            cloth.step(&env, Some(&stick));
        }
        for v in &cloth.cur {
            assert!(v.x.is_finite() && v.y.is_finite() && v.z.is_finite());
        }
        assert!(cloth.avg_speed.is_finite());
    }

    #[test]
    fn teleport_resets_cloth_cleanly() {
        let mut cloth = CapeCloth::new(CapeShape::Royal);
        let env = StepEnv {
            dt: 0.05,
            body_yaw_deg: 0.0,
            head_yaw_rel_deg: 0.0,
            crouching: false,
            sprinting: false,
            gliding: false,
            riding: false,
            medium: Medium::Air,
            world_pos: [1000.0, 64.0, 0.0],
            velocity: [0.0; 3],
            wind_x: 0.0,
            wind_z: 0.0,
            wetness: 0.0,
            nether_heat: 0.0,
            end_float: 0.0,
            music_pulse: 0.0,
            shape: CapeShape::Royal,
            material: CapeMaterial::Silk,
            motion_scale: 1.0,
        };
        cloth.step(&env, None);
        assert!(cloth.vertex(0, 16).y > 20.0);
    }
}
