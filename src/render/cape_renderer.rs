//! 3D cape mesh builder & renderer using Horizon's `BlockEntityDrawContext` and `WorldDrawContext`.

use crate::capes::loader::CapeTextureBinding;
use crate::config::ModConfig;
use crate::physics::cloth::{CapeCloth, CapeTrail, StickSimulation};
use crate::physics::environment::CapeEnvironment;
use crate::physics::math::{Vec3, deg_to_rad};
use crate::physics::style::{
    cape_uv_back, cape_uv_edge_bottom, cape_uv_edge_left, cape_uv_edge_right,
    cape_uv_edge_top, cape_uv_front,
};
use mod_api::{BlockEntityDrawContext, HumanoidPart, PosedParts, WorldDepth, WorldDrawContext, WorldQuad};

const PX: f32 = 1.0 / 16.0;
const FULLBRIGHT: u32 = 0x00F0_00F0;

fn quad_front_and_back(
    draw: &mut dyn BlockEntityDrawContext,
    tex: &CapeTextureBinding,
    p00: Vec3,
    p10: Vec3,
    p11: Vec3,
    p01: Vec3,
    uv_back: [f32; 4],
    uv_front: [f32; 4],
    tint: u32,
) {
    // Outward back-of-cape face (+Z facing viewer behind player)
    let _ = draw.quad(
        &tex.sprite,
        [
            [p00.x, p00.y, p00.z],
            [p01.x, p01.y, p01.z],
            [p11.x, p11.y, p11.z],
            [p10.x, p10.y, p10.z],
        ],
        tex.map_uv(uv_back),
        tint,
    );
    // Inner face (-Z facing player torso)
    let z_off = -0.55 * PX;
    let _ = draw.quad(
        &tex.sprite,
        [
            [p10.x, p10.y, p10.z + z_off],
            [p11.x, p11.y, p11.z + z_off],
            [p01.x, p01.y, p01.z + z_off],
            [p00.x, p00.y, p00.z + z_off],
        ],
        tex.map_uv(uv_front),
        tint,
    );
}

#[allow(clippy::too_many_arguments)]
fn sample_grid_point(
    col: usize,
    row: usize,
    stretch: f32,
    cloth: &CapeCloth,
    stick: &StickSimulation,
    use_cloth: bool,
    env: &CapeEnvironment,
) -> Vec3 {
    let raw = if use_cloth {
        cloth.vertex(col, row)
    } else {
        let t = (row as f32 / 16.0).clamp(0.0, 1.0);
        let sp = stick.sample(t);
        let x = col as f32 - 5.0;
        let y = (row as f32) * stretch;
        Vec3::new(x, y, sp.x)
    };
    let z_base = 2.2 + raw.z.max(0.0);
    // Subtle music beat shimmer when music_pulse > 0
    let pulse = env.music_pulse * 0.25 * (row as f32 / 16.0);
    Vec3::new(raw.x * PX, raw.y * PX, (z_base + pulse) * PX)
}

