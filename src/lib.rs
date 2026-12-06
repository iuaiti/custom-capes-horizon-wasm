//! Custom Capes 1.1.1 for Horizon (`mod.wasm`, API 0.2, Horizon 8c402229) with 100% clean-room assets.

mod capes;
mod commands;
mod config;
mod gui;
mod physics;
mod render;

use capes::loader::{
    CapeScanJob, CapeTextureBinding, DynamicCapeTextures, builtin_capes_map,
    builtin_glow_sprite_name, builtin_runtime_sprites, builtin_sprite_name,
};
use capes::{CapeOrigin, CapeState};
use commands::{CommandAction, handle_command, registered_commands};
use config::{MOD_ID, ModConfig, setting_specs};
use gui::wardrobe::{
    PAUSE_BTN_RECT, SCREEN_ID, TITLE_BTN_RECT, WardrobeScreenState, draw_quick_button, over,
};
use physics::environment::RegisteredParticles;
use physics::style::{CapeMaterial, CapeShape};
use physics::{CapePhysicsMode, InferredBodyPose, SimulationManager, infer_pose_from_bounds};
use render::cape_renderer::{RenderPoseInfo, render_player_cape, submit_motion_trails};

use mod_api::{
    BlockEntityDrawContext, BlockScreenEffect, ClientHost, ClientResourcesReloadedEvent,
    ClientSetupEvent, ClientStoppingEvent, ClientTickPostEvent, ClientTickPreEvent, CommandEvent,
    DimensionKey, EntityRef, EntityRenderLayer, EntityRenderState, EquipmentSlot,
    ExtractBlockScreenEffectEvent, Flow, Hooks, InputKeyEvent, KeyAction, KeyRegistration,
    LayerTarget, LevelRef, PlayerModel, Pose, PosedParts, RegisterClientCommandsEvent,
    RegisterEntityLayersEvent, RegisterRuntimeSpritesEvent, Registrar, RegistrationContext,
    RenderPlayerPostEvent, ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent,
    ScreenMouseScrolledPreEvent, ScreenRenderPostEvent, SettingChangedEvent,
    SubmitCustomGeometryEvent,
};

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

#[derive(Clone, Copy, Debug)]
struct CapturedRenderState {
    tick_captured: u64,
    pose: Pose,
    is_in_water: bool,
    scale: f32,
    is_upside_down: bool,
    death_time: f32,
    body_rot: f32,
    bed_sleeping: bool,
}

struct CapeStateCaptureLayer;

impl EntityRenderLayer for CapeStateCaptureLayer {
    fn submit(
        &self,
        entity: &EntityRenderState,
        _parts: Option<&PosedParts>,
        _draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        if let Some(living) = entity.living {
            with_state(|st| {
                st.captured_render.insert(
                    entity.id,
                    CapturedRenderState {
                        tick_captured: st.tick_count,
                        pose: living.pose,
                        is_in_water: living.is_in_water,
                        scale: living.scale,
                        is_upside_down: living.is_upside_down,
                        death_time: living.death_time,
                        body_rot: living.body_rot,
                        bed_sleeping: living.bed_orientation.is_some(),
                    },
                );
            });
        }
        Ok(())
    }
}

struct AppState {
    initialized: bool,
    tick_count: u64,
    local_on_fire_until_tick: u64,
    local_under_water_until_tick: u64,
    config: ModConfig,
    last_synced_config: ModConfig,
    json_config_dirty: bool,
    capes: BTreeMap<String, capes::CapeDefinition>,
    scanner: CapeScanJob,
    textures: DynamicCapeTextures,
    sims: SimulationManager,
    captured_render: HashMap<u32, CapturedRenderState>,
    wardrobe: WardrobeScreenState,
    open_wardrobe_requested: bool,
    reload_capes_requested: bool,
    save_config_requested: bool,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            initialized: false,
            tick_count: 0,
            local_on_fire_until_tick: 0,
            local_under_water_until_tick: 0,
            config: ModConfig::default(),
            last_synced_config: ModConfig::default(),
            json_config_dirty: false,
            capes: BTreeMap::new(),
            scanner: CapeScanJob::default(),
            textures: DynamicCapeTextures::default(),
            sims: SimulationManager::default(),
            captured_render: HashMap::new(),
            wardrobe: WardrobeScreenState::default(),
            open_wardrobe_requested: false,
            reload_capes_requested: false,
            save_config_requested: false,
        }
    }
}

