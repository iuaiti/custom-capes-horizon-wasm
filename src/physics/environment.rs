//! Reactive cape environment: weather wind, wetness/beads, Nether/fire FX, rustle sounds, and 9 particle planners.

use crate::config::ParticleEffectKind;
use crate::physics::math::{deg_to_rad, smooth_noise};
use mod_api::{ClientHost, ParticleKey, ParticleOptions, SoundPlay, SoundSource};

#[derive(Clone, Debug)]
pub struct WaterBead {
    pub x_px: f32,
    pub y_px: f32,
    pub size: f32,
    pub vel_y: f32,
    pub life_ticks: u16,
}

#[derive(Clone, Debug)]
pub struct CapeEnvironment {
    pub wetness: f32, // 0.0 (dry) .. 1.0 (soaked)
    pub dry_ticks: u32,
    pub nether_heat: f32,
    pub end_float: f32,
    pub fire_ticks: u32,
    pub wind_x: f32,
    pub wind_z: f32,
    pub music_pulse: f32,
    pub beads: Vec<WaterBead>,
    last_sound_ms: u64,
    last_particle_tick: u64,
    seed: u32,
}

impl Default for CapeEnvironment {
    fn default() -> Self {
        Self::new(0x517C_C1B7)
    }
}

impl CapeEnvironment {
    pub const DRY_TICKS: u32 = 600;
    pub const MAX_BEADS: usize = 22;

