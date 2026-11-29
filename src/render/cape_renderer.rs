//! 3D vanilla rigid cape box + optional stick/cloth mesh renderer via `BlockEntityDrawContext` & `WorldDrawContext`.

use crate::capes::loader::CapeTextureBinding;
use crate::config::ModConfig;
use crate::physics::cloth::{CapeCloth, CapeTrail, StickSimulation};
use crate::physics::environment::CapeEnvironment;
use crate::physics::math::{Vec3, deg_to_rad};
use crate::physics::style::{
    CapeShape, cape_uv_back, cape_uv_edge_bottom, cape_uv_edge_left, cape_uv_edge_right,
    cape_uv_edge_top, cape_uv_front,
};
use crate::physics::vanilla::{CapePhysicsMode, VanillaCapeState};
use mod_api::{BlockEntityDrawContext, HumanoidPart, PosedParts, WorldDepth, WorldDrawContext, WorldQuad};

const PX: f32 = 1.0 / 16.0;
const FULLBRIGHT: u32 = 0x00F0_00F0;

/// Draws an exact Vanilla Minecraft `10x16x1` pixel rigid cape box in body-attached cape space.
///
/// Local space (`+X` = player's left, `+Y` = down, `+Z` = player's back) after pivoting at `[0, 0, 2*PX]`:
/// `x in [-5*PX .. +5*PX]`, `y in [0 .. 16*PX]`, `z in [0 .. 1*PX]`.
/// All 6 faces use strictly outward-pointing winding `(c[1] - c[0]) x (c[2] - c[0])` and exact 64x32 UVs.
fn draw_vanilla_cape_box(
    draw: &mut dyn BlockEntityDrawContext,
    tex: &CapeTextureBinding,
    tint: u32,
    expand_px: f32,
) {
    let x_l = (5.0 + expand_px) * PX;
    let x_r = (-5.0 - expand_px) * PX;
    let y_t = -expand_px * PX;
    let y_b = (16.0 + expand_px) * PX;
    let z_in = -expand_px * PX;
    let z_out = (1.0 + expand_px) * PX;

    // 1. Outer back-of-cape face (+Z, facing viewer behind player): tex pixels x=1..11, y=1..17 -> [0.25, 0.5, 2.75, 8.5]
    let _ = draw.quad(
        &tex.sprite,
        [
            [x_l, y_t, z_out],
            [x_l, y_b, z_out],
            [x_r, y_b, z_out],
            [x_r, y_t, z_out],
        ],
        tex.map_uv([0.25, 0.5, 2.75, 8.5]),
        tint,
    );
    // 2. Inner front-facing cape surface (-Z, facing torso): tex pixels x=12..22, y=1..17 -> [3.0, 0.5, 5.5, 8.5]
    let _ = draw.quad(
        &tex.sprite,
        [
            [x_r, y_t, z_in],
            [x_r, y_b, z_in],
            [x_l, y_b, z_in],
            [x_l, y_t, z_in],
        ],
        tex.map_uv([3.0, 0.5, 5.5, 8.5]),
        tint,
    );
    // 3. Left edge (+X): tex pixels x=0..1, y=1..17 -> [0.0, 0.5, 0.25, 8.5]
    let _ = draw.quad(
        &tex.sprite,
        [
            [x_l, y_t, z_in],
            [x_l, y_b, z_in],
            [x_l, y_b, z_out],
            [x_l, y_t, z_out],
        ],
        tex.map_uv([0.0, 0.5, 0.25, 8.5]),
        tint,
    );
    // 4. Right edge (-X): tex pixels x=11..12, y=1..17 -> [2.75, 0.5, 3.0, 8.5]
    let _ = draw.quad(
        &tex.sprite,
        [
            [x_r, y_t, z_out],
            [x_r, y_b, z_out],
            [x_r, y_b, z_in],
            [x_r, y_t, z_in],
        ],
        tex.map_uv([2.75, 0.5, 3.0, 8.5]),
        tint,
    );
    // 5. Top collar edge (-Y, facing up): tex pixels x=1..11, y=0..1 -> [0.25, 0.0, 2.75, 0.5]
    let _ = draw.quad(
        &tex.sprite,
        [
            [x_l, y_t, z_in],
            [x_l, y_t, z_out],
            [x_r, y_t, z_out],
            [x_r, y_t, z_in],
        ],
        tex.map_uv([0.25, 0.0, 2.75, 0.5]),
        tint,
    );
    // 6. Bottom hem edge (+Y, facing down): tex pixels x=11..21, y=0..1 -> [2.75, 0.0, 5.25, 0.5]
    let _ = draw.quad(
        &tex.sprite,
        [
            [x_l, y_b, z_out],
            [x_l, y_b, z_in],
            [x_r, y_b, z_in],
            [x_r, y_b, z_out],
        ],
        tex.map_uv([2.75, 0.0, 5.25, 0.5]),
        tint,
    );
}