static STATE: Mutex<Option<AppState>> = Mutex::new(None);
static PARTICLES: OnceLock<RegisteredParticles> = OnceLock::new();

fn lock_state() -> MutexGuard<'static, Option<AppState>> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn with_state<R>(f: impl FnOnce(&mut AppState) -> R) -> R {
    let mut g = lock_state();
    f(g.get_or_insert_with(AppState::default))
}

fn resolve_player_cape_id<'a>(cfg: &'a ModConfig, player_name: &str, local: bool) -> Option<&'a str> {
    if !cfg.capes_enabled {
        return None;
    }
    let lc = player_name.to_ascii_lowercase();
    if let Some(assigned) = cfg.player_capes.get(&lc) {
        return Some(assigned.as_str());
    }
    if local {
        Some(cfg.equipped_cape.as_str())
    } else {
        None
    }
}

fn level_dimension_id(host: &dyn ClientHost, level: Option<LevelRef>) -> Cow<'static, str> {
    let Some(level) = level else {
        return Cow::Borrowed("minecraft:overworld");
    };
    let key = level.dimension();
    if key == DimensionKey::OVERWORLD {
        Cow::Borrowed("minecraft:overworld")
    } else if key == DimensionKey::NETHER {
        Cow::Borrowed("minecraft:the_nether")
    } else if key == DimensionKey::END {
        Cow::Borrowed("minecraft:the_end")
    } else {
        key.id(host)
            .map_or(Cow::Borrowed("minecraft:overworld"), Cow::Owned)
    }
}

fn current_dimension_str(host: &dyn ClientHost) -> Cow<'static, str> {
    let level = host.local_player().and_then(|p| p.entity().level(host));
    level_dimension_id(host, level)
}

fn scan_priority_ids(cfg: &ModConfig) -> Vec<String> {
    let mut out = Vec::with_capacity(1 + cfg.player_capes.len());
    out.push(cfg.equipped_cape.clone());
    for id in cfg.player_capes.values() {
        if !out.contains(id) {
            out.push(id.clone());
        }
    }
    out
}

fn ensure_loaded_and_sync_textures(host: &mut dyn ClientHost, st: &mut AppState) {
    if !st.initialized {
        st.initialized = true;
        st.config = ModConfig::load_from_files(host.config_files());
        st.config.pull_host_settings(host);
        st.last_synced_config = st.config.clone();
        st.capes = builtin_capes_map();
        st.reload_capes_requested = false;
        st.wardrobe.reload_requested = false;
        st.scanner.start(scan_priority_ids(&st.config));
        return;
    }

    if st.reload_capes_requested || st.wardrobe.reload_requested {
        st.reload_capes_requested = false;
        st.wardrobe.reload_requested = false;
        st.textures.reset();
        st.capes = builtin_capes_map();
        st.scanner.start(scan_priority_ids(&st.config));
        return;
    }

    if st.save_config_requested || st.wardrobe.save_requested {
        st.save_config_requested = false;
        st.wardrobe.save_requested = false;
        st.config.push_changed_host_settings(&st.last_synced_config, host);
        if st.config.json_fields_differ(&st.last_synced_config) {
            st.json_config_dirty = true;
        }
        st.last_synced_config = st.config.clone();
    } else if st.scanner.is_active() {
        let done = st
            .scanner
            .step(host.data_files(), &mut st.capes, || host.millis(), 25);
        if done && !st.capes.contains_key(&st.config.equipped_cape) {
            st.config.equipped_cape = "royal".to_owned();
            st.last_synced_config.equipped_cape = "royal".to_owned();
        }
    }
}

