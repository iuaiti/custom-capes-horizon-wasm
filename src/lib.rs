//! Custom Capes 4.1.0 ported to Horizon (`mod.wasm`, API 0.2) with 100% clean-room assets.

mod capes;
mod commands;
mod config;
mod gui;
mod physics;
mod render;
mod utilities;

use capes::CapeState;
use capes::loader::{DynamicCapeTextures, make_thumbnail, scan_capes};
use commands::{CommandAction, handle_command, registered_commands};
use config::{MOD_ID, ModConfig, setting_specs};
use gui::wardrobe::{PAUSE_BTN_RECT, SCREEN_ID, TITLE_BTN_RECT, WardrobeScreenState, draw_quick_button, over};
use physics::SimulationManager;
use physics::environment::RegisteredParticles;
use physics::style::{CapeMaterial, CapeShape};
use render::cape_renderer::{render_player_cape, submit_motion_trails};
use utilities::block_outline::{PendingHighlight, submit_outline};
use utilities::crosshair::draw_crosshair;
use utilities::low_fire::{draw_fire_overlay, should_customize};
use utilities::nametag_badge::format_badge_name;
use utilities::photo_mode::PhotoModeState;
use utilities::waypoints::{Waypoint, WaypointStore, WAYPOINT_PALETTE};
use utilities::zoom::ZoomState;

use mod_api::client::widgets::Outcome;
use mod_api::{
    BlockScreenEffect, BlockScreenEffectDrawEvent, BlockHighlightEvent, CalculatePlayerTurnEvent,
    CameraPoseEvent, CameraRollEvent, ClientHost, ClientResourcesReloadedEvent, ClientSetupEvent,
    ClientTickPostEvent, ClientTickPreEvent, CommandEvent, EquipmentSlot,
    ExtractBlockScreenEffectEvent, Flow, GuiLayerPostEvent, GuiLayerPreEvent, Hooks, HudMode,
    InputKeyEvent, KeyAction, KeyRegistration, MouseScrollingEvent, RegisterClientCommandsEvent,
    Registrar, RegistrationContext, RenderNameTagEvent, RenderPlayerPostEvent, RenderPlayerPreEvent,
    ScreenCharTypedPreEvent, ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent,
    ScreenMouseButtonReleasedPreEvent, ScreenMouseDraggedPreEvent, ScreenMouseScrolledPreEvent,
    ScreenRenderPostEvent, SubmitCustomGeometryEvent, Zoom, ZoomEvent,
};

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

struct AppState {
    initialized: bool,
    tick_count: u64,
    last_frame_ms: u64,
    config: ModConfig,
    capes: BTreeMap<String, capes::CapeDefinition>,
    textures: DynamicCapeTextures,
    sims: SimulationManager,
    waypoints: WaypointStore,
    zoom: ZoomState,
    photo: PhotoModeState,
    wardrobe: WardrobeScreenState,
    open_wardrobe_requested: bool,
    reload_capes_requested: bool,
    save_config_requested: bool,
    save_waypoints_requested: bool,
    pending_highlight: Option<PendingHighlight>,
    last_outline_pos: Option<[i32; 3]>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            initialized: false,
            tick_count: 0,
            last_frame_ms: 0,
            config: ModConfig::default(),
            capes: BTreeMap::new(),
            textures: DynamicCapeTextures::default(),
            sims: SimulationManager::default(),
            waypoints: WaypointStore::default(),
            zoom: ZoomState::default(),
            photo: PhotoModeState::default(),
            wardrobe: WardrobeScreenState::default(),
            open_wardrobe_requested: false,
            reload_capes_requested: false,
            save_config_requested: false,
            save_waypoints_requested: false,
            pending_highlight: None,
            last_outline_pos: None,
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

fn current_dimension_str(host: &dyn ClientHost) -> &'static str {
    host.local_player()
        .and_then(|p| p.entity().level(host))
        .map_or("minecraft:overworld", |l| l.dimension_id())
}