#[allow(clippy::too_many_arguments)]
pub fn render_player_cape(
    draw: &mut dyn BlockEntityDrawContext,
    parts: Option<&PosedParts>,
    binding: &CapeTextureBinding,
    glow_binding: Option<&CapeTextureBinding>,
    cloth: &CapeCloth,
    stick: &StickSimulation,
    env: &CapeEnvironment,
    cfg: &ModConfig,
    entity_seed: u32,
    gliding: bool,
    wearing_elytra: bool,
    wearing_chestplate: bool,
    body_yaw_deg: f32,
    world_pos: [f64; 3],
    trail: &mut CapeTrail,
    accent_rgb: u32,
    now_ms: u64,
) {
    let shape = cfg.cape_shape();
    let stretch = shape.stretch();
    let rows = shape.rows();
    let orig_light = draw.light();

    draw.push();
    // Convert from feet-up (+Y up, +Z front) into vanilla LivingEntityRenderer ModelPart frame (+Y down, -Z front, feet at +1.501).
    draw.scale([1.0, -1.0, -1.0]);
    draw.translate([0.0, -1.501, 0.0]);

    if let Some(body) = parts.and_then(|p| p.get(HumanoidPart::Body)) {
        draw.translate([body.pose.x * PX, body.pose.y * PX, body.pose.z * PX]);
        // ModelPart rotates Z then Y then X in radians -> degrees.
        let zr = body.pose.z_rot.to_degrees();
        let yr = body.pose.y_rot.to_degrees();
        let xr = body.pose.x_rot.to_degrees();
        if zr.abs() > 0.01 {
            draw.rotate_about([0.0, 0.0, 1.0], zr, [0.0, 0.0, 0.0]);
        }
        if yr.abs() > 0.01 {
            draw.rotate_about([0.0, 1.0, 0.0], yr, [0.0, 0.0, 0.0]);
        }
        if xr.abs() > 0.01 {
            draw.rotate_about([1.0, 0.0, 0.0], xr, [0.0, 0.0, 0.0]);
        }
        if (body.pose.x_scale - 1.0).abs() > 1e-3
            || (body.pose.y_scale - 1.0).abs() > 1e-3
            || (body.pose.z_scale - 1.0).abs() > 1e-3
        {
            draw.scale([body.pose.x_scale, body.pose.y_scale, body.pose.z_scale]);
        }
    }

    if wearing_chestplate {
        // Offset backward/down in body ModelPart space matching vanilla CapeLayer / Horizon perspective.rs
        draw.translate([0.0, 0.053125, 0.06875]);
    }

    if wearing_elytra {
        if cfg.elytra_cape_wings {
            render_elytra_wings(draw, binding, 0xFF_FFFF, gliding, cloth.avg_speed);
        }
        draw.pop();
        return;
    }

    // Build 11 x 17 vertex lattice in ModelPart blocks.
    let mut grid = [[Vec3::ZERO; 17]; 11];
    for c in 0..=10 {
        for r in 0..=rows {
            grid[c][r] = sample_grid_point(c, r, stretch, cloth, stick, cfg.cloth_physics, env);
        }
    }

    // Slight darkening when soaked by rain/water (`CapeWet`).
    let wet_mul = 1.0 - env.wetness * 0.22;
    let tint_ch = (wet_mul * 255.0).round().clamp(140.0, 255.0) as u32;
    let cape_tint = (tint_ch << 16) | (tint_ch << 8) | tint_ch;

    let render_mesh = |draw: &mut dyn BlockEntityDrawContext, tex: &CapeTextureBinding, tint: u32| {
        let th = -0.55 * PX;
        for r in 0..rows {
            for c in 0..10 {
                if !shape.solid(c, r, cfg.wear_tear, entity_seed) {
                    continue;
                }
                let p00 = grid[c][r];
                let p10 = grid[c + 1][r];
                let p11 = grid[c + 1][r + 1];
                let p01 = grid[c][r + 1];

                quad_front_and_back(
                    draw,
                    tex,
                    p00,
                    p10,
                    p11,
                    p01,
                    cape_uv_back(c, r),
                    cape_uv_front(c, r),
                    tint,
                );

                // Side / top / bottom thickness edges where adjacent cells are empty
                if c == 0 || !shape.solid(c - 1, r, cfg.wear_tear, entity_seed) {
                    let _ = draw.quad(
                        &tex.sprite,
                        [
                            [p00.x, p00.y, p00.z + th],
                            [p01.x, p01.y, p01.z + th],
                            [p01.x, p01.y, p01.z],
                            [p00.x, p00.y, p00.z],
                        ],
                        tex.map_uv(cape_uv_edge_left(r)),
                        tint,
                    );
                }
                if c == 9 || !shape.solid(c + 1, r, cfg.wear_tear, entity_seed) {
                    let _ = draw.quad(
                        &tex.sprite,
                        [
                            [p10.x, p10.y, p10.z],
                            [p11.x, p11.y, p11.z],
                            [p11.x, p11.y, p11.z + th],
                            [p10.x, p10.y, p10.z + th],
                        ],
                        tex.map_uv(cape_uv_edge_right(r)),
                        tint,
                    );
                }
                if r == 0 || !shape.solid(c, r - 1, cfg.wear_tear, entity_seed) {
                    let _ = draw.quad(
                        &tex.sprite,
                        [
                            [p00.x, p00.y, p00.z + th],
                            [p00.x, p00.y, p00.z],
                            [p10.x, p10.y, p10.z],
                            [p10.x, p10.y, p10.z + th],
                        ],
                        tex.map_uv(cape_uv_edge_top(c)),
                        tint,
                    );
                }
                if r + 1 == rows || !shape.solid(c, r + 1, cfg.wear_tear, entity_seed) {
                    let _ = draw.quad(
                        &tex.sprite,
                        [
                            [p01.x, p01.y, p01.z],
                            [p01.x, p01.y, p01.z + th],
                            [p11.x, p11.y, p11.z + th],
                            [p11.x, p11.y, p11.z],
                        ],
                        tex.map_uv(cape_uv_edge_bottom(c)),
                        tint,
                    );
                }

                // Flowing bottom fringe tassels on Tassels shape
                if shape.is_tassel_column(c) && r == shape.hem(c) {
                    let drop = Vec3::new(0.0, 2.2 * PX, 0.35 * PX);
                    quad_front_and_back(
                        draw,
                        tex,
                        p01,
                        p11,
                        p11.add(drop),
                        p01.add(drop),
                        cape_uv_back(c, 15),
                        cape_uv_front(c, 15),
                        tint,
                    );
                }
            }
        }
    };

    render_mesh(draw, binding, cape_tint);

    // Clean-room animated enchanted glint shimmer overlay (BlockEntityDrawContext::set_glint is absent at Horizon f1bb66f)
    if cfg.enchanted_glint {
        draw.set_light(FULLBRIGHT);
        let phase = (now_ms as f32) * 0.0042;
        let z_off = 0.08 * PX;
        let th_off = -0.63 * PX;
        for r in 0..rows {
            for c in 0..10 {
                if !shape.solid(c, r, cfg.wear_tear, entity_seed) {
                    continue;
                }
                let wave = ((c as f32 * 0.55) + (r as f32 * 0.38) - phase).sin();
                if wave <= 0.42 {
                    continue;
                }
                let p00 = grid[c][r];
                let p10 = grid[c + 1][r];
                let p11 = grid[c + 1][r + 1];
                let p01 = grid[c][r + 1];
                let shimmer = if wave > 0.78 { 0xE8B8FF } else { 0x9F64FF };
                let _ = draw.quad(
                    &binding.sprite,
                    [
                        [p00.x, p00.y, p00.z + z_off],
                        [p01.x, p01.y, p01.z + z_off],
                        [p11.x, p11.y, p11.z + z_off],
                        [p10.x, p10.y, p10.z + z_off],
                    ],
                    binding.map_uv(cape_uv_back(c, r)),
                    shimmer,
                );
                let _ = draw.quad(
                    &binding.sprite,
                    [
                        [p10.x, p10.y, p10.z + th_off],
                        [p11.x, p11.y, p11.z + th_off],
                        [p01.x, p01.y, p01.z + th_off],
                        [p00.x, p00.y, p00.z + th_off],
                    ],
                    binding.map_uv(cape_uv_front(c, r)),
                    shimmer,
                );
            }
        }
        draw.set_light(orig_light);
    }

    // Optional emissive glow overlay pass at fullbright light
    if cfg.glow_enabled {
        if let Some(glow_tex) = glow_binding {
            draw.set_light(FULLBRIGHT);
            render_mesh(draw, glow_tex, 0xFF_FFFF);
            draw.set_light(orig_light);
        }
    }

    // Subtle water bead droplets (`CapeFxRenderer`)
    if cfg.cape_fx && !env.beads.is_empty() {
        draw.set_light(FULLBRIGHT);
        let bead_uv = binding.map_uv([1.0, 1.0, 2.0, 2.0]);
        for b in &env.beads {
            let bx = b.x_px * PX;
            let by = b.y_px * PX;
            let bz = (2.45 + b.size * 0.3) * PX;
            let s = (0.35 * b.size) * PX;
            let _ = draw.quad(
                &binding.sprite,
                [
                    [bx - s, by - s, bz],
                    [bx - s, by + s, bz],
                    [bx + s, by + s, bz],
                    [bx + s, by - s, bz],
                ],
                bead_uv,
                0x88D8FF,
            );
        }
        draw.set_light(orig_light);
    }

    draw.pop();

    // Record world-space trailing quad when moving fast for translucent rendering in `submit_custom_geometry`.
    if cfg.motion_trail {
        let speed = if cfg.cloth_physics { cloth.avg_speed } else { stick.speed };
        let yaw_rad = deg_to_rad(body_yaw_deg) as f64;
        let (sy, cy) = yaw_rad.sin_cos();
        let back_x = -sy * 0.25;
        let back_z = cy * 0.25;
        let right_x = cy * 0.30;
        let right_z = sy * 0.30;
        let top_y = world_pos[1] + 1.42;
        let bot_y = world_pos[1] + 0.50;
        trail.push_if_fast(
            now_ms,
            speed,
            [
                [world_pos[0] + back_x - right_x, top_y, world_pos[2] + back_z - right_z],
                [world_pos[0] + back_x - right_x, bot_y, world_pos[2] + back_z - right_z],
                [world_pos[0] + back_x + right_x, bot_y, world_pos[2] + back_z + right_z],
                [world_pos[0] + back_x + right_x, top_y, world_pos[2] + back_z + right_z],
            ],
            accent_rgb,
        );
    }
}