fn entity_in_water(
    host: &dyn ClientHost,
    ent: EntityRef,
    captured: Option<CapturedRenderState>,
) -> bool {
    if let Some(in_water) = ent.is_in_water(host) {
        return in_water;
    }
    if let Some(c) = captured {
        return c.is_in_water;
    }
    ent.fluid_heights(host).is_some_and(|fluids| {
        fluids
            .iter()
            .any(|(id, height)| id == "minecraft:water" && *height > 0.0)
    })
}

fn entity_under_water(
    host: &dyn ClientHost,
    ent: EntityRef,
    in_water: bool,
    visually_swimming: bool,
    local: bool,
    tick_count: u64,
    under_water_until: u64,
) -> bool {
    ent.eye_fluid(host)
        .flatten()
        .is_some_and(|id| id == "minecraft:water")
        || (local && tick_count <= under_water_until)
        || (in_water && visually_swimming)
}

fn pose_tuple_from_mod_pose(pose: Pose, bed_sleeping: bool, gliding: bool) -> (bool, bool, bool, bool, f32) {
    if bed_sleeping || pose == Pose::Sleeping {
        return (false, false, true, false, 0.2);
    }
    match pose {
        Pose::SpinAttack => (false, false, false, true, 0.6),
        Pose::Swimming => (true, false, false, false, 0.6),
        Pose::FallFlying => (!gliding, false, false, false, 0.6),
        Pose::Crouching => (false, true, false, false, 1.5),
        _ => (false, false, false, false, 1.8),
    }
}

/// Resolves `(visually_swimming, crouching, sleeping, spin_attack, unscaled_height)` across both
/// singleplayer (`ent.pose`) and multiplayer (`EntityRenderLayer` + `entity_bounding_box`).
fn resolve_player_pose(
    host: &dyn ClientHost,
    ent: EntityRef,
    gliding: bool,
    captured: Option<CapturedRenderState>,
    prefer_captured: bool,
) -> (bool, bool, bool, bool, f32) {
    if prefer_captured {
        if let Some(c) = captured {
            return pose_tuple_from_mod_pose(c.pose, c.bed_sleeping, gliding);
        }
    }
    if let Some(pose_str) = ent.pose(host) {
        return match pose_str {
            "sleeping" => (false, false, true, false, 0.2),
            "spin_attack" => (false, false, false, true, 0.6),
            "swimming" => (true, false, false, false, 0.6),
            "fall_flying" => (!gliding, false, false, false, 0.6),
            "crouching" => (false, true, false, false, 1.5),
            _ => (false, false, false, false, 1.8),
        };
    }
    if let Some(bounds) = ent.bounding_box(host) {
        return match infer_pose_from_bounds(bounds) {
            InferredBodyPose::Sleeping => (false, false, true, false, 0.2),
            InferredBodyPose::Horizontal => {
                if captured.is_some_and(|c| c.pose == Pose::SpinAttack) {
                    (false, false, false, true, 0.6)
                } else {
                    (!gliding, false, false, false, 0.6)
                }
            }
            InferredBodyPose::Crouching => (false, true, false, false, 1.5),
            InferredBodyPose::Standing => (false, false, false, false, 1.8),
        };
    }
    if let Some(c) = captured {
        return pose_tuple_from_mod_pose(c.pose, c.bed_sleeping, gliding);
    }
    (false, false, false, false, 1.8)
}

fn entity_sprinting(
    host: &dyn ClientHost,
    ent: EntityRef,
    vel: [f32; 3],
    crouching: bool,
    visually_swimming: bool,
    gliding: bool,
) -> bool {
    ent.is_sprinting(host).unwrap_or_else(|| {
        !crouching
            && !visually_swimming
            && !gliding
            && (vel[0] * vel[0] + vel[2] * vel[2]) > 0.058
    })
}