fn quad_front_and_back_lattice(
    draw: &mut dyn BlockEntityDrawContext,
    tex: &CapeTextureBinding,
    p00: Vec3,
    p10: Vec3,
    p11: Vec3,
    p01: Vec3,
    uv_back: [f32; 4],
    uv_front: [f32; 4],
    thickness: f32,
    tint: u32,
) {
    // Outer +Z face (`p00` at +X left, `p10` toward -X right)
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
    // Inner -Z face facing torso
    let _ = draw.quad(
        &tex.sprite,
        [
            [p10.x, p10.y, p10.z + thickness],
            [p11.x, p11.y, p11.z + thickness],
            [p01.x, p01.y, p01.z + thickness],
            [p00.x, p00.y, p00.z + thickness],
        ],
        tex.map_uv(uv_front),
        tint,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_lattice_cape_mesh(
    draw: &mut dyn BlockEntityDrawContext,
    tex: &CapeTextureBinding,
    grid: &[[Vec3; 17]; 11],
    rows: usize,
    shape: CapeShape,
    wear: u8,
    entity_seed: u32,
    thickness: f32,
    tint: u32,
) {
    for r in 0..rows {
        for c in 0..10 {
            if !shape.solid(c, r, wear, entity_seed) {
                continue;
            }
            let p00 = grid[c][r];
            let p10 = grid[c + 1][r];
            let p11 = grid[c + 1][r + 1];
            let p01 = grid[c][r + 1];

            quad_front_and_back_lattice(
                draw,
                tex,
                p00,
                p10,
                p11,
                p01,
                cape_uv_back(c, r),
                cape_uv_front(c, r),
                thickness,
                tint,
            );

            if c == 0 || !shape.solid(c - 1, r, wear, entity_seed) {
                let _ = draw.quad(
                    &tex.sprite,
                    [
                        [p00.x, p00.y, p00.z + thickness],
                        [p01.x, p01.y, p01.z + thickness],
                        [p01.x, p01.y, p01.z],
                        [p00.x, p00.y, p00.z],
                    ],
                    tex.map_uv(cape_uv_edge_left(r)),
                    tint,
                );
            }
            if c == 9 || !shape.solid(c + 1, r, wear, entity_seed) {
                let _ = draw.quad(
                    &tex.sprite,
                    [
                        [p10.x, p10.y, p10.z],
                        [p11.x, p11.y, p11.z],
                        [p11.x, p11.y, p11.z + thickness],
                        [p10.x, p10.y, p10.z + thickness],
                    ],
                    tex.map_uv(cape_uv_edge_right(r)),
                    tint,
                );
            }
            if r == 0 || !shape.solid(c, r - 1, wear, entity_seed) {
                let _ = draw.quad(
                    &tex.sprite,
                    [
                        [p00.x, p00.y, p00.z + thickness],
                        [p00.x, p00.y, p00.z],
                        [p10.x, p10.y, p10.z],
                        [p10.x, p10.y, p10.z + thickness],
                    ],
                    tex.map_uv(cape_uv_edge_top(c)),
                    tint,
                );
            }
            if r + 1 == rows || !shape.solid(c, r + 1, wear, entity_seed) {
                let _ = draw.quad(
                    &tex.sprite,
                    [
                        [p01.x, p01.y, p01.z],
                        [p01.x, p01.y, p01.z + thickness],
                        [p11.x, p11.y, p11.z + thickness],
                        [p11.x, p11.y, p11.z],
                    ],
                    tex.map_uv(cape_uv_edge_bottom(c)),
                    tint,
                );
            }

            if shape.is_tassel_column(c) && r == shape.hem(c) {
                let drop = Vec3::new(0.0, 2.2 * PX, 0.25 * PX);
                quad_front_and_back_lattice(
                    draw,
                    tex,
                    p01,
                    p11,
                    p11.add(drop),
                    p01.add(drop),
                    cape_uv_back(c, 15),
                    cape_uv_front(c, 15),
                    thickness,
                    tint,
                );
            }
        }
    }
}

fn draw_lattice_glint(
    draw: &mut dyn BlockEntityDrawContext,
    tex: &CapeTextureBinding,
    grid: &[[Vec3; 17]; 11],
    rows: usize,
    shape: CapeShape,
    wear: u8,
    entity_seed: u32,
    thickness: f32,
    now_ms: u64,
) {
    let phase = (now_ms as f32) * 0.0042;
    let z_off = 0.08 * PX;
    let th_off = thickness - 0.08 * PX;
    for r in 0..rows {
        for c in 0..10 {
            if !shape.solid(c, r, wear, entity_seed) {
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
                &tex.sprite,
                [
                    [p00.x, p00.y, p00.z + z_off],
                    [p01.x, p01.y, p01.z + z_off],
                    [p11.x, p11.y, p11.z + z_off],
                    [p10.x, p10.y, p10.z + z_off],
                ],
                tex.map_uv(cape_uv_back(c, r)),
                shimmer,
            );
            let _ = draw.quad(
                &tex.sprite,
                [
                    [p10.x, p10.y, p10.z + th_off],
                    [p11.x, p11.y, p11.z + th_off],
                    [p01.x, p01.y, p01.z + th_off],
                    [p00.x, p00.y, p00.z + th_off],
                ],
                tex.map_uv(cape_uv_front(c, r)),
                shimmer,
            );
        }
    }
}

fn draw_vanilla_glint(
    draw: &mut dyn BlockEntityDrawContext,
    tex: &CapeTextureBinding,
    now_ms: u64,
) {
    let phase = (now_ms as f32) * 0.0042;
    let z_back = 1.06 * PX;
    let z_front = -0.06 * PX;
    for r in 0..16usize {
        for c in 0..10usize {
            let wave = ((c as f32 * 0.55) + (r as f32 * 0.38) - phase).sin();
            if wave <= 0.48 {
                continue;
            }
            let x0 = (5.0 - c as f32) * PX;
            let x1 = (4.0 - c as f32) * PX;
            let y0 = (r as f32) * PX;
            let y1 = ((r + 1) as f32) * PX;
            let shimmer = if wave > 0.80 { 0xE8B8FF } else { 0x9F64FF };
            let _ = draw.quad(
                &tex.sprite,
                [
                    [x0, y0, z_back],
                    [x0, y1, z_back],
                    [x1, y1, z_back],
                    [x1, y0, z_back],
                ],
                tex.map_uv(cape_uv_back(c, r)),
                shimmer,
            );
            let _ = draw.quad(
                &tex.sprite,
                [
                    [x1, y0, z_front],
                    [x1, y1, z_front],
                    [x0, y1, z_front],
                    [x0, y0, z_front],
                ],
                tex.map_uv(cape_uv_front(c, r)),
                shimmer,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn sample_dynamic_point(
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
        Vec3::new(col as f32 - 5.0, (row as f32) * stretch, sp.x)
    };
    let z_outer = 3.0 + raw.z.max(0.0);
    let pulse = env.music_pulse * 0.25 * (row as f32 / 16.0);
    // Flip X (`col 0..10` -> `+5..-5` px) so outer back face aligns un-mirrored with vanilla orientation.
    Vec3::new(-raw.x * PX, raw.y * PX, (z_outer + pulse) * PX)
}

#[allow(clippy::too_many_arguments)]
pub fn render_player_cape(
    draw: &mut dyn BlockEntityDrawContext,
    parts: Option<&PosedParts>,
    binding: &CapeTextureBinding,
    glow_binding: Option<&CapeTextureBinding>,
    vanilla: &VanillaCapeState,
    cloth: &CapeCloth,
    stick: &StickSimulation,
    env: &CapeEnvironment,
    cfg: &ModConfig,
    entity_seed: u32,
    partial: f32,
    pitch_deg: f32,
    crouching: bool,
    gliding: bool,
    in_water: bool,
    visually_swimming: bool,
    invisible_or_spectator: bool,
    wearing_elytra: bool,
    has_elytra_texture: bool,
    wearing_chestplate: bool,
    body_yaw_deg: f32,
    world_pos: [f64; 3],
    trail: &mut CapeTrail,
    accent_rgb: u32,
    now_ms: u64,
) {
    if invisible_or_spectator {
        return;
    }
    if parts
        .and_then(|p| p.get(HumanoidPart::Body))
        .is_some_and(|b| !b.visible)
    {
        return;
    }

    let mode = cfg.physics_mode();
    let shape = cfg.cape_shape();
    let stretch = shape.stretch();
    let rows = shape.rows();
    let orig_light = draw.light();

    draw.push();

    // Match Horizon's `base_transform_at` (`mobs/render.rs`) from `mob_pose(feet - camera, body_yaw)`:
    let fly_scale = if gliding { vanilla.fall_flying_scale(partial) } else { 0.0 };
    let swim_amount = vanilla.swim_amount(partial);
    if fly_scale > 0.001 {
        draw.rotate_about([0.0, 1.0, 0.0], 180.0, [0.0, 0.0, 0.0]);
        draw.rotate_about([1.0, 0.0, 0.0], fly_scale * (-90.0 - pitch_deg), [0.0, 0.0, 0.0]);
        draw.scale([-1.0, -1.0, 1.0]);
    } else if swim_amount > 0.001 {
        let target_deg = if in_water { -90.0 - pitch_deg } else { -90.0 };
        draw.rotate_about([0.0, 1.0, 0.0], 180.0, [0.0, 0.0, 0.0]);
        draw.rotate_about([1.0, 0.0, 0.0], swim_amount * target_deg, [0.0, 0.0, 0.0]);
        if visually_swimming {
            draw.translate([0.0, -1.0, 0.3]);
        }
        draw.scale([-1.0, -1.0, 1.0]);
    } else {
        // Equivalent to `Ry(180) * Scale(-1, -1, 1)` -> `+X` left, `+Y` down, `+Z` back.
        draw.scale([1.0, -1.0, -1.0]);
    }
    // `AvatarRenderer.scale(0.9375)` then `LivingEntityRenderer` `-1.501` Y shift to shoulder level.
    draw.scale([0.9375, 0.9375, 0.9375]);
    draw.translate([0.0, -1.501, 0.0]);

    // When wearing an Elytra, suppress the cape and optionally draw vanilla-proportioned wing overlay
    // *before* chestplate / `HumanoidPart::Body` transforms (`WingsLayer` uses root pose + `[0, 0, 0.125]`).
    if wearing_elytra {
        if cfg.custom_elytra_wings && has_elytra_texture {
            render_elytra_wings(draw, binding, 0xFF_FFFF, vanilla.elytra_angles(partial), crouching);
        }
        draw.pop();
        return;
    }

    // Vanilla `CapeLayer` / Horizon `perspective.rs:1243`: shift cape slightly up & back over chestplate armor.
    if wearing_chestplate {
        draw.translate([0.0, -0.053125, 0.06875]);
    }

    // Apply `HumanoidPart::Body` pose (handles crouching tilt + Y drop + body scale).
    if let Some(body) = parts.and_then(|p| p.get(HumanoidPart::Body)) {
        draw.translate([body.pose.x * PX, body.pose.y * PX, body.pose.z * PX]);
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

    // Slight darkening when soaked by rain/water (`CapeWet`).
    let wet_mul = 1.0 - env.wetness * 0.22;
    let tint_ch = (wet_mul * 255.0).round().clamp(140.0, 255.0) as u32;
    let cape_tint = (tint_ch << 16) | (tint_ch << 8) | tint_ch;

    if mode == CapePhysicsMode::Vanilla {
        let motion_scale = f32::from(cfg.motion) / 100.0;
        let [flap, lean, lean2] = vanilla.cape_angles(partial, body_yaw_deg, motion_scale);
        let alpha = (6.0 + lean * 0.5 + flap).clamp(0.0, 145.0);
        let beta = lean2 * 0.5;

        draw.push();
        // Exact vanilla `PlayerCapeModel` shoulder pivot + rotation (`Rx(alpha) * Rz(beta) * Ry(-beta)`).
        draw.translate([0.0, 0.0, 2.0 * PX]);
        draw.rotate_about([1.0, 0.0, 0.0], alpha, [0.0, 0.0, 0.0]);
        if beta.abs() > 1e-3 {
            draw.rotate_about([0.0, 0.0, 1.0], beta, [0.0, 0.0, 0.0]);
            draw.rotate_about([0.0, 1.0, 0.0], -beta, [0.0, 0.0, 0.0]);
        }

        if shape == CapeShape::Classic && cfg.wear_tear == 0 {
            draw_vanilla_cape_box(draw, binding, cape_tint, 0.0);

            if cfg.enchanted_glint {
                draw.set_light(FULLBRIGHT);
                draw_vanilla_glint(draw, binding, now_ms);
                draw.set_light(orig_light);
            }
            if cfg.glow_enabled {
                if let Some(glow_tex) = glow_binding {
                    draw.set_light(FULLBRIGHT);
                    draw_vanilla_cape_box(draw, glow_tex, 0xFF_FFFF, 0.03);
                    draw.set_light(orig_light);
                }
            }
        } else {
            let mut grid = [[Vec3::ZERO; 17]; 11];
            for c in 0..=10 {
                let x = (5.0 - c as f32) * PX;
                for r in 0..=rows {
                    grid[c][r] = Vec3::new(x, (r as f32) * stretch * PX, 1.0 * PX);
                }
            }
            let th = -1.0 * PX;
            draw_lattice_cape_mesh(draw, binding, &grid, rows, shape, cfg.wear_tear, entity_seed, th, cape_tint);

            if cfg.enchanted_glint {
                draw.set_light(FULLBRIGHT);
                draw_lattice_glint(draw, binding, &grid, rows, shape, cfg.wear_tear, entity_seed, th, now_ms);
                draw.set_light(orig_light);
            }
            if cfg.glow_enabled {
                if let Some(glow_tex) = glow_binding {
                    draw.set_light(FULLBRIGHT);
                    draw_lattice_cape_mesh(draw, glow_tex, &grid, rows, shape, cfg.wear_tear, entity_seed, th, 0xFF_FFFF);
                    draw.set_light(orig_light);
                }
            }
        }

        if cfg.cape_fx && !env.beads.is_empty() {
            draw_beads(draw, binding, env, 1.05 * PX, orig_light);
        }

        draw.pop();
    } else {
        let use_cloth = mode == CapePhysicsMode::Cloth;
        let mut grid = [[Vec3::ZERO; 17]; 11];
        for c in 0..=10 {
            for r in 0..=rows {
                grid[c][r] = sample_dynamic_point(c, r, stretch, cloth, stick, use_cloth, env);
            }
        }
        let th = -1.0 * PX;
        draw_lattice_cape_mesh(draw, binding, &grid, rows, shape, cfg.wear_tear, entity_seed, th, cape_tint);

        if cfg.enchanted_glint {
            draw.set_light(FULLBRIGHT);
            draw_lattice_glint(draw, binding, &grid, rows, shape, cfg.wear_tear, entity_seed, th, now_ms);
            draw.set_light(orig_light);
        }
        if cfg.glow_enabled {
            if let Some(glow_tex) = glow_binding {
                draw.set_light(FULLBRIGHT);
                draw_lattice_cape_mesh(draw, glow_tex, &grid, rows, shape, cfg.wear_tear, entity_seed, th, 0xFF_FFFF);
                draw.set_light(orig_light);
            }
        }
        if cfg.cape_fx && !env.beads.is_empty() {
            draw_beads(draw, binding, env, 3.05 * PX, orig_light);
        }
    }

    draw.pop();

    // Record world-space trailing quad when moving fast for translucent rendering in `submit_custom_geometry`.
    if cfg.motion_trail {
        let speed = match mode {
            CapePhysicsMode::Vanilla => vanilla.speed_px_s(),
            CapePhysicsMode::Stick => stick.speed,
            CapePhysicsMode::Cloth => cloth.avg_speed,
        };
        let yaw_rad = deg_to_rad(body_yaw_deg) as f64;
        let (sy, cy) = yaw_rad.sin_cos();
        let back_x = sy * 0.25;
        let back_z = -cy * 0.25;
        let right_x = cy * 0.30;
        let right_z = sy * 0.30;
        let top_y = world_pos[1] + 1.40;
        let bot_y = world_pos[1] + 0.48;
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

fn draw_beads(
    draw: &mut dyn BlockEntityDrawContext,
    binding: &CapeTextureBinding,
    env: &CapeEnvironment,
    z_plane: f32,
    orig_light: u32,
) {
    draw.set_light(FULLBRIGHT);
    let bead_uv = binding.map_uv([1.0, 1.0, 2.0, 2.0]);
    for b in &env.beads {
        let bx = -b.x_px * PX;
        let by = b.y_px * PX;
        let bz = z_plane + b.size * 0.15 * PX;
        let s = (0.35 * b.size) * PX;
        let _ = draw.quad(
            &binding.sprite,
            [
                [bx + s, by - s, bz],
                [bx + s, by + s, bz],
                [bx - s, by + s, bz],
                [bx - s, by - s, bz],
            ],
            bead_uv,
            0x88D8FF,
        );
    }
    draw.set_light(orig_light);
}

#[allow(clippy::too_many_arguments)]
fn draw_wing_box(
    draw: &mut dyn BlockEntityDrawContext,
    tex: &CapeTextureBinding,
    tint: u32,
    x_min: f32,
    x_max: f32,
    y_min: f32,
    y_max: f32,
    z_min: f32,
    z_max: f32,
    u_left: f32,
    u_right: f32,
) {
    let v0 = 2.0 / 32.0 * 16.0;
    let v1 = 22.0 / 32.0 * 16.0;
    let u_edge_l = 22.0 / 64.0 * 16.0;
    let u_edge_m = 24.0 / 64.0 * 16.0;
    let u_edge_r = 34.0 / 64.0 * 16.0;
    let u_edge_rr = 36.0 / 64.0 * 16.0;

    // Outer +Z face
    let _ = draw.quad(
        &tex.sprite,
        [
            [x_max, y_min, z_max],
            [x_max, y_max, z_max],
            [x_min, y_max, z_max],
            [x_min, y_min, z_max],
        ],
        tex.map_uv([u_left, v0, u_right, v1]),
        tint,
    );
    // Inner -Z face
    let _ = draw.quad(
        &tex.sprite,
        [
            [x_min, y_min, z_min],
            [x_min, y_max, z_min],
            [x_max, y_max, z_min],
            [x_max, y_min, z_min],
        ],
        tex.map_uv([u_right, v0, u_left, v1]),
        tint,
    );
    // +X thickness edge
    let _ = draw.quad(
        &tex.sprite,
        [
            [x_max, y_min, z_min],
            [x_max, y_max, z_min],
            [x_max, y_max, z_max],
            [x_max, y_min, z_max],
        ],
        tex.map_uv([u_edge_l, v0, u_edge_m, v1]),
        tint,
    );
    // -X thickness edge
    let _ = draw.quad(
        &tex.sprite,
        [
            [x_min, y_min, z_max],
            [x_min, y_max, z_max],
            [x_min, y_max, z_min],
            [x_min, y_min, z_min],
        ],
        tex.map_uv([u_edge_r, v0, u_edge_rr, v1]),
        tint,
    );
    // Top edge (-Y)
    let _ = draw.quad(
        &tex.sprite,
        [
            [x_max, y_min, z_min],
            [x_max, y_min, z_max],
            [x_min, y_min, z_max],
            [x_min, y_min, z_min],
        ],
        tex.map_uv([u_left, 0.0, u_right, v0]),
        tint,
    );
    // Bottom edge (+Y)
    let _ = draw.quad(
        &tex.sprite,
        [
            [x_max, y_max, z_max],
            [x_max, y_max, z_min],
            [x_min, y_max, z_min],
            [x_min, y_max, z_max],
        ],
        tex.map_uv([u_left, 0.0, u_right, v0]),
        tint,
    );
}

/// Vanilla `ElytraModel` geometry (`left_wing` & `right_wing` with `CubeDeformation(1.0)`) and `ElytraAnimation`.
fn render_elytra_wings(
    draw: &mut dyn BlockEntityDrawContext,
    tex: &CapeTextureBinding,
    tint: u32,
    angles_rad: [f32; 3],
    crouching: bool,
) {
    draw.push();
    draw.translate([0.0, 0.0, 2.0 * PX]);
    let y_wing = if crouching { 3.0 * PX } else { 0.0 };
    let u_hinge = 24.0 / 64.0 * 16.0;
    let u_inner = 34.0 / 64.0 * 16.0;
    let rx_deg = angles_rad[0].to_degrees();
    let ry_deg = angles_rad[1].to_degrees();
    let rz_deg = angles_rad[2].to_degrees();

    for (left, pivot_x, invert) in [(true, 5.0 * PX, 1.0f32), (false, -5.0 * PX, -1.0f32)] {
        draw.push();
        draw.translate([pivot_x, y_wing, 0.0]);
        draw.rotate_about([0.0, 0.0, 1.0], invert * rz_deg, [0.0, 0.0, 0.0]);
        draw.rotate_about([0.0, 1.0, 0.0], invert * ry_deg, [0.0, 0.0, 0.0]);
        draw.rotate_about([1.0, 0.0, 0.0], rx_deg, [0.0, 0.0, 0.0]);

        // Slight +0.08 px outer bloat over vanilla `CubeDeformation(1.0)` when overlay is enabled.
        let (x_min, x_max, u_left, u_right) = if left {
            (-11.08 * PX, 1.08 * PX, u_hinge, u_inner)
        } else {
            (-1.08 * PX, 11.08 * PX, u_inner, u_hinge)
        };
        draw_wing_box(
            draw,
            tex,
            tint,
            x_min,
            x_max,
            -1.08 * PX,
            21.08 * PX,
            -1.08 * PX,
            3.08 * PX,
            u_left,
            u_right,
        );
        draw.pop();
    }
    draw.pop();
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
