//! Wardrobe & Settings GUI screen built with Horizon `DrawContext` and `mod_api::client::widgets`.

use crate::capes::loader::{DynamicCapeTextures, builtin_sprite_name};
use crate::capes::{CapeDefinition, CapeOrigin};
use crate::config::{ModConfig, ParticleEffectKind};
use crate::physics::style::{CapeMaterial, CapeShape};
use crate::utilities::crosshair::STYLE_NAMES;
use crate::utilities::photo_mode::{FILTER_NAMES, PhotoModeState};
use crate::utilities::waypoints::{Waypoint, WaypointStore, WAYPOINT_PALETTE, sanitize_name};
use mod_api::client::widgets::{Button, Outcome, TextField, WidgetId, Widgets};
use mod_api::{ClientHost, DrawContext, Text};
use std::collections::BTreeMap;

pub const SCREEN_ID: &str = "custom_capes_hzn";
pub const PAUSE_BTN_RECT: [f32; 4] = [10.0, 10.0, 74.0, 20.0];
pub const TITLE_BTN_RECT: [f32; 4] = [10.0, 10.0, 74.0, 20.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WardrobeTab {
    Capes = 0,
    Style = 1,
    Utilities = 2,
    Waypoints = 3,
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
    ToggleCloth,
    StepMotion(i16),
    CycleParticles,
    ToggleGlow,
    ToggleGlint,
    ToggleTrail,
    ToggleSounds,
    ToggleFx,
    StepWear(i16),
    ToggleElytra,
    ToggleZoom,
    StepZoomFactor(f32),
    ToggleCrosshair,
    CycleCrosshairStyle,
    StepCrosshairSize(i8),
    StepCrosshairGap(i8),
    ToggleWaypoints,
    ToggleBeams,
    ToggleCompass,
    ToggleOutline,
    ToggleOreOutline,
    ToggleOutlineFill,
    StepFireHeight(i16),
    CycleFireMode,
    CyclePhotoFilter,
    TogglePhotoGrid,
    TogglePhotoMode,
    ToggleBadge,
    AddWaypoint,
    ToggleWaypointVisible(usize),
    DeleteWaypoint(usize),
    CloseScreen,
}

pub struct WardrobeScreenState {
    pub active_tab: WardrobeTab,
    pub scroll_row: usize,
    pub wp_name_widgets: Widgets,
    pub wp_field: WidgetId,
    pub wp_add_btn: WidgetId,
    pub close_btn: WidgetId,
    last_width: f32,
    last_height: f32,
    regions: Vec<ClickRegion>,
    pub close_requested: bool,
    pub reload_requested: bool,
    pub save_requested: bool,
    pub save_wp_requested: bool,
}

impl Default for WardrobeScreenState {
    fn default() -> Self {
        let mut widgets = Widgets::new();
        let wp_field = widgets.add_text_field(TextField::new([0.0, 0.0, 180.0, 18.0], 32));
        let wp_add_btn = widgets.add_button(Button::new([0.0, 0.0, 72.0, 18.0], Text::literal("+ Add Here")));
        let close_btn = widgets.add_button(Button::new([0.0, 0.0, 68.0, 20.0], Text::literal("Done")));
        Self {
            active_tab: WardrobeTab::Capes,
            scroll_row: 0,
            wp_name_widgets: widgets,
            wp_field,
            wp_add_btn,
            close_btn,
            last_width: 0.0,
            last_height: 0.0,
            regions: Vec::new(),
            close_requested: false,
            reload_requested: false,
            save_requested: false,
            save_wp_requested: false,
        }
    }
}

impl WardrobeScreenState {
    pub fn reset_for_open(&mut self) {
        self.close_requested = false;
        self.scroll_row = 0;
        self.regions.clear();
    }

    fn rebuild_widgets(&mut self, sw: f32, sh: f32) {
        if (self.last_width - sw).abs() < 1.0 && (self.last_height - sh).abs() < 1.0 {
            return;
        }
        self.last_width = sw;
        self.last_height = sh;

        let panel_w = (sw - 40.0).clamp(320.0, 560.0);
        let panel_h = (sh - 36.0).clamp(210.0, 340.0);
        let px = ((sw - panel_w) * 0.5).floor();
        let py = ((sh - panel_h) * 0.5).floor();

        let existing = self
            .wp_name_widgets
            .text_field(self.wp_field)
            .map(|f| f.value().to_owned())
            .unwrap_or_default();

        let mut widgets = Widgets::new();
        let wp_field = widgets.add_text_field(TextField::new([px + 14.0, py + 58.0, 180.0, 18.0], 32));
        if let Some(f) = widgets.text_field_mut(wp_field) {
            f.set_value(&existing);
        }
        let wp_add_btn = widgets.add_button(Button::new(
            [px + 200.0, py + 58.0, 82.0, 18.0],
            Text::literal("+ Add Here"),
        ));
        let close_btn = widgets.add_button(Button::new(
            [px + panel_w - 78.0, py + panel_h - 28.0, 66.0, 20.0],
            Text::literal("Done"),
        ));
        self.wp_name_widgets = widgets;
        self.wp_field = wp_field;
        self.wp_add_btn = wp_add_btn;
        self.close_btn = close_btn;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        draw: &mut dyn DrawContext,
        host: &dyn ClientHost,
        mouse: [f32; 2],
        cfg: &ModConfig,
        capes: &BTreeMap<String, CapeDefinition>,
        textures: &DynamicCapeTextures,
        waypoints: &WaypointStore,
        photo: &PhotoModeState,
    ) {
        let [sw, sh] = draw.size();
        self.rebuild_widgets(sw, sh);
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
            (WardrobeTab::Utilities, "Utilities"),
            (WardrobeTab::Waypoints, "Waypoints"),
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
            WardrobeTab::Utilities => self.draw_utilities_tab(draw, mouse, px, body_y, panel_w, body_h, cfg, photo),
            WardrobeTab::Waypoints => self.draw_waypoints_tab(draw, mouse, px, body_y, panel_w, body_h, waypoints),
        }

        // Render widgets (always render Done button; show TextField & Add only on Waypoints tab)
        if self.active_tab == WardrobeTab::Waypoints {
            let _ = self.wp_name_widgets.draw(draw, host, mouse);
        } else if let Some(close_btn) = self.wp_name_widgets.button(self.close_btn) {
            let hover = over(close_btn.rect, mouse);
            draw.fill(close_btn.rect, if hover { 0xFF42_548A } else { 0xFF2A_3456 });
            draw.text("Done", [close_btn.rect[0] + 22.0, close_btn.rect[1] + 6.0], 0xFFFF_FFFF, true);
            self.regions.push(ClickRegion {
                rect: close_btn.rect,
                action: GuiAction::CloseScreen,
            });
        }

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

        self.draw_toggle_row(draw, mouse, [x0, by + 4.0, half, 18.0], "Physics", if cfg.cloth_physics { "Cloth 11x17" } else { "Classic Stick" }, GuiAction::ToggleCloth);
        self.draw_toggle_row(draw, mouse, [x1, by + 4.0, half, 18.0], "Shape", shape.label(), GuiAction::CycleShape);
        self.draw_toggle_row(draw, mouse, [x0, by + 26.0, half, 18.0], "Material", mat.label(), GuiAction::CycleMaterial);
        self.draw_toggle_row(draw, mouse, [x1, by + 26.0, half, 18.0], "Particles", part.label(), GuiAction::CycleParticles);
        self.draw_toggle_row(draw, mouse, [x0, by + 48.0, half, 18.0], "Emissive Glow", if cfg.glow_enabled { "ON" } else { "OFF" }, GuiAction::ToggleGlow);
        self.draw_toggle_row(draw, mouse, [x1, by + 48.0, half, 18.0], "Enchanted Glint", if cfg.enchanted_glint { "ON" } else { "OFF" }, GuiAction::ToggleGlint);
        self.draw_toggle_row(draw, mouse, [x0, by + 70.0, half, 18.0], "Motion Trail", if cfg.motion_trail { "ON" } else { "OFF" }, GuiAction::ToggleTrail);
        self.draw_toggle_row(draw, mouse, [x1, by + 70.0, half, 18.0], "Rustle Sounds", if cfg.cape_sounds { "ON" } else { "OFF" }, GuiAction::ToggleSounds);
        self.draw_toggle_row(draw, mouse, [x0, by + 92.0, half, 18.0], "Rain / Fire FX", if cfg.cape_fx { "ON" } else { "OFF" }, GuiAction::ToggleFx);
        self.draw_toggle_row(draw, mouse, [x1, by + 92.0, half, 18.0], "Elytra Wings", if cfg.elytra_cape_wings { "ON" } else { "OFF" }, GuiAction::ToggleElytra);

        // Motion % and Wear & Tear +/- rows
        self.draw_toggle_row(draw, mouse, [x0, by + 114.0, half * 0.72, 18.0], "Motion %", &format!("{}%", cfg.motion), GuiAction::StepMotion(10));
        self.draw_toggle_row(draw, mouse, [x0 + half * 0.74, by + 114.0, half * 0.26, 18.0], "-", "", GuiAction::StepMotion(-10));
        self.draw_toggle_row(draw, mouse, [x1, by + 114.0, half * 0.72, 18.0], "Wear %", &format!("{}%", cfg.wear_tear), GuiAction::StepWear(10));
        self.draw_toggle_row(draw, mouse, [x1 + half * 0.74, by + 114.0, half * 0.26, 18.0], "-", "", GuiAction::StepWear(-10));
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_utilities_tab(&mut self, draw: &mut dyn DrawContext, mouse: [f32; 2], px: f32, by: f32, pw: f32, _bh: f32, cfg: &ModConfig, photo: &PhotoModeState) {
        let half = ((pw - 30.0) * 0.5).floor();
        let x0 = px + 12.0;
        let x1 = px + 18.0 + half;
        let onoff = |b: bool| if b { "ON" } else { "OFF" };

        self.draw_toggle_row(draw, mouse, [x0, by + 4.0, half, 18.0], "Smooth Zoom", onoff(cfg.zoom.enabled), GuiAction::ToggleZoom);
        self.draw_toggle_row(draw, mouse, [x1, by + 4.0, half * 0.72, 18.0], "Zoom Factor", &format!("{:.1}x", cfg.zoom.default_factor), GuiAction::StepZoomFactor(1.0));
        self.draw_toggle_row(draw, mouse, [x1 + half * 0.74, by + 4.0, half * 0.26, 18.0], "-", "", GuiAction::StepZoomFactor(-1.0));

        let ch_name = STYLE_NAMES.get(cfg.crosshair.style as usize).copied().unwrap_or("Cross");
        self.draw_toggle_row(draw, mouse, [x0, by + 26.0, half, 18.0], "Custom Crosshair", onoff(cfg.crosshair.enabled), GuiAction::ToggleCrosshair);
        self.draw_toggle_row(draw, mouse, [x1, by + 26.0, half, 18.0], "Crosshair Style", ch_name, GuiAction::CycleCrosshairStyle);
        self.draw_toggle_row(draw, mouse, [x0, by + 48.0, half, 18.0], "Crosshair Size", &format!("{}", cfg.crosshair.size), GuiAction::StepCrosshairSize(1));
        self.draw_toggle_row(draw, mouse, [x1, by + 48.0, half, 18.0], "Crosshair Gap", &format!("{}", cfg.crosshair.gap), GuiAction::StepCrosshairGap(1));

        self.draw_toggle_row(draw, mouse, [x0, by + 70.0, half, 18.0], "Block Outline", onoff(cfg.block_outline.enabled), GuiAction::ToggleOutline);
        self.draw_toggle_row(draw, mouse, [x1, by + 70.0, half, 18.0], "Ore Outlines", onoff(cfg.block_outline.ore_highlights), GuiAction::ToggleOreOutline);
        self.draw_toggle_row(draw, mouse, [x0, by + 92.0, half, 18.0], "Outline Fill", onoff(cfg.block_outline.fill), GuiAction::ToggleOutlineFill);
        self.draw_toggle_row(draw, mouse, [x1, by + 92.0, half, 18.0], "Nametag Badge", onoff(cfg.nametag_badge.enabled), GuiAction::ToggleBadge);

        let f_mode = match cfg.low_fire.mode { 1 => "Soul Fire", 2 => "Custom", _ => "Vanilla" };
        self.draw_toggle_row(draw, mouse, [x0, by + 114.0, half * 0.72, 18.0], "Fire Height", &format!("{}%", cfg.low_fire.fire_height), GuiAction::StepFireHeight(-10));
        self.draw_toggle_row(draw, mouse, [x0 + half * 0.74, by + 114.0, half * 0.26, 18.0], "+", "", GuiAction::StepFireHeight(10));
        self.draw_toggle_row(draw, mouse, [x1, by + 114.0, half, 18.0], "Fire Style", f_mode, GuiAction::CycleFireMode);

        let filter_name = FILTER_NAMES.get(cfg.photo_mode.filter as usize).copied().unwrap_or("None");
        self.draw_toggle_row(draw, mouse, [x0, by + 136.0, half, 18.0], "Photo Mode", if photo.active { "ACTIVE" } else { "OFF" }, GuiAction::TogglePhotoMode);
        self.draw_toggle_row(draw, mouse, [x1, by + 136.0, half * 0.64, 18.0], "Filter", filter_name, GuiAction::CyclePhotoFilter);
        self.draw_toggle_row(draw, mouse, [x1 + half * 0.66, by + 136.0, half * 0.34, 18.0], "Grid", onoff(cfg.photo_mode.grid_rule_of_thirds), GuiAction::TogglePhotoGrid);
        self.draw_toggle_row(draw, mouse, [x0, by + 158.0, half * 0.58, 18.0], "Waypoints", onoff(cfg.waypoints.enabled), GuiAction::ToggleWaypoints);
        self.draw_toggle_row(draw, mouse, [x0 + half * 0.60, by + 158.0, half * 0.40, 18.0], "Beams", onoff(cfg.waypoints.show_beams), GuiAction::ToggleBeams);
        self.draw_toggle_row(draw, mouse, [x1, by + 158.0, half, 18.0], "Compass HUD", onoff(cfg.waypoints.show_compass), GuiAction::ToggleCompass);
    }

    fn draw_waypoints_tab(&mut self, draw: &mut dyn DrawContext, mouse: [f32; 2], px: f32, by: f32, pw: f32, bh: f32, waypoints: &WaypointStore) {
        let mut y = by + 32.0;
        let max_rows = ((bh - 38.0) / 20.0).floor().max(1.0) as usize;
        for (idx, wp) in waypoints.items.iter().enumerate().take(max_rows) {
            let row_w = pw - 96.0;
            let row_rect = [px + 12.0, y, row_w, 18.0];
            draw.fill(row_rect, 0xFF1A_2034);
            draw.fill([px + 14.0, y + 3.0, 10.0, 12.0], 0xFF00_0000 | (wp.rgb & 0x00FF_FFFF));
            draw.text(
                &format!("{} ({:.0}, {:.0}, {:.0})", wp.name, wp.x, wp.y, wp.z),
                [px + 28.0, y + 5.0],
                if wp.visible { 0xFFEC_F0FA } else { 0xFF7B_859E },
                true,
            );
            self.regions.push(ClickRegion {
                rect: row_rect,
                action: GuiAction::ToggleWaypointVisible(idx),
            });

            let del_rect = [px + 16.0 + row_w, y, 56.0, 18.0];
            draw.fill(del_rect, if over(del_rect, mouse) { 0xFF8A_3232 } else { 0xFF56_2424 });
            draw.text("Delete", [del_rect[0] + 10.0, del_rect[1] + 5.0], 0xFFFF_D6D6, true);
            self.regions.push(ClickRegion {
                rect: del_rect,
                action: GuiAction::DeleteWaypoint(idx),
            });
            y += 20.0;
        }
        if waypoints.items.is_empty() {
            draw.text("No waypoints yet. Enter a name above and click '+ Add Here'.", [px + 14.0, y + 8.0], 0xFF9AA6C4, false);
        }
    }

    pub fn handle_mouse_press(
        &mut self,
        host: &dyn ClientHost,
        mouse: [f32; 2],
        button: i32,
        modifiers: u32,
    ) -> (bool, Vec<GuiAction>) {
        let mut actions = Vec::new();
        if self.active_tab == WardrobeTab::Waypoints {
            let outcome = self.wp_name_widgets.mouse_pressed(host, mouse, button, modifiers);
            match outcome {
                Outcome::Pressed(id) if id == self.close_btn => {
                    actions.push(GuiAction::CloseScreen);
                    return (true, actions);
                }
                Outcome::Pressed(id) if id == self.wp_add_btn => {
                    actions.push(GuiAction::AddWaypoint);
                    return (true, actions);
                }
                _ if outcome.handled() => return (true, actions),
                _ => {}
            }
        }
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
        host: &dyn ClientHost,
        actions: Vec<GuiAction>,
        cfg: &mut ModConfig,
        waypoints: &mut WaypointStore,
        photo: &mut PhotoModeState,
        player_pos: Option<[f64; 3]>,
        player_dim: &str,
        now_ms: u64,
    ) {
        for act in actions {
            match act {
                GuiAction::SelectTab(tab) => {
                    self.active_tab = tab;
                    if tab != WardrobeTab::Waypoints {
                        self.wp_name_widgets.set_focus(host, None);
                    }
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
                GuiAction::ToggleCloth => {
                    cfg.cloth_physics = !cfg.cloth_physics;
                    self.save_requested = true;
                }
                GuiAction::StepMotion(d) => {
                    cfg.motion = (i16::from(cfg.motion) + d).clamp(0, 100) as u8;
                    self.save_requested = true;
                }
                GuiAction::CycleParticles => {
                    cfg.particle_effect = (cfg.particle_effect + 1) % 10;
                    cfg.particles_enabled = cfg.particle_effect != 0;
                    self.save_requested = true;
                }
                GuiAction::ToggleGlow => { cfg.glow_enabled = !cfg.glow_enabled; self.save_requested = true; }
                GuiAction::ToggleGlint => { cfg.enchanted_glint = !cfg.enchanted_glint; self.save_requested = true; }
                GuiAction::ToggleTrail => { cfg.motion_trail = !cfg.motion_trail; self.save_requested = true; }
                GuiAction::ToggleSounds => { cfg.cape_sounds = !cfg.cape_sounds; self.save_requested = true; }
                GuiAction::ToggleFx => { cfg.cape_fx = !cfg.cape_fx; self.save_requested = true; }
                GuiAction::StepWear(d) => {
                    cfg.wear_tear = (i16::from(cfg.wear_tear) + d).clamp(0, 100) as u8;
                    self.save_requested = true;
                }
                GuiAction::ToggleElytra => { cfg.elytra_cape_wings = !cfg.elytra_cape_wings; self.save_requested = true; }
                GuiAction::ToggleZoom => { cfg.zoom.enabled = !cfg.zoom.enabled; self.save_requested = true; }
                GuiAction::StepZoomFactor(d) => {
                    cfg.zoom.default_factor = (cfg.zoom.default_factor + d).clamp(1.5, 50.0);
                    self.save_requested = true;
                }
                GuiAction::ToggleCrosshair => { cfg.crosshair.enabled = !cfg.crosshair.enabled; self.save_requested = true; }
                GuiAction::CycleCrosshairStyle => { cfg.crosshair.style = (cfg.crosshair.style + 1) % 8; self.save_requested = true; }
                GuiAction::StepCrosshairSize(d) => { cfg.crosshair.size = (cfg.crosshair.size as i8 + d).clamp(1, 10) as u8; self.save_requested = true; }
                GuiAction::StepCrosshairGap(d) => { cfg.crosshair.gap = (cfg.crosshair.gap as i8 + d).clamp(0, 8) as u8; self.save_requested = true; }
                GuiAction::ToggleWaypoints => {
                    cfg.waypoints.enabled = !cfg.waypoints.enabled;
                    self.save_requested = true;
                }
                GuiAction::ToggleBeams => { cfg.waypoints.show_beams = !cfg.waypoints.show_beams; self.save_requested = true; }
                GuiAction::ToggleCompass => { cfg.waypoints.show_compass = !cfg.waypoints.show_compass; self.save_requested = true; }
                GuiAction::ToggleOutline => { cfg.block_outline.enabled = !cfg.block_outline.enabled; self.save_requested = true; }
                GuiAction::ToggleOreOutline => { cfg.block_outline.ore_highlights = !cfg.block_outline.ore_highlights; self.save_requested = true; }
                GuiAction::ToggleOutlineFill => { cfg.block_outline.fill = !cfg.block_outline.fill; self.save_requested = true; }
                GuiAction::StepFireHeight(d) => {
                    cfg.low_fire.fire_height = (i16::from(cfg.low_fire.fire_height) + d).clamp(0, 100) as u8;
                    self.save_requested = true;
                }
                GuiAction::CycleFireMode => { cfg.low_fire.mode = (cfg.low_fire.mode + 1) % 3; self.save_requested = true; }
                GuiAction::CyclePhotoFilter => {
                    cfg.photo_mode.filter = (cfg.photo_mode.filter + 1) % 5;
                    self.save_requested = true;
                }
                GuiAction::TogglePhotoGrid => {
                    cfg.photo_mode.grid_rule_of_thirds = !cfg.photo_mode.grid_rule_of_thirds;
                    self.save_requested = true;
                }
                GuiAction::TogglePhotoMode => {
                    photo.request_toggle(&cfg.photo_mode);
                    self.close_requested = true;
                }
                GuiAction::ToggleBadge => { cfg.nametag_badge.enabled = !cfg.nametag_badge.enabled; self.save_requested = true; }
                GuiAction::AddWaypoint => {
                    if let Some(pos) = player_pos {
                        let raw = self
                            .wp_name_widgets
                            .text_field(self.wp_field)
                            .map(|f| f.value().to_owned())
                            .unwrap_or_default();
                        let name = sanitize_name(&raw);
                        let rgb = WAYPOINT_PALETTE[waypoints.items.len() % WAYPOINT_PALETTE.len()];
                        if waypoints.add(Waypoint {
                            name,
                            x: pos[0],
                            y: pos[1],
                            z: pos[2],
                            dimension: player_dim.to_owned(),
                            rgb,
                            visible: true,
                            is_death: false,
                            created_ms: now_ms,
                        }) {
                            if let Some(f) = self.wp_name_widgets.text_field_mut(self.wp_field) {
                                f.set_value("");
                            }
                            self.save_wp_requested = true;
                        }
                    }
                }
                GuiAction::ToggleWaypointVisible(i) => {
                    if let Some(w) = waypoints.items.get_mut(i) {
                        w.visible = !w.visible;
                        self.save_wp_requested = true;
                    }
                }
                GuiAction::DeleteWaypoint(i) => {
                    if i < waypoints.items.len() {
                        waypoints.items.remove(i);
                        self.save_wp_requested = true;
                    }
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
        for col in 0..10u32 {
            let sx = (((1.5 + col as f32) * (w as f32 / 64.0)).floor() as u32).min(w - 1);
            let idx = ((sy * w + sx) * 4) as usize;
            let [r, g, b, a] = [rgba[idx], rgba[idx + 1], rgba[idx + 2], rgba[idx + 3]];
            if a >= 128 {
                let argb = (u32::from(a) << 24) | (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b);
                draw.fill(
                    [
                        dst[0] + col as f32 * cell_w,
                        dst[1] + row as f32 * cell_h,
                        cell_w.ceil(),
                        cell_h.ceil(),
                    ],
                    argb,
                );
                drew_any = true;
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
