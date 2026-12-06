//! Wardrobe & Settings GUI screen built with Horizon `DrawContext`.

use crate::capes::loader::{DynamicCapeTextures, builtin_sprite_name};
use crate::capes::{CapeDefinition, CapeOrigin};
use crate::config::{ModConfig, ParticleEffectKind};
use crate::physics::style::{CapeMaterial, CapeShape};
use mod_api::DrawContext;
use std::collections::BTreeMap;

pub const SCREEN_ID: &str = "custom_capes_hzn";
pub const PAUSE_BTN_RECT: [f32; 4] = [10.0, 10.0, 74.0, 20.0];
pub const TITLE_BTN_RECT: [f32; 4] = [10.0, 10.0, 74.0, 20.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WardrobeTab {
    Capes = 0,
    Style = 1,
}

#[derive(Clone, Debug)]
struct ClickRegion {
    rect: [f32; 4],
    action: GuiAction,
}

#[derive(Clone, Debug)]
pub enum GuiAction {
    SelectTab(WardrobeTab),
    EquipCape(String),
    ReloadCapes,
    CycleShape,
    CycleMaterial,
    CyclePhysicsMode,
    StepMotion(i16),
    CycleParticles,
    ToggleGlow,
    ToggleGlint,
    ToggleTrail,
    ToggleSounds,
    ToggleFx,
    StepWear(i16),
    CloseScreen,
}

pub struct WardrobeScreenState {
    pub active_tab: WardrobeTab,
    pub scroll_row: usize,
    regions: Vec<ClickRegion>,
    pub close_requested: bool,
    pub reload_requested: bool,
    pub save_requested: bool,
}

impl Default for WardrobeScreenState {
    fn default() -> Self {
        Self {
            active_tab: WardrobeTab::Capes,
            scroll_row: 0,
            regions: Vec::new(),
            close_requested: false,
            reload_requested: false,
            save_requested: false,
        }
    }
}

impl WardrobeScreenState {
    pub fn reset_for_open(&mut self) {
        self.close_requested = false;
        self.scroll_row = 0;
        self.regions.clear();
    }

    pub fn render(
        &mut self,
        draw: &mut dyn DrawContext,
        mouse: [f32; 2],
        cfg: &ModConfig,
        capes: &BTreeMap<String, CapeDefinition>,
        textures: &DynamicCapeTextures,
    ) {
        let [sw, sh] = draw.size();
        self.regions.clear();

        draw.fill([0.0, 0.0, sw, sh], 0x9908_0A14);

        let panel_w = (sw - 40.0).clamp(320.0, 560.0);
        let panel_h = (sh - 36.0).clamp(210.0, 340.0);
        let px = ((sw - panel_w) * 0.5).floor();
        let py = ((sh - panel_h) * 0.5).floor();

        draw.fill([px, py, panel_w, panel_h], 0xEE12_1626);
        // Subtle gold border frame
        draw.fill([px, py, panel_w, 1.5], 0xFFE6_B848);
        draw.fill([px, py + panel_h - 1.5, panel_w, 1.5], 0xFFE6_B848);
        draw.fill([px, py, 1.5, panel_h], 0xFFE6_B848);
        draw.fill([px + panel_w - 1.5, py, 1.5, panel_h], 0xFFE6_B848);

        draw.text("Custom Capes Wardrobe (WASM)", [px + 12.0, py + 9.0], 0xFFFF_E290, true);

        // Tabs bar
        let tabs = [
            (WardrobeTab::Capes, "Capes"),
            (WardrobeTab::Style, "Style & Physics"),
        ];
        let mut tx = px + 12.0;
        for (tab, label) in tabs {
            let tw = (draw.text_width(label) + 16.0).max(62.0);
            let rect = [tx, py + 25.0, tw, 18.0];
            let active = self.active_tab == tab;
            let hovered = over(rect, mouse);
            let bg = if active {
                0xFF39_4978
            } else if hovered {
                0xFF28_3152
            } else {
                0xFF1A_2034
            };
            draw.fill(rect, bg);
            draw.text(label, [tx + 8.0, py + 30.0], if active { 0xFFFF_E290 } else { 0xFFD8_DEEE }, true);
            self.regions.push(ClickRegion {
                rect,
                action: GuiAction::SelectTab(tab),
            });
            tx += tw + 5.0;
        }

        let body_y = py + 50.0;
        let body_h = panel_h - 86.0;

        match self.active_tab {
            WardrobeTab::Capes => self.draw_capes_tab(draw, mouse, px, body_y, panel_w, body_h, cfg, capes, textures),
            WardrobeTab::Style => self.draw_style_tab(draw, mouse, px, body_y, panel_w, body_h, cfg),
        }

        let done_rect = [px + panel_w - 78.0, py + panel_h - 28.0, 66.0, 20.0];
        let hover = over(done_rect, mouse);
        draw.fill(done_rect, if hover { 0xFF42_548A } else { 0xFF2A_3456 });
        draw.text("Done", [done_rect[0] + 22.0, done_rect[1] + 6.0], 0xFFFF_FFFF, true);
        self.regions.push(ClickRegion {
            rect: done_rect,
            action: GuiAction::CloseScreen,
        });

        let hint = "Drop PNG/GIF into horizon-mod-data/custom_capes_hzn/capes/";
        draw.text(hint, [px + 12.0, py + panel_h - 21.0], 0xFF98_A4C2, false);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_capes_tab(
        &mut self,
        draw: &mut dyn DrawContext,
        mouse: [f32; 2],
        px: f32,
        by: f32,
        pw: f32,
        bh: f32,
        cfg: &ModConfig,
        capes: &BTreeMap<String, CapeDefinition>,
        textures: &DynamicCapeTextures,
    ) {
        let preview_w = 112.0;
        let grid_w = pw - preview_w - 30.0;
        let gx = px + 12.0;
        let cols = ((grid_w / 74.0).floor() as usize).clamp(2, 6);
        let card_w = ((grid_w - (cols as f32 - 1.0) * 6.0) / cols as f32).floor();
        let card_h = 74.0;
        let visible_rows = (bh / (card_h + 6.0)).floor().max(1.0) as usize;

        let list: Vec<&CapeDefinition> = capes.values().collect();
        let start_idx = self.scroll_row * cols;

        for (slot_i, cape) in list.iter().skip(start_idx).take(visible_rows * cols).enumerate() {
            let r = slot_i / cols;
            let c = slot_i % cols;
            let rx = gx + c as f32 * (card_w + 6.0);
            let ry = by + 4.0 + r as f32 * (card_h + 6.0);
            let rect = [rx, ry, card_w, card_h];
            let selected = cfg.equipped_cape == cape.id;
            let hover = over(rect, mouse);
            let bg = if selected {
                0xFF33_4A7E
            } else if hover {
                0xFF26_304F
            } else {
                0xFF19_2034
            };
            draw.fill(rect, bg);
            if selected {
                draw.fill([rx, ry, card_w, 1.5], 0xFFE6_B848);
                draw.fill([rx, ry + card_h - 1.5, card_w, 1.5], 0xFFE6_B848);
            }

            // Cape thumbnail sprite (`10x16` face cropped from 64x32 sheet)
            let thumb_x = rx + (card_w - 24.0) * 0.5;
            let thumb_y = ry + 8.0;
            let mut drew = false;
            if cape.origin == CapeOrigin::Builtin {
                let sprite = builtin_sprite_name(&cape.id);
                drew = draw.sprite(&sprite, [1.0, 1.0, 10.0, 16.0], [thumb_x, thumb_y, 24.0, 38.0], None);
            }
            if !drew {
                let (rgba, cw, ch) = cape.main.frame_at(0);
                if !draw_cape_pixel_preview(draw, rgba, cw, ch, [thumb_x, thumb_y, 24.0, 38.0]) {
                    draw.fill([thumb_x, thumb_y, 24.0, 38.0], 0xFF00_0000 | cape.accent_rgb);
                }
            }

            let short_name: String = cape.name.chars().take(11).collect();
            draw.text(
                &short_name,
                [rx + 5.0, ry + 52.0],
                if selected { 0xFFFF_E290 } else { 0xFFEB_EFFA },
                true,
            );
            self.regions.push(ClickRegion {
                rect,
                action: GuiAction::EquipCape(cape.id.clone()),
            });
        }

        // Right sidebar: active preview + Reload button
        let side_x = px + pw - preview_w - 12.0;
        draw.fill([side_x, by + 4.0, preview_w, bh - 8.0], 0xFF17_1C2E);
        draw.text("Equipped", [side_x + 10.0, by + 12.0], 0xFFFF_E290, true);
        let active_name = capes
            .get(&cfg.equipped_cape)
            .map_or(cfg.equipped_cape.as_str(), |c| c.name.as_str());
        draw.text(
            &active_name.chars().take(14).collect::<String>(),
            [side_x + 10.0, by + 24.0],
            0xFFD4_DCEB,
            false,
        );

        let pv_x = side_x + (preview_w - 40.0) * 0.5;
        let pv_y = by + 42.0;
        let mut drew_pv = false;
        if let Some(binding) = textures.binding_for("active") {
            drew_pv = draw.sprite(&binding.sprite, binding.front_face_px_rect(), [pv_x, pv_y, 40.0, 64.0], None);
        }
        if !drew_pv {
            let fallback = capes.get(&cfg.equipped_cape).map(|c| c.main.frame_at(0));
            if let Some((rgba, cw, ch)) = fallback {
                drew_pv = draw_cape_pixel_preview(draw, rgba, cw, ch, [pv_x, pv_y, 40.0, 64.0]);
            }
        }
        if !drew_pv {
            let col = capes.get(&cfg.equipped_cape).map_or(0x465AC4, |c| c.accent_rgb);
            draw.fill([pv_x, pv_y, 40.0, 64.0], 0xFF00_0000 | col);
        }

        let reload_rect = [side_x + 10.0, by + 118.0, preview_w - 20.0, 20.0];
        draw.fill(
            reload_rect,
            if over(reload_rect, mouse) { 0xFF39_4D7A } else { 0xFF25_3152 },
        );
        draw.text("Reload Folder", [reload_rect[0] + 10.0, reload_rect[1] + 6.0], 0xFFFF_FFFF, true);
        self.regions.push(ClickRegion {
            rect: reload_rect,
            action: GuiAction::ReloadCapes,
        });
    }

    fn draw_toggle_row(&mut self, draw: &mut dyn DrawContext, mouse: [f32; 2], rect: [f32; 4], label: &str, value: &str, action: GuiAction) {
        let hover = over(rect, mouse);
        draw.fill(rect, if hover { 0xFF26_314F } else { 0xFF1A_2034 });
        draw.text(label, [rect[0] + 8.0, rect[1] + 5.0], 0xFFDC_E2F2, true);
        let vw = draw.text_width(value);
        draw.text(value, [rect[0] + rect[2] - vw - 8.0, rect[1] + 5.0], 0xFFFF_E290, true);
        self.regions.push(ClickRegion { rect, action });
    }

    fn draw_style_tab(&mut self, draw: &mut dyn DrawContext, mouse: [f32; 2], px: f32, by: f32, pw: f32, _bh: f32, cfg: &ModConfig) {
        let half = ((pw - 30.0) * 0.5).floor();
        let x0 = px + 12.0;
        let x1 = px + 18.0 + half;
        let shape = CapeShape::from_index(cfg.shape as usize);
        let mat = CapeMaterial::from_index(cfg.material as usize);
        let part = ParticleEffectKind::from_index(cfg.particle_effect as usize);

        self.draw_toggle_row(draw, mouse, [x0, by + 4.0, half, 18.0], "Physics", cfg.physics_mode().label(), GuiAction::CyclePhysicsMode);
        self.draw_toggle_row(draw, mouse, [x1, by + 4.0, half, 18.0], "Shape", shape.label(), GuiAction::CycleShape);
        self.draw_toggle_row(draw, mouse, [x0, by + 26.0, half, 18.0], "Material", mat.label(), GuiAction::CycleMaterial);
        self.draw_toggle_row(draw, mouse, [x1, by + 26.0, half, 18.0], "Particles", part.label(), GuiAction::CycleParticles);
        self.draw_toggle_row(draw, mouse, [x0, by + 48.0, half, 18.0], "Emissive Glow", if cfg.glow_enabled { "ON" } else { "OFF" }, GuiAction::ToggleGlow);
        self.draw_toggle_row(draw, mouse, [x1, by + 48.0, half, 18.0], "Enchanted Glint", if cfg.enchanted_glint { "ON" } else { "OFF" }, GuiAction::ToggleGlint);
        self.draw_toggle_row(draw, mouse, [x0, by + 70.0, half, 18.0], "Motion Trail", if cfg.motion_trail { "ON" } else { "OFF" }, GuiAction::ToggleTrail);
        self.draw_toggle_row(draw, mouse, [x1, by + 70.0, half, 18.0], "Rustle Sounds", if cfg.cape_sounds { "ON" } else { "OFF" }, GuiAction::ToggleSounds);
        self.draw_toggle_row(draw, mouse, [x0, by + 92.0, pw - 24.0, 18.0], "Rain / Fire FX", if cfg.cape_fx { "ON" } else { "OFF" }, GuiAction::ToggleFx);

        // Motion % and Wear & Tear +/- rows
        self.draw_toggle_row(draw, mouse, [x0, by + 114.0, half * 0.72, 18.0], "Motion %", &format!("{}%", cfg.motion), GuiAction::StepMotion(10));
        self.draw_toggle_row(draw, mouse, [x0 + half * 0.74, by + 114.0, half * 0.26, 18.0], "-", "", GuiAction::StepMotion(-10));
        self.draw_toggle_row(draw, mouse, [x1, by + 114.0, half * 0.72, 18.0], "Wear %", &format!("{}%", cfg.wear_tear), GuiAction::StepWear(10));
        self.draw_toggle_row(draw, mouse, [x1 + half * 0.74, by + 114.0, half * 0.26, 18.0], "-", "", GuiAction::StepWear(-10));
    }

    pub fn handle_mouse_press(
        &mut self,
        mouse: [f32; 2],
        button: i32,
    ) -> (bool, Vec<GuiAction>) {
        let mut actions = Vec::new();
        if button == 0 {
            for r in &self.regions {
                if over(r.rect, mouse) {
                    actions.push(r.action.clone());
                    return (true, actions);
                }
            }
        }
        (false, actions)
    }

    pub fn handle_scroll(&mut self, scroll_y: f64, total_capes: usize) -> bool {
        if self.active_tab != WardrobeTab::Capes {
            return false;
        }
        if scroll_y < 0.0 && (self.scroll_row + 1) * 3 < total_capes {
            self.scroll_row += 1;
        } else if scroll_y > 0.0 && self.scroll_row > 0 {
            self.scroll_row -= 1;
        }
        true
    }

    pub fn apply_actions(
        &mut self,
        actions: Vec<GuiAction>,
        cfg: &mut ModConfig,
    ) {
        for act in actions {
            match act {
                GuiAction::SelectTab(tab) => {
                    self.active_tab = tab;
                }
                GuiAction::EquipCape(id) => {
                    cfg.equipped_cape = id;
                    self.save_requested = true;
                }
                GuiAction::ReloadCapes => self.reload_requested = true,
                GuiAction::CycleShape => {
                    cfg.shape = (cfg.shape + 1) % 6;
                    self.save_requested = true;
                }
                GuiAction::CycleMaterial => {
                    cfg.material = (cfg.material + 1) % 4;
                    self.save_requested = true;
                }
                GuiAction::CyclePhysicsMode => {
                    cfg.physics_mode = (cfg.physics_mode + 1) % 3;
                    self.save_requested = true;
                }
                GuiAction::StepMotion(d) => {
                    cfg.motion = (i16::from(cfg.motion) + d).clamp(0, 100) as u8;
                    self.save_requested = true;
                }
                GuiAction::CycleParticles => {
                    cfg.particle_effect = ((usize::from(cfg.particle_effect) + 1) % ParticleEffectKind::COUNT) as u8;
                    cfg.particles_enabled = cfg.particle_effect != 0;
                    self.save_requested = true;
                }
                GuiAction::ToggleGlow => {
                    cfg.glow_enabled = !cfg.glow_enabled;
                    self.save_requested = true;
                }
                GuiAction::ToggleGlint => {
                    cfg.enchanted_glint = !cfg.enchanted_glint;
                    self.save_requested = true;
                }
                GuiAction::ToggleTrail => {
                    cfg.motion_trail = !cfg.motion_trail;
                    self.save_requested = true;
                }
                GuiAction::ToggleSounds => {
                    cfg.cape_sounds = !cfg.cape_sounds;
                    self.save_requested = true;
                }
                GuiAction::ToggleFx => {
                    cfg.cape_fx = !cfg.cape_fx;
                    self.save_requested = true;
                }
                GuiAction::StepWear(d) => {
                    cfg.wear_tear = (i16::from(cfg.wear_tear) + d).clamp(0, 100) as u8;
                    self.save_requested = true;
                }
                GuiAction::CloseScreen => self.close_requested = true,
            }
        }
    }
}

#[inline]
pub fn over(rect: [f32; 4], pt: [f32; 2]) -> bool {
    pt[0] >= rect[0] && pt[0] <= rect[0] + rect[2] && pt[1] >= rect[1] && pt[1] <= rect[1] + rect[3]
}

/// Renders a crisp 10x16 software preview of the cape's front face from raw decoded RGBA bytes.
fn draw_cape_pixel_preview(
    draw: &mut dyn DrawContext,
    rgba: &[u8],
    w: u32,
    h: u32,
    dst: [f32; 4],
) -> bool {
    if w == 0 || h == 0 || rgba.len() < (w * h * 4) as usize {
        return false;
    }
    let cell_w = dst[2] / 10.0;
    let cell_h = dst[3] / 16.0;
    let mut drew_any = false;
    for row in 0..16u32 {
        let sy = (((1.5 + row as f32) * (h as f32 / 32.0)).floor() as u32).min(h - 1);
        let ry = dst[1] + row as f32 * cell_h;
        let rh = cell_h.ceil();
        let mut run: Option<(u32, u32, u32)> = None;

        for col in 0..=10u32 {
            let next_argb = if col < 10 {
                let sx = (((1.5 + col as f32) * (w as f32 / 64.0)).floor() as u32).min(w - 1);
                let idx = ((sy * w + sx) * 4) as usize;
                let [r, g, b, a] = [rgba[idx], rgba[idx + 1], rgba[idx + 2], rgba[idx + 3]];
                (a >= 128).then(|| {
                    (u32::from(a) << 24) | (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
                })
            } else {
                None
            };

            match (run, next_argb) {
                (Some((sc, cnt, color)), Some(c)) if c == color => {
                    run = Some((sc, cnt + 1, color));
                }
                (Some((sc, cnt, color)), other) => {
                    draw.fill(
                        [dst[0] + sc as f32 * cell_w, ry, (cnt as f32 * cell_w).ceil(), rh],
                        color,
                    );
                    drew_any = true;
                    run = other.map(|c| (col, 1, c));
                }
                (None, Some(c)) => run = Some((col, 1, c)),
                (None, None) => {}
            }
        }
    }
    drew_any
}

pub fn draw_quick_button(draw: &mut dyn DrawContext, rect: [f32; 4], mouse: [f32; 2]) {
    let hover = over(rect, mouse);
    draw.fill(rect, if hover { 0xEE2F_3C66 } else { 0xDD1A_2034 });
    draw.fill([rect[0], rect[1], rect[2], 1.0], 0xFFE6_B848);
    draw.fill([rect[0], rect[1] + rect[3] - 1.0, rect[2], 1.0], 0xFFE6_B848);
    draw.text("Capes", [rect[0] + 20.0, rect[1] + 6.0], 0xFFFF_E290, true);
}