fn ensure_loaded_and_sync_textures(host: &mut dyn ClientHost, st: &mut AppState) {
    if !st.initialized {
        st.initialized = true;
        st.config = ModConfig::load_from_files(host.config_files());
        st.config.pull_host_settings(host);
        st.waypoints.load_from_files(host.config_files());
        st.capes = scan_capes(host.data_files());
        if !st.capes.contains_key(&st.config.equipped_cape) {
            st.config.equipped_cape = "royal".to_owned();
        }
        upload_all_thumbnails(host, st);
    }

    if st.reload_capes_requested || st.wardrobe.reload_requested {
        st.reload_capes_requested = false;
        st.wardrobe.reload_requested = false;
        st.textures.free_all(host);
        st.capes = scan_capes(host.data_files());
        upload_all_thumbnails(host, st);
    }

    if st.save_config_requested || st.wardrobe.save_requested {
        st.save_config_requested = false;
        st.wardrobe.save_requested = false;
        st.config.save_to_files(host.config_files());
        st.config.push_host_settings(host);
    }

    if st.save_waypoints_requested || st.wardrobe.save_wp_requested {
        st.save_waypoints_requested = false;
        st.wardrobe.save_wp_requested = false;
        st.waypoints.save_to_files(host.config_files());
    }
}

fn upload_all_thumbnails(host: &mut dyn ClientHost, st: &mut AppState) {
    let mut keys: Vec<String> = st.capes.keys().cloned().collect();
    keys.sort();
    for k in keys.into_iter().take(24) {
        if let Some(def) = st.capes.get(&k) {
            let (rgba, w, h) = def.main.frame_at(0);
            let thumb = make_thumbnail(rgba, w, h);
            let _ = st.textures.ensure_still(
                host,
                &format!("thumb_{k}"),
                &format!("thumb/{k}"),
                thumb.width,
                thumb.height,
                &thumb.rgba,
                st.tick_count,
                &k,
            );
        }
    }
}