fn render_elytra_wings(
    draw: &mut dyn BlockEntityDrawContext,
    tex: &CapeTextureBinding,
    tint: u32,
    gliding: bool,
    speed: f32,
) {
    let spread = if gliding { 52.0 } else { (14.0 + (speed * 0.4).min(18.0)).clamp(14.0, 32.0) };
    let pitch = if gliding { 24.0 } else { 8.0 };
    // Elytra wing UV: x=22..34, y=0..21 on 64x32 sheet -> scaled * 16
    let u0 = 22.0 / 64.0 * 16.0;
    let u1 = 34.0 / 64.0 * 16.0;
    let v0 = 0.0;
    let v1 = 21.0 / 32.0 * 16.0;
    let mapped_uv = tex.map_uv([u0, v0, u1, v1]);

    for side in [-1.0f32, 1.0f32] {
        draw.push();
        draw.translate([side * 5.0 * PX, 0.0, 2.3 * PX]);
        draw.rotate_about([0.0, 0.0, 1.0], -side * spread, [0.0, 0.0, 0.0]);
        draw.rotate_about([1.0, 0.0, 0.0], pitch, [0.0, 0.0, 0.0]);
        let w = 10.0 * PX;
        let h = 20.0 * PX;
        let x0 = if side < 0.0 { -w } else { 0.0 };
        let x1 = if side < 0.0 { 0.0 } else { w };
        let _ = draw.quad(
            &tex.sprite,
            [
                [x0, 0.0, 0.0],
                [x0, h, 0.0],
                [x1, h, 0.0],
                [x1, 0.0, 0.0],
            ],
            mapped_uv,
            tint,
        );
        draw.pop();
    }
}

pub fn submit_motion_trails<'a>(
    draw: &mut dyn WorldDrawContext,
    trails: impl Iterator<Item = &'a CapeTrail>,
) {
    let mut quads = Vec::new();
    for trail in trails {
        for f in &trail.frames {
            let fade = 1.0 - (f.age_ms as f32 / 280.0).clamp(0.0, 1.0);
            let a = (((f.color >> 24) & 0xFF) as f32 * fade).round() as u32;
            if a > 4 {
                quads.push(WorldQuad::new(
                    f.corners_world,
                    (a << 24) | (f.color & 0x00FF_FFFF),
                    WorldDepth::Tested,
                ));
            }
        }
    }
    if !quads.is_empty() {
        let _ = draw.quads(&quads);
    }
}