fn sync_active_cape_textures(
    host: &mut dyn ClientHost,
    st: &mut AppState,
    local_state: Option<CapeState>,
) {
    let now_ms = host.millis();

    if let Some(def) = st
        .capes
        .get(&st.config.equipped_cape)
        .or_else(|| st.capes.get("royal"))
    {
        let has_state_override = local_state.is_some_and(|s| def.states[s.index()].is_some());
        if def.origin == CapeOrigin::Builtin && !has_state_override {
            st.textures.bind_static(
                "active",
                &format!("builtin:{}", def.id),
                builtin_sprite_name(&def.id),
                64,
                32,
            );
            st.textures.bind_static(
                "active_glow",
                &format!("builtin_glow:{}", def.id),
                builtin_glow_sprite_name(&def.id),
                64,
                32,
            );
        } else {
            let pixels = def.pixels_for_state(local_state);
            let (rgba, w, h) = pixels.frame_at(now_ms);
            let fidx = pixels.first_frame_index(now_ms);
            let state_tag = local_state.map_or(99usize, |s| s.index());
            let key_tag = format!("dyn:{}:{}:{}", def.id, state_tag, fidx);
            st.textures
                .bind_dynamic_region("active", &key_tag, 0, 0, 256, 128, w, h, rgba);
            if let Some(glow) = &def.glow {
                st.textures.bind_dynamic_region(
                    "active_glow",
                    &format!("dyn_glow:{}", def.id),
                    256,
                    0,
                    256,
                    128,
                    glow.width,
                    glow.height,
                    &glow.rgba,
                );
            } else {
                st.textures.clear_slot("active_glow");
            }
        }
    }

    // Bind per-player local overrides (built-ins via static runtime sprites, custom via composite mod_image slots).
    let assigned: Vec<(String, String)> = st
        .config
        .player_capes
        .iter()
        .map(|(p, c)| (p.clone(), c.clone()))
        .collect();
    for (player_lc, cape_id) in assigned {
        if let Some(def) = st.capes.get(&cape_id) {
            if def.origin == CapeOrigin::Builtin {
                st.textures.bind_static(
                    &format!("player_{player_lc}"),
                    &format!("builtin:{}", def.id),
                    builtin_sprite_name(&def.id),
                    64,
                    32,
                );
            } else {
                let (rgba, w, h) = def.main.frame_at(now_ms);
                let fidx = def.main.first_frame_index(now_ms);
                st.textures.bind_dynamic_player_slot(
                    &player_lc,
                    &format!("dynp:{}:{fidx}", def.id),
                    w,
                    h,
                    rgba,
                );
            }
        }
    }

    st.textures.flush(host);
}

#[derive(Default)]
pub struct CustomCapesMod;

#[mod_api::horizon_mod]
impl Hooks for CustomCapesMod {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        r.register_key_mapping(
            KeyRegistration::new("wardrobe", "key.keyboard.k")
                .label("key.custom_capes_hzn.wardrobe")
                .category("key.categories.custom_capes_hzn"),
        );

        for spec in setting_specs() {
            let _ = r.register_setting(spec);
        }