fn sync_active_cape_textures(host: &mut dyn ClientHost, st: &mut AppState) {
    let now_ms = host.millis();
    let local_state = host.local_player().and_then(|p| {
        let e = p.entity();
        let l = host.living(e)?;
        Some(CapeState::select(
            e.is_crouching(host).unwrap_or(false),
            e.is_sprinting(host).unwrap_or(false),
            l.is_gliding(host).unwrap_or(false),
            e.is_under_water(host).unwrap_or(false),
            l.health(host).unwrap_or(20.0),
            l.max_health(host).unwrap_or(20.0),
        ))
    }).flatten();

    if let Some(def) = st.capes.get(&st.config.equipped_cape) {
        let pixels = def.pixels_for_state(local_state);
        let (rgba, w, h) = pixels.frame_at(now_ms);
        let fidx = pixels.first_frame_index(now_ms);
        let state_tag = local_state.map_or(99usize, |s| s.index());
        let key_tag = format!("{}:{}:{}", def.id, state_tag, fidx);
        let _ = st.textures.ensure_frame(
            host,
            "active",
            "active",
            w,
            h,
            rgba,
            fidx,
            st.tick_count,
            &key_tag,
        );
        if let Some(glow) = &def.glow {
            let _ = st.textures.ensure_still(
                host,
                "active_glow",
                "active_glow",
                glow.width,
                glow.height,
                &glow.rgba,
                st.tick_count,
                &def.id,
            );
        }
    }

    // Also upload per-player override capes (static frame 0 to keep texture budget compact).
    let assigned: Vec<(String, String)> = st
        .config
        .player_capes
        .iter()
        .map(|(p, c)| (p.clone(), c.clone()))
        .collect();
    for (player_lc, cape_id) in assigned {
        if let Some(def) = st.capes.get(&cape_id) {
            let (rgba, w, h) = def.main.frame_at(now_ms);
            let fidx = def.main.first_frame_index(now_ms);
            let _ = st.textures.ensure_frame(
                host,
                &format!("player_{player_lc}"),
                &format!("p/{player_lc}"),
                w,
                h,
                rgba,
                fidx,
                st.tick_count,
                &format!("{}:{fidx}", def.id),
            );
        }
    }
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
        r.register_key_mapping(
            KeyRegistration::new("zoom", "key.keyboard.c")
                .label("key.custom_capes_hzn.zoom")
                .category("key.categories.custom_capes_hzn"),
        );
        r.register_key_mapping(
            KeyRegistration::new("photo_mode", "key.keyboard.p")
                .label("key.custom_capes_hzn.photo_mode")
                .category("key.categories.custom_capes_hzn"),
        );
        r.register_key_mapping(
            KeyRegistration::new("waypoint_quick", "key.keyboard.b")
                .label("key.custom_capes_hzn.waypoint_quick")
                .category("key.categories.custom_capes_hzn"),
        );

        for spec in setting_specs() {
            let _ = r.register_setting(spec);
        }

        let _ = PARTICLES.set(RegisteredParticles::register_all(r));
    }

    fn client_setup(&self, _host: &mut dyn ClientHost, _event: &mut ClientSetupEvent) {}

    fn client_resources_reloaded(&self, _host: &mut dyn ClientHost, _event: &mut ClientResourcesReloadedEvent) {
        with_state(|st| {
            st.reload_capes_requested = true;
        });
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPreEvent) {
        let want_close = with_state(|st| {
            st.tick_count = st.tick_count.wrapping_add(1);
            ensure_loaded_and_sync_textures(host, st);
            st.photo.apply_pending_host_transitions(host, &st.config.photo_mode);

            if st.open_wardrobe_requested {
                st.open_wardrobe_requested = false;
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

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        if !host.playing() {
            return;
        }
        let now_ms = host.millis();
        with_state(|st| {
            st.config.pull_host_settings(host);
            sync_active_cape_textures(host, st);

            // Step photo mode movement & quick bindings.
            if let Some(cam) = host.camera() {
                st.photo.tick_controls(host, cam.yaw, cam.pitch);
            }

            if host.consume_click(MOD_ID, "waypoint_quick") {
                if let Some(player) = host.local_player() {
                    let pos = player.entity().position(host).unwrap_or([0.0, 64.0, 0.0]);
                    let dim = current_dimension_str(host).to_owned();
                    let idx = st.waypoints.items.len() + 1;
                    let col = WAYPOINT_PALETTE[idx % WAYPOINT_PALETTE.len()];
                    st.waypoints.add(Waypoint {
                        name: format!("Point {idx}"),
                        x: pos[0],
                        y: pos[1],
                        z: pos[2],
                        dimension: dim,
                        rgb: col,
                        visible: true,
                        is_death: false,
                        created_ms: now_ms,
                    });
                    st.save_waypoints_requested = true;
                }
            }

            // Track local player simulation, particles, and auto death waypoints.
            if let Some(player) = host.local_player() {
                let ent = player.entity();
                let eid = ent.id();
                let pos = ent.position(host).unwrap_or([0.0, 64.0, 0.0]);
                let vel = ent.velocity(host).unwrap_or([0.0; 3]);
                let body_yaw = ent.body_yaw(host).unwrap_or(0.0);
                let head_yaw = ent.head_yaw(host).unwrap_or(body_yaw);
                let crouching = ent.is_crouching(host).unwrap_or(false);
                let sprinting = ent.is_sprinting(host).unwrap_or(false);
                let riding = ent.is_passenger(host).unwrap_or(false);
                let in_water = ent.is_in_water(host).unwrap_or(false);
                let under_water = ent.is_under_water(host).unwrap_or(false);
                let on_fire = ent.is_on_fire(host).unwrap_or(false);
                let level = ent.level(host);
                let bpos = [pos[0].floor() as i32, pos[1].floor() as i32, pos[2].floor() as i32];
                let in_rain = level.and_then(|l| l.is_raining_at(host, bpos)).unwrap_or(false);
                let thundering = level.and_then(|l| l.is_thundering(host)).unwrap_or(false);
                let dim = level.map_or("minecraft:overworld", |l| l.dimension_id());

                let (gliding, health) = host
                    .living(ent)
                    .map(|l| (l.is_gliding(host).unwrap_or(false), l.health(host).unwrap_or(20.0)))
                    .unwrap_or((false, 20.0));

                st.waypoints.track_death_transition(
                    health,
                    pos,
                    dim,
                    now_ms,
                    &st.config.waypoints,
                    host.config_files(),
                );

                let shape = CapeShape::from_index(st.config.shape as usize);
                let mat = CapeMaterial::from_index(st.config.material as usize);
                let motion_scale = f32::from(st.config.motion) / 100.0;
                let sim = st.sims.step_player(
                    eid,
                    st.tick_count,
                    0.05,
                    pos,
                    [vel[0] as f32, vel[1] as f32, vel[2] as f32],
                    body_yaw,
                    head_yaw - body_yaw,
                    crouching,
                    sprinting,
                    gliding,
                    riding,
                    in_water,
                    under_water,
                    in_rain,
                    thundering,
                    on_fire,
                    dim,
                    shape,
                    mat,
                    motion_scale,
                    st.config.cloth_physics,
                    st.config.cape_fx,
                );

                if st.config.capes_enabled {
                    let effect = st.config.effect_kind();
                    if let Some(pkeys) = PARTICLES.get() {
                        sim.env.maybe_spawn_particles(host, st.tick_count, pos, body_yaw, effect, pkeys);
                    }
                }
            }

            if st.tick_count % 120 == 0 {
                st.sims.prune_stale(st.tick_count);
            }
            st.last_outline_pos = None;
        });
    }

    fn render_player_pre(&self, _host: &dyn ClientHost, event: &mut RenderPlayerPreEvent<'_>) -> Flow {
        let should_hide = with_state(|st| {
            resolve_player_cape_id(&st.config, event.who.name, event.who.local).is_some()
        });
        if should_hide {
            let _ = event.hidden.hide_named("cape");
        }
        Flow::Continue
    }

    fn render_player_post(&self, host: &dyn ClientHost, event: &mut RenderPlayerPostEvent<'_>) {
        let now_ms = host.millis();
        with_state(|st| {
            let Some(cape_id) = resolve_player_cape_id(&st.config, event.who.name, event.who.local).map(str::to_owned) else {
                return;
            };
            let Some(def) = st.capes.get(&cape_id) else {
                return;
            };
            let eid = event.player.id;
            let sprite = if event.who.local {
                st.textures.sprite_for("active").map(str::to_owned)
            } else {
                st.textures
                    .sprite_for(&format!("player_{}", event.who.name.to_ascii_lowercase()))
                    .map(str::to_owned)
                    .or_else(|| st.textures.sprite_for("active").map(str::to_owned))
            };
            let Some(sprite_name) = sprite else {
                return;
            };
            let glow_sprite = if event.who.local && st.config.glow_enabled && def.glow.is_some() {
                st.textures.sprite_for("active_glow").map(str::to_owned)
            } else {
                None
            };

            let (world_pos, vel, crouching, sprinting, riding, in_water, under_water, on_fire, gliding, wearing_elytra) =
                if let Some(ent) = host.entity(eid) {
                    let wp = ent.position(host).unwrap_or([0.0, 64.0, 0.0]);
                    let v = ent.velocity(host).unwrap_or([0.0; 3]);
                    let cr = ent.is_crouching(host).unwrap_or(false);
                    let sp = ent.is_sprinting(host).unwrap_or(false);
                    let rd = ent.is_passenger(host).unwrap_or(false);
                    let iw = ent.is_in_water(host).unwrap_or(false);
                    let uw = ent.is_under_water(host).unwrap_or(false);
                    let of = ent.is_on_fire(host).unwrap_or(false);
                    let (gl, el) = host
                        .living(ent)
                        .map(|l| {
                            let is_gl = l.is_gliding(host).unwrap_or(false);
                            let has_el = l
                                .equipment(host, EquipmentSlot::Chest)
                                .is_some_and(|stk| stk.item().id(host).contains("elytra"));
                            (is_gl, has_el)
                        })
                        .unwrap_or((false, false));
                    (wp, [v[0] as f32, v[1] as f32, v[2] as f32], cr, sp, rd, iw, uw, of, gl, el)
                } else {
                    ([0.0; 3], [0.0; 3], false, false, false, false, false, false, false, false)
                };

            let shape = st.config.cape_shape();
            let mat = st.config.cape_material();
            let motion_scale = f32::from(st.config.motion) / 100.0;
            let use_cloth = st.config.cloth_physics;
            let fx = st.config.cape_fx;
            let cfg_clone = st.config.clone();
            let accent = def.accent_rgb;
            let dim = current_dimension_str(host);

            let sim = if event.who.local {
                st.sims
                    .players
                    .entry(eid)
                    .or_insert_with(|| physics::PlayerCapeSim::new(shape, eid))
            } else {
                st.sims.step_player(
                    eid,
                    st.tick_count,
                    0.025,
                    world_pos,
                    vel,
                    event.player.body_yaw,
                    event.player.head_yaw,
                    crouching,
                    sprinting,
                    gliding,
                    riding,
                    in_water,
                    under_water,
                    false,
                    false,
                    on_fire,
                    dim,
                    shape,
                    mat,
                    motion_scale,
                    use_cloth,
                    fx,
                )
            };

            let spd = if cfg_clone.cloth_physics { sim.cloth.avg_speed } else { sim.stick.speed };
            if event.who.local {
                sim.env.maybe_play_rustle(host, now_ms, spd, world_pos, cfg_clone.cape_sounds);
            }

            render_player_cape(
                event.draw,
                event.parts,
                &sprite_name,
                glow_sprite.as_deref(),
                &sim.cloth,
                &sim.stick,
                &sim.env,
                &cfg_clone,
                eid,
                gliding,
                wearing_elytra,
                event.player.body_yaw,
                world_pos,
                &mut sim.trail,
                accent,
                now_ms,
            );
        });
    }

    fn zoom(&self, host: &dyn ClientHost, _event: &mut ZoomEvent) -> Option<Zoom> {
        let now_ms = host.millis();
        with_state(|st| {
            let pz = st.photo.active_zoom_override();
            st.zoom.sample_zoom(now_ms, &st.config.zoom, pz)
        })
    }

    fn mouse_scrolling(&self, _host: &mut dyn ClientHost, event: &mut MouseScrollingEvent) -> Flow {
        let handled = with_state(|st| {
            if st.photo.on_scroll(event.scroll[1]) {
                true
            } else {
                st.zoom.on_scroll(event.scroll[1], &st.config.zoom)
            }
        });
        if handled { Flow::Cancel } else { Flow::Continue }
    }

    fn calculate_player_turn(&self, _host: &dyn ClientHost, event: &mut CalculatePlayerTurnEvent) {
        with_state(|st| {
            event.mouse_sensitivity *= st.zoom.turn_scale(&st.config.zoom);
        });
    }

    fn camera_pose(&self, _host: &dyn ClientHost, event: &mut CameraPoseEvent<'_>) {
        with_state(|st| {
            if st.photo.active {
                event.position[0] += st.photo.offset[0];
                event.position[1] += st.photo.offset[1];
                event.position[2] += st.photo.offset[2];
                event.yaw += st.photo.yaw_offset;
                event.pitch = (event.pitch + st.photo.pitch_offset).clamp(-89.0, 89.0);
            }
        });
    }

    fn camera_roll(&self, _host: &dyn ClientHost, event: &mut CameraRollEvent) {
        with_state(|st| {
            if st.photo.active {
                event.roll = st.photo.roll_deg;
            }
        });
    }

    fn block_highlight(&self, _host: &dyn ClientHost, event: &mut BlockHighlightEvent) -> Flow {
        with_state(|st| {
            st.pending_highlight = Some(PendingHighlight {
                pos: event.pos,
                state: event.state,
            });
            if st.config.block_outline.enabled || st.config.block_outline.ore_highlights {
                Flow::Cancel
            } else {
                Flow::Continue
            }
        })
    }

    fn submit_custom_geometry(&self, host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        let dim_id = current_dimension_str(host);
        with_state(|st| {
            // 1. Custom block outline / ore highlights
            let pending = st.pending_highlight.take();
            submit_outline(host, event.draw, pending, &st.config.block_outline);

            // 2. Waypoints in 3D world
            st.waypoints.submit_world_markers(
                event.draw,
                event.view.camera,
                dim_id,
                event.view.game_time,
                &st.config.waypoints,
            );

            // 3. Cape motion trails
            if st.config.capes_enabled && st.config.motion_trail {
                submit_motion_trails(event.draw, st.sims.players.values().map(|s| &s.trail));
            }
        });
    }

    fn render_name_tag(&self, host: &dyn ClientHost, event: &mut RenderNameTagEvent<'_>) {
        if event.kind != "minecraft:player" {
            return;
        }
        let pname = host
            .entity(event.entity_id)
            .and_then(|e| e.name(host))
            .unwrap_or_default();
        let is_local = host
            .local_player()
            .is_some_and(|p| p.entity().id() == event.entity_id);
        with_state(|st| {
            if resolve_player_cape_id(&st.config, &pname, is_local).is_some() {
                let current_text = event.text.as_deref().unwrap_or(&pname);
                if let Some(decorated) = format_badge_name(current_text, &st.config.nametag_badge) {
                    *event.text = Some(decorated);
                }
            }
        });
    }

    fn extract_block_screen_effect(
        &self,
        _host: &dyn ClientHost,
        event: &mut ExtractBlockScreenEffectEvent,
    ) -> Flow {
        if event.effect != BlockScreenEffect::Fire {
            return Flow::Continue;
        }
        with_state(|st| {
            if should_customize(&st.config.low_fire) {
                event.custom_draw = true;
            }
        });
        Flow::Continue
    }

    fn block_screen_effect_draw(&self, _host: &dyn ClientHost, event: &mut BlockScreenEffectDrawEvent<'_>) {
        if event.effect != BlockScreenEffect::Fire {
            return;
        }
        with_state(|st| {
            if should_customize(&st.config.low_fire) {
                draw_fire_overlay(event.draw, &st.config.low_fire);
                event.replace_vanilla = true;
            }
        });
    }

    fn register_client_commands(&self, _host: &mut dyn ClientHost, event: &mut RegisterClientCommandsEvent<'_>) {
        event.commands.extend(registered_commands());
    }

    fn command(&self, host: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow {
        let now_ms = host.millis();
        let mut actions = Vec::new();
        let handled = with_state(|st| {
            let cape_ids: Vec<String> = st.capes.keys().cloned().collect();
            let h = handle_command(
                host,
                event.command,
                &mut st.config,
                &cape_ids,
                &mut st.waypoints,
                now_ms,
                &mut actions,
            );
            for act in actions {
                match act {
                    CommandAction::OpenWardrobe => st.open_wardrobe_requested = true,
                    CommandAction::ReloadCapes => st.reload_capes_requested = true,
                    CommandAction::SaveConfig => st.save_config_requested = true,
                    CommandAction::SaveWaypoints => st.save_waypoints_requested = true,
                    CommandAction::TogglePhotoMode => st.photo.request_toggle(&st.config.photo_mode),
                }
            }
            h
        });
        if handled { Flow::Cancel } else { Flow::Continue }
    }

    fn gui_layer_pre(&self, host: &dyn ClientHost, event: &mut GuiLayerPreEvent<'_>) -> Flow {
        if event.layer == "minecraft:crosshair" && host.hud_mode() == HudMode::AllVisible {
            let cancel = with_state(|st| st.config.crosshair.enabled);
            if cancel {
                return Flow::Cancel;
            }
        }
        Flow::Continue
    }

    fn gui_layer_post(&self, host: &dyn ClientHost, event: &mut GuiLayerPostEvent<'_>) {
        if !host.playing() {
            return;
        }
        with_state(|st| {
            if event.layer == "minecraft:crosshair" && host.hud_mode() == HudMode::AllVisible {
                draw_crosshair(&mut *event.draw, &st.config.crosshair);
            }
            if event.layer == "minecraft:hotbar" {
                if host.hud_mode() == HudMode::AllVisible {
                    st.waypoints.draw_hud(host, &mut *event.draw, &st.config.waypoints);
                }
                st.photo.draw_hud_overlay(&mut *event.draw, &st.config.photo_mode);
            }
        });
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        let sid = event.screen.id;
        with_state(|st| {
            if host.mod_screen() == Some(SCREEN_ID) {
                st.wardrobe.render(
                    &mut *event.draw,
                    host,
                    event.screen.mouse,
                    &st.config,
                    &st.capes,
                    &st.textures,
                    &st.waypoints,
                    &st.photo,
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
        let now_ms = host.millis();
        let dim = current_dimension_str(host);
        let pos = host.local_player().and_then(|p| p.entity().position(host));
        let sid = event.screen.id;
        let mouse = event.screen.mouse;
        let btn = event.button;
        let mods = event.modifiers;

        let cancel = with_state(|st| {
            if host.mod_screen() == Some(SCREEN_ID) {
                let (handled, actions) = st.wardrobe.handle_mouse_press(host, mouse, btn, mods);
                st.wardrobe.apply_actions(
                    host,
                    actions,
                    &mut st.config,
                    &mut st.waypoints,
                    &mut st.photo,
                    pos,
                    dim,
                    now_ms,
                );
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

    fn screen_mouse_button_released_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() != Some(SCREEN_ID) {
            return Flow::Continue;
        }
        let handled = with_state(|st| {
            st.wardrobe.wp_name_widgets.mouse_released(event.button).handled()
        });
        if handled { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_mouse_dragged_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseDraggedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() != Some(SCREEN_ID) {
            return Flow::Continue;
        }
        let handled = with_state(|st| {
            st.wardrobe
                .wp_name_widgets
                .mouse_dragged(host, event.screen.mouse, event.button)
                .handled()
        });
        if handled { Flow::Cancel } else { Flow::Continue }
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
        let handled = with_state(|st| {
            if event.key == "key.keyboard.escape" {
                st.wardrobe.close_requested = true;
                return true;
            }
            let out = st
                .wardrobe
                .wp_name_widgets
                .key_pressed(host, event.key, event.modifiers);
            if matches!(out, Outcome::Pressed(id) if id == st.wardrobe.close_btn) {
                st.wardrobe.close_requested = true;
                return true;
            }
            out.handled()
        });
        if handled { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_char_typed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenCharTypedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() != Some(SCREEN_ID) {
            return Flow::Continue;
        }
        let handled = with_state(|st| st.wardrobe.wp_name_widgets.char_typed(host, event.c).handled());
        if handled { Flow::Cancel } else { Flow::Continue }
    }

    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        let zoom_key = host
            .mod_key(MOD_ID, "zoom")
            .map_or_else(|| "key.keyboard.c".to_owned(), |(k, _)| k);
        let wardrobe_key = host
            .mod_key(MOD_ID, "wardrobe")
            .map_or_else(|| "key.keyboard.k".to_owned(), |(k, _)| k);
        let photo_key = host
            .mod_key(MOD_ID, "photo_mode")
            .map_or_else(|| "key.keyboard.p".to_owned(), |(k, _)| k);

        let playing = host.playing() && host.current_screen().is_none();

        if event.key == zoom_key {
            with_state(|st| match event.action {
                KeyAction::Press => {
                    if playing {
                        st.zoom.set_holding(true, &st.config.zoom);
                    }
                }
                KeyAction::Release => {
                    st.zoom.set_holding(false, &st.config.zoom);
                }
                KeyAction::Repeat => {}
            });
        } else if event.action == KeyAction::Press && playing {
            if event.key == wardrobe_key {
                with_state(|st| st.wardrobe.reset_for_open());
                host.mod_screen_open(SCREEN_ID);
            } else if event.key == photo_key {
                with_state(|st| st.photo.request_toggle(&st.config.photo_mode));
            }
        }
    }
}
