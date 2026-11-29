//! Per-player cape simulation manager tying vanilla, stick/cloth physics, and environmental effects together.

pub mod cloth;
pub mod environment;
pub mod math;
pub mod style;
pub mod vanilla;

use cloth::{CapeCloth, CapeTrail, Medium, StepEnv, StickSimulation};
use environment::CapeEnvironment;
use style::{CapeMaterial, CapeShape};
use std::collections::HashMap;
pub use vanilla::{CapePhysicsMode, InferredBodyPose, VanillaCapeState, infer_pose_from_bounds};

#[derive(Clone, Debug)]
pub struct PlayerCapeSim {
    pub vanilla: VanillaCapeState,
    pub cloth: CapeCloth,
    pub stick: StickSimulation,
    pub env: CapeEnvironment,
    pub trail: CapeTrail,
    pub last_seen_tick: u64,
}

impl PlayerCapeSim {
    pub fn new(shape: CapeShape, entity_id: u32) -> Self {
        Self {
            vanilla: VanillaCapeState::new(),
            cloth: CapeCloth::new(shape),
            stick: StickSimulation::new(),
            env: CapeEnvironment::new(entity_id ^ 0x9E37_79B9),
            trail: CapeTrail::default(),
            last_seen_tick: 0,
        }
    }
}

#[derive(Debug, Default)]
pub struct SimulationManager {
    pub players: HashMap<u32, PlayerCapeSim>,
}

impl SimulationManager {
    #[allow(clippy::too_many_arguments)]
    pub fn step_player(
        &mut self,
        entity_id: u32,
        tick_count: u64,
        dt: f32,
        world_pos: [f64; 3],
        velocity: [f32; 3],
        body_yaw_deg: f32,
        head_yaw_rel_deg: f32,
        on_ground: bool,
        alive: bool,
        crouching: bool,
        sprinting: bool,
        gliding: bool,
        swimming: bool,
        riding: bool,
        in_water: bool,
        under_water: bool,
        in_rain: bool,
        thundering: bool,
        on_fire: bool,
        dim_id: &str,
        shape: CapeShape,
        material: CapeMaterial,
        motion_scale: f32,
        physics_mode: CapePhysicsMode,
        fx_enabled: bool,
    ) -> &mut PlayerCapeSim {
        let sim = self
            .players
            .entry(entity_id)
            .or_insert_with(|| PlayerCapeSim::new(shape, entity_id));
        sim.last_seen_tick = tick_count;

        let medium = if under_water {
            Medium::Underwater
        } else if in_water {
            Medium::Wading
        } else if gliding {
            Medium::Swimming
        } else {
            Medium::Air
        };

        sim.env.tick(
            tick_count,
            in_water || under_water,
            in_rain,
            thundering,
            on_fire,
            dim_id,
            world_pos[1],
            fx_enabled,
        );

        sim.vanilla.tick(
            tick_count,
            world_pos,
            velocity,
            on_ground,
            alive,
            swimming,
            riding,
            gliding,
        );

        if physics_mode != CapePhysicsMode::Vanilla {
            let step_env = StepEnv {
                dt,
                body_yaw_deg,
                head_yaw_rel_deg,
                crouching,
                sprinting,
                gliding,
                riding,
                medium,
                world_pos,
                velocity,
                wind_x: sim.env.wind_x,
                wind_z: sim.env.wind_z,
                wetness: sim.env.wetness,
                nether_heat: sim.env.nether_heat,
                end_float: sim.env.end_float,
                music_pulse: sim.env.music_pulse,
                shape,
                material,
                motion_scale,
            };

            sim.stick.step(&step_env);
            if physics_mode == CapePhysicsMode::Cloth {
                sim.cloth.step(&step_env, Some(&sim.stick));
            }
        }
        sim.trail.tick((dt * 1000.0).round().clamp(1.0, 200.0) as u32);
        sim
    }

    pub fn prune_stale(&mut self, current_tick: u64) {
        self.players.retain(|_, v| current_tick.saturating_sub(v.last_seen_tick) <= 600);
    }
}