        let _ = PARTICLES.set(RegisteredParticles::register_all(r));
    }

    fn register_runtime_sprites(
        &self,
        _cx: &RegistrationContext,
        event: &mut RegisterRuntimeSpritesEvent<'_>,
    ) {
        event.sprites.extend(builtin_runtime_sprites());
    }

    fn register_entity_layers(
        &self,
        _cx: &RegistrationContext,
        event: &mut RegisterEntityLayersEvent<'_>,
    ) {
        let layer = Arc::new(CapeStateCaptureLayer);
        let _ = event
            .layers
            .add(LayerTarget::Player(PlayerModel::Wide), layer.clone());
        let _ = event
            .layers
            .add(LayerTarget::Player(PlayerModel::Slim), layer);
    }

    fn client_setup(&self, _host: &mut dyn ClientHost, _event: &mut ClientSetupEvent) {}

    fn client_resources_reloaded(
        &self,
        _host: &mut dyn ClientHost,
        _event: &mut ClientResourcesReloadedEvent,
    ) {
        with_state(|st| {
            st.reload_capes_requested = true;
        });
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPreEvent) {
        let want_close = with_state(|st| {
            st.tick_count = st.tick_count.wrapping_add(1);
            ensure_loaded_and_sync_textures(host, st);

            if st.open_wardrobe_requested {
                st.open_wardrobe_requested = false;
                let _ = host.close_screen();
                st.wardrobe.reset_for_open();
                host.mod_screen_open(SCREEN_ID);
            }

            if st.wardrobe.close_requested {
                st.wardrobe.close_requested = false;
                true
            } else {
                false
            }
        });
        if want_close {
            host.mod_screen_close(SCREEN_ID);
        }
    }

    fn setting_changed(&self, host: &mut dyn ClientHost, event: &mut SettingChangedEvent<'_>) {
        if event.mod_id != MOD_ID {
            return;
        }
        with_state(|st| {
            if st.config.pull_single_host_setting(host, event.key) {
                st.last_synced_config = st.config.clone();
            }
        });
    }

    fn client_stopping(&self, host: &mut dyn ClientHost, _event: &mut ClientStoppingEvent) {
        with_state(|st| {
            if st.initialized && st.json_config_dirty {
                st.config.save_to_files(host.config_files());
                st.json_config_dirty = false;
                st.last_synced_config = st.config.clone();
            }
        });
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        if !host.playing() {
            return;
        }
        with_state(|st| {
            // Step local player cape physics simulation and emit ambient particles.
            let local_state = if let Some(player) = host.local_player() {
                let ent = player.entity();
                let eid = ent.id();
                let captured = st
                    .captured_render
                    .get(&eid)
                    .copied()
                    .filter(|c| st.tick_count.saturating_sub(c.tick_captured) <= 2);
                let pos = ent.position(host).unwrap_or([0.0, 64.0, 0.0]);
                let vel = ent.velocity(host).unwrap_or([0.0; 3]);
                let vel_f32 = [vel[0] as f32, vel[1] as f32, vel[2] as f32];
                let fallback_yaw = ent.rotation(host).map_or(0.0, |[yaw, _]| yaw);
                let body_yaw = ent
                    .body_yaw(host)
                    .or_else(|| captured.map(|c| c.body_rot))
                    .unwrap_or(fallback_yaw);
                let head_yaw = ent.head_yaw(host).unwrap_or(fallback_yaw);
                let riding = ent.is_passenger(host).unwrap_or(false);
                let on_ground = ent.on_ground(host).unwrap_or_else(|| vel_f32[1].abs() < 0.08);
                let in_water = entity_in_water(host, ent, captured);
                let on_fire = st.tick_count <= st.local_on_fire_until_tick;
                let level = ent.level(host);
                let bpos = [pos[0].floor() as i32, pos[1].floor() as i32, pos[2].floor() as i32];
                let in_rain = level.and_then(|l| l.is_raining_at(host, bpos)).unwrap_or(false);
                let thundering = level.and_then(|l| l.is_thundering(host)).unwrap_or(false);
                let dim = level_dimension_id(host, level);

                let (gliding, health, max_health) = host
                    .living(ent)
                    .map(|l| {
                        (
                            l.is_gliding(host).unwrap_or(false),
                            l.health(host).unwrap_or(20.0),
                            l.max_health(host).unwrap_or(20.0),
                        )
                    })
                    .unwrap_or((false, 20.0, 20.0));
                let alive = health > 0.0;

                let (visually_swimming, crouching, _, _, _) =
                    resolve_player_pose(host, ent, gliding, captured, false);
                let sprinting =
                    entity_sprinting(host, ent, vel_f32, crouching, visually_swimming, gliding);
                let under_water = entity_under_water(
                    host,
                    ent,
                    in_water,
                    visually_swimming,
                    true,
                    st.tick_count,
                    st.local_under_water_until_tick,
                );

                let shape = CapeShape::from_index(st.config.shape as usize);
                let mat = CapeMaterial::from_index(st.config.material as usize);
                let motion_scale = f32::from(st.config.motion) / 100.0;
                let sim = st.sims.step_player(
                    eid,
                    st.tick_count,
                    0.05,
                    pos,
                    vel_f32,
                    body_yaw,
                    head_yaw - body_yaw,
                    on_ground,
                    alive,
                    crouching,
                    sprinting,
                    gliding,
                    visually_swimming,
                    riding,
                    in_water,
                    under_water,
                    in_rain,
                    thundering,
                    on_fire,
                    &dim,
                    shape,
                    mat,
                    motion_scale,
                    st.config.physics_mode(),
                    st.config.cape_fx,
                );

                if st.config.capes_enabled {
                    let effect = st.config.effect_kind();
                    if let Some(pkeys) = PARTICLES.get() {
                        sim.env.maybe_spawn_particles(host, st.tick_count, pos, body_yaw, effect, pkeys);
                    }
                }

                CapeState::select(
                    crouching,
                    sprinting,
                    gliding,
                    visually_swimming || under_water,
                    health,
                    max_health,
                )
            } else {
                None
            };

            sync_active_cape_textures(host, st, local_state);

            if st.tick_count % 120 == 0 {
                let tick_now = st.tick_count;
                st.sims.prune_stale(tick_now);
                st.captured_render
                    .retain(|_, v| tick_now.saturating_sub(v.tick_captured) <= 600);
            }
        });
    }

    fn render_player_post(&self, host: &dyn ClientHost, event: &mut RenderPlayerPostEvent<'_>) {
        let now_ms = host.millis();
        with_state(|st| {
            let Some(cape_id) =
                resolve_player_cape_id(&st.config, event.who.name, event.who.local).map(str::to_owned)
            else {
                return;
            };
            let Some(def) = st
                .capes
                .get(&cape_id)
                .or_else(|| event.who.local.then(|| st.capes.get("royal")).flatten())
            else {
                return;
            };
            let eid = event.player.id;
            let binding = if event.who.local {
                st.textures.binding_for("active").cloned()
            } else {
                st.textures
                    .binding_for(&format!("player_{}", event.who.name.to_ascii_lowercase()))
                    .cloned()
                    .or_else(|| st.textures.binding_for("active").cloned())
            }
            .or_else(|| {
                (def.origin == CapeOrigin::Builtin)
                    .then(|| CapeTextureBinding::full(builtin_sprite_name(&def.id), 64, 32))
            });
            let Some(binding) = binding else {
                return;
            };

            let glow_binding = if event.who.local && st.config.glow_enabled && def.glow.is_some() {
                st.textures.binding_for("active_glow").cloned().or_else(|| {
                    (def.origin == CapeOrigin::Builtin)
                        .then(|| CapeTextureBinding::full(builtin_glow_sprite_name(&def.id), 64, 32))
                })
            } else {
                None
            };

            let captured = st
                .captured_render
                .get(&eid)
                .copied()
                .filter(|c| st.tick_count.saturating_sub(c.tick_captured) <= 2);

            let (
                world_pos,
                vel,
                crouching,
                sprinting,
                riding,
                in_water,
                under_water,
                visually_swimming,
                invisible_or_spectator,
                on_fire,
                gliding,
                wearing_elytra,
                wearing_chestplate,
                spin_attack,
                unscaled_height,
            ) = if let Some(ent) = host.entity(eid) {
                let wp = ent.position(host).unwrap_or([0.0, 64.0, 0.0]);
                let v = ent.velocity(host).unwrap_or([0.0; 3]);
                let vf = [v[0] as f32, v[1] as f32, v[2] as f32];
                let rd = ent.is_passenger(host).unwrap_or(false);
                let inv = ent.is_invisible(host).unwrap_or(false);
                let spec = ent.spectator(host).unwrap_or(false);
                let of = if event.who.local {
                    st.tick_count <= st.local_on_fire_until_tick
                } else {
                    false
                };
                let (gl, el, chest) = host
                    .living(ent)
                    .map(|l| {
                        let is_gl = l.is_gliding(host).unwrap_or(false);
                        let (has_el, has_chest) = l
                            .equipment(host, EquipmentSlot::Chest)
                            .filter(|stk| stk.count() > 0)
                            .map(|stk| {
                                let id = stk.item().id(host);
                                let is_el = id.contains("elytra");
                                let is_chest = id != "minecraft:air" && !is_el;
                                (is_el, is_chest)
                            })
                            .unwrap_or((false, false));
                        (is_gl, has_el, has_chest)
                    })
                    .unwrap_or((false, false, false));

                let (vs, cr, sleeping, spin, height) =
                    resolve_player_pose(host, ent, gl, captured, true);
                let iw = entity_in_water(host, ent, captured);
                let uw = entity_under_water(
                    host,
                    ent,
                    iw,
                    vs,
                    event.who.local,
                    st.tick_count,
                    st.local_under_water_until_tick,
                );
                let sp = entity_sprinting(host, ent, vf, cr, vs, gl);
                let hidden = inv || spec || sleeping;
                (
                    wp, vf, cr, sp, rd, iw, uw, vs, hidden, of, gl, el, chest, spin, height,
                )
            } else if let Some(c) = captured {
                let (vs, cr, sleeping, spin, height) =
                    pose_tuple_from_mod_pose(c.pose, c.bed_sleeping, false);
                (
                    [0.0; 3], [0.0; 3], cr, false, false, c.is_in_water,
                    c.is_in_water && vs, vs, sleeping, false, false, false, false, spin, height,
                )
            } else {
                (
                    [0.0; 3], [0.0; 3], false, false, false, false, false, false, false, false,
                    false, false, false, false, 1.8,
                )
            };

            let pose_info = RenderPoseInfo {
                model_scale: captured.map_or(1.0, |c| c.scale),
                is_upside_down: captured.is_some_and(|c| c.is_upside_down),
                spin_attack,
                gliding,
                crouching,
                death_time: captured.map_or(event.player.death_time as f32, |c| c.death_time),
                age: event.player.age,
                unscaled_height,
            };

            let shape = st.config.cape_shape();
            let mat = st.config.cape_material();
            let motion_scale = f32::from(st.config.motion) / 100.0;
            let physics_mode = st.config.physics_mode();
            let fx = st.config.cape_fx;
            let cfg_clone = st.config.clone();
            let accent = def.accent_rgb;
            let dim = current_dimension_str(host);

            let sim = if event.who.local {
                let s = st
                    .sims
                    .players
                    .entry(eid)
                    .or_insert_with(|| physics::PlayerCapeSim::new(shape, eid));
                if !s.vanilla.initialized {
                    s.vanilla.tick(
                        st.tick_count,
                        world_pos,
                        vel,
                        event.player.on_ground,
                        event.player.death_time == 0,
                        visually_swimming,
                        riding,
                        gliding,
                    );
                }
                s
            } else {
                st.sims.step_player(
                    eid,
                    st.tick_count,
                    0.05,
                    world_pos,
                    vel,
                    event.player.body_yaw,
                    event.player.head_yaw,
                    event.player.on_ground,
                    event.player.death_time == 0,
                    crouching,
                    sprinting,
                    gliding,
                    visually_swimming,
                    riding,
                    in_water,
                    under_water,
                    false,
                    false,
                    on_fire,
                    &dim,
                    shape,
                    mat,
                    motion_scale,
                    physics_mode,
                    fx,
                )
            };

            let spd = match cfg_clone.physics_mode() {
                CapePhysicsMode::Vanilla => sim.vanilla.speed_px_s(),
                CapePhysicsMode::Stick => sim.stick.speed,
                CapePhysicsMode::Cloth => sim.cloth.avg_speed,
            };
            if event.who.local {
                sim.env.maybe_play_rustle(host, now_ms, spd, world_pos, cfg_clone.cape_sounds);
            }

            render_player_cape(
                event.draw,
                event.parts,
                &binding,
                glow_binding.as_ref(),
                &sim.vanilla,
                &sim.cloth,
                &sim.stick,
                &sim.env,
                &cfg_clone,
                eid,
                event.player.partial,
                event.player.pitch,
                in_water,
                visually_swimming,
                invisible_or_spectator,
                wearing_elytra,
                wearing_chestplate,
                pose_info,
                event.player.body_yaw,
                world_pos,
                &mut sim.trail,
                accent,
                now_ms,
            );
        });
    }

    fn submit_custom_geometry(&self, _host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        with_state(|st| {
            if st.config.capes_enabled && st.config.motion_trail {
                submit_motion_trails(event.draw, st.sims.players.values().map(|s| &s.trail));
            }
        });
    }

    fn extract_block_screen_effect(
        &self,
        _host: &dyn ClientHost,
        event: &mut ExtractBlockScreenEffectEvent,
    ) -> Flow {
        match event.effect {
            BlockScreenEffect::Fire => {
                with_state(|st| {
                    st.local_on_fire_until_tick = st.tick_count.saturating_add(5);
                });
            }
            BlockScreenEffect::Water => {
                with_state(|st| {
                    st.local_under_water_until_tick = st.tick_count.saturating_add(5);
                });
            }
            _ => {}
        }
        Flow::Continue
    }

    fn register_client_commands(
        &self,
        _host: &mut dyn ClientHost,
        event: &mut RegisterClientCommandsEvent<'_>,
    ) {
        event.commands.extend(registered_commands());
    }

    fn command(&self, host: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow {
        let mut actions = Vec::new();
        let handled = with_state(|st| {
            let cape_ids: Vec<String> = st.capes.keys().cloned().collect();
            let h = handle_command(
                host,
                event.command,
                &mut st.config,
                &cape_ids,
                &mut actions,
            );
            for act in actions {
                match act {
                    CommandAction::OpenWardrobe => st.open_wardrobe_requested = true,
                    CommandAction::ReloadCapes => st.reload_capes_requested = true,
                    CommandAction::SaveConfig => st.save_config_requested = true,
                }
            }
            h
        });
        if handled { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        let sid = event.screen.id;
        with_state(|st| {
            if host.mod_screen() == Some(SCREEN_ID) {
                st.wardrobe.render(
                    &mut *event.draw,
                    event.screen.mouse,
                    &st.config,
                    &st.capes,
                    &st.textures,
                );
            } else if sid == "paused" {
                draw_quick_button(&mut *event.draw, PAUSE_BTN_RECT, event.screen.mouse);
            } else if sid == "title" {
                draw_quick_button(&mut *event.draw, TITLE_BTN_RECT, event.screen.mouse);
            }
        });
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        let sid = event.screen.id;
        let mouse = event.screen.mouse;
        let btn = event.button;

        let cancel = with_state(|st| {
            if host.mod_screen() == Some(SCREEN_ID) {
                let (handled, actions) = st.wardrobe.handle_mouse_press(mouse, btn);
                st.wardrobe.apply_actions(actions, &mut st.config);
                return handled;
            }
            if btn == 0 && ((sid == "paused" && over(PAUSE_BTN_RECT, mouse)) || (sid == "title" && over(TITLE_BTN_RECT, mouse))) {
                st.open_wardrobe_requested = true;
                return true;
            }
            false
        });
        if cancel { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() != Some(SCREEN_ID) {
            return Flow::Continue;
        }
        let handled = with_state(|st| st.wardrobe.handle_scroll(event.scroll[1], st.capes.len()));
        if handled { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() != Some(SCREEN_ID) {
            return Flow::Continue;
        }
        if event.key == "key.keyboard.escape" {
            with_state(|st| st.wardrobe.close_requested = true);
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        if event.action != KeyAction::Press || !host.playing() || host.observed_screen_id().is_some() {
            return;
        }
        let wardrobe_key = host
            .mod_key(MOD_ID, "wardrobe")
            .map_or_else(|| "key.keyboard.k".to_owned(), |(k, _)| k);

        if event.key == wardrobe_key {
            with_state(|st| st.wardrobe.reset_for_open());
            host.mod_screen_open(SCREEN_ID);
        }
    }
}