    pub fn new(seed: u32) -> Self {
        Self {
            wetness: 0.0,
            dry_ticks: 0,
            nether_heat: 0.0,
            end_float: 0.0,
            fire_ticks: 0,
            wind_x: 0.0,
            wind_z: 0.0,
            music_pulse: 0.0,
            beads: Vec::with_capacity(Self::MAX_BEADS),
            last_sound_ms: 0,
            last_particle_tick: 0,
            seed,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        tick_count: u64,
        in_water: bool,
        in_rain: bool,
        thundering: bool,
        on_fire: bool,
        dim_id: &str,
        altitude_y: f64,
        fx_enabled: bool,
    ) {
        let t = tick_count as f32 * 0.05;
        let wind_base = if thundering {
            0.95
        } else if in_rain {
            0.55
        } else if altitude_y > 120.0 {
            0.42
        } else {
            0.18
        };
        let angle = (smooth_noise(self.seed, t * 0.14) - 0.5) * 6.283;
        let gust = smooth_noise(self.seed ^ 0x9E37_79B9, t * 0.45);
        let mag = wind_base * (0.4 + gust * 0.9);
        self.wind_x = angle.cos() * mag;
        self.wind_z = angle.sin() * mag;

        // Wetness accumulation / drying.
        if in_water {
            self.wetness = 1.0;
            self.dry_ticks = Self::DRY_TICKS;
        } else if in_rain {
            self.wetness = (self.wetness + 0.035).min(0.60);
            self.dry_ticks = Self::DRY_TICKS / 2;
        } else if on_fire && self.wetness > 0.0 {
            self.wetness = (self.wetness - 0.03).max(0.0);
        } else if self.wetness > 0.0 {
            self.dry_ticks = self.dry_ticks.saturating_sub(1);
            self.wetness = (self.wetness - 1.0 / Self::DRY_TICKS as f32).max(0.0);
        }

        let is_nether = dim_id == "minecraft:the_nether" || dim_id.ends_with("nether");
        let is_end = dim_id == "minecraft:the_end" || dim_id.ends_with("end");
        self.nether_heat = if is_nether { 0.85 } else if on_fire { 0.55 } else { 0.0 };
        self.end_float = if is_end { 0.75 } else { 0.0 };
        self.fire_ticks = if on_fire { self.fire_ticks.saturating_add(1) } else { 0 };
        self.music_pulse = (self.music_pulse * 0.90).max(0.0);

        if !fx_enabled {
            self.beads.clear();
            return;
        }

        // Update water droplets running down the back of the cape.
        for b in &mut self.beads {
            b.vel_y = (b.vel_y + 0.05).min(0.65);
            b.y_px += b.vel_y;
            b.life_ticks = b.life_ticks.saturating_add(1);
        }
        self.beads.retain(|b| b.y_px <= 15.8 && b.life_ticks < 90);
        if (in_rain || self.wetness > 0.25) && self.beads.len() < Self::MAX_BEADS && tick_count % 4 == 0 {
            let h = smooth_noise(self.seed.wrapping_add(tick_count as u32), t);
            self.beads.push(WaterBead {
                x_px: (h * 9.0) - 4.5,
                y_px: 1.0 + (h * 5.0),
                size: 0.45 + (h * 0.35),
                vel_y: 0.04,
                life_ticks: 0,
            });
        }
    }

    pub fn maybe_play_rustle(
        &mut self,
        host: &dyn ClientHost,
        now_ms: u64,
        cape_speed_px_s: f32,
        pos: [f64; 3],
        enabled: bool,
    ) {
        if !enabled || cape_speed_px_s < 11.0 {
            return;
        }
        let (cooldown_ms, id, vol, pitch) = if cape_speed_px_s > 26.0 {
            (480u64, "minecraft:item.elytra.flying", 0.14f32, 1.35f32)
        } else if cape_speed_px_s > 18.0 {
            (650u64, "minecraft:entity.phantom.flap", 0.10f32, 1.45f32)
        } else {
            (900u64, "minecraft:entity.phantom.flap", 0.06f32, 1.15f32)
        };
        if now_ms.saturating_sub(self.last_sound_ms) < cooldown_ms {
            return;
        }
        self.last_sound_ms = now_ms;
        let snd = SoundPlay::at(id, SoundSource::Players, pos)
            .with_volume(vol)
            .with_pitch(pitch);
        let _ = host.play_local_sound(&snd, 0);
    }

    pub fn maybe_spawn_particles(
        &mut self,
        host: &mut dyn ClientHost,
        tick_count: u64,
        pos: [f64; 3],
        body_yaw_deg: f32,
        effect: ParticleEffectKind,
        keys: &RegisteredParticles,
    ) {
        let cadence = match effect {
            ParticleEffectKind::CherryBlossom => 4,
            _ => 3,
        };
        if effect == ParticleEffectKind::None
            || tick_count.saturating_sub(self.last_particle_tick) < cadence
        {
            return;
        }
        self.last_particle_tick = tick_count;

        let Some(key) = keys.for_effect(effect) else {
            return;
        };
        let yaw_rad = deg_to_rad(body_yaw_deg);
        let (sy, cy) = yaw_rad.sin_cos();
        // Behind player torso
        let back_x = sy as f64 * 0.35;
        let back_z = -cy as f64 * 0.35;
        let r = smooth_noise(self.seed.wrapping_add(tick_count as u32), tick_count as f32 * 0.37);
        let spread = if effect == ParticleEffectKind::CherryBlossom {
            0.65
        } else {
            0.5
        };
        let jitter_x = (r - 0.5) as f64 * spread;
        let jitter_z =
            (smooth_noise(self.seed ^ 0x1234, tick_count as f32 * 0.53) - 0.5) as f64 * spread;
        let y_at = match effect {
            ParticleEffectKind::CherryBlossom => pos[1] + 0.85 + (r as f64) * 0.70,
            _ => pos[1] + 0.55 + (r as f64) * 0.75,
        };
        let at = [
            pos[0] + back_x + jitter_x,
            y_at,
            pos[2] + back_z + jitter_z,
        ];
        let vel = match effect {
            ParticleEffectKind::Embers | ParticleEffectKind::SoulFire => [0.0, 0.03, 0.0],
            ParticleEffectKind::Snow => [0.0, -0.02, 0.0],
            ParticleEffectKind::CherryBlossom => [0.0, -0.015, 0.0],
            ParticleEffectKind::Notes => [(r as f64), 0.02, 0.0],
            _ => [0.0, 0.015, 0.0],
        };
        let opts = match effect {
            ParticleEffectKind::Glow => ParticleOptions::colored(key, [0.45, 0.85, 1.0, 0.9]),
            _ => ParticleOptions::simple(key),
        };
        let _ = host.add_particle(&opts, at, vel);
    }
}

#[derive(Clone, Debug, Default)]
pub struct RegisteredParticles {
    pub souls: Option<ParticleKey>,
    pub flame: Option<ParticleKey>,
    pub soul_flame: Option<ParticleKey>,
    pub snow: Option<ParticleKey>,
    pub end_rod: Option<ParticleKey>,
    pub heart: Option<ParticleKey>,
    pub note: Option<ParticleKey>,
    pub enchant: Option<ParticleKey>,
    pub glow: Option<ParticleKey>,
    pub cherry_leaves: Option<ParticleKey>,
}

impl RegisteredParticles {
    pub fn register_all(r: &mut dyn mod_api::Registrar) -> Self {
        Self {
            souls: Some(r.particle_key("minecraft:soul")),
            flame: Some(r.particle_key("minecraft:flame")),
            soul_flame: Some(r.particle_key("minecraft:soul_fire_flame")),
            snow: Some(r.particle_key("minecraft:snowflake")),
            end_rod: Some(r.particle_key("minecraft:end_rod")),
            heart: Some(r.particle_key("minecraft:heart")),
            note: Some(r.particle_key("minecraft:note")),
            enchant: Some(r.particle_key("minecraft:enchant")),
            glow: Some(r.particle_key("minecraft:glow")),
            cherry_leaves: Some(r.particle_key("minecraft:cherry_leaves")),
        }
    }

    pub fn for_effect(&self, effect: ParticleEffectKind) -> Option<ParticleKey> {
        match effect {
            ParticleEffectKind::None => None,
            ParticleEffectKind::Souls => self.souls,
            ParticleEffectKind::Embers => self.flame,
            ParticleEffectKind::SoulFire => self.soul_flame,
            ParticleEffectKind::Snow => self.snow,
            ParticleEffectKind::Sparkles => self.end_rod,
            ParticleEffectKind::Hearts => self.heart,
            ParticleEffectKind::Notes => self.note,
            ParticleEffectKind::Magic => self.enchant,
            ParticleEffectKind::Glow => self.glow,
            ParticleEffectKind::CherryBlossom => self.cherry_leaves,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wetness_accumulates_and_dries() {
        let mut env = CapeEnvironment::default();
        env.tick(1, true, false, false, false, "minecraft:overworld", 64.0, true);
        assert!((env.wetness - 1.0).abs() < 1e-5);
        for t in 2..=620 {
            env.tick(t, false, false, false, false, "minecraft:overworld", 64.0, true);
        }
        assert!(env.wetness < 0.05);
    }
}
