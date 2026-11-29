//! Persisted configuration (`config.json`, `waypoints.json`) and Horizon Settings registration sync.

use crate::physics::style::{CapeMaterial, CapeShape};
use crate::physics::vanilla::CapePhysicsMode;
use mod_api::{ClientHost, ConfigFiles, ConfigPath, SettingSpec};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MOD_ID: &str = "custom_capes_hzn";
pub const CONFIG_FILE: &str = "custom_capes_hzn/config.json";
pub const WAYPOINTS_FILE: &str = "custom_capes_hzn/waypoints.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum ParticleEffectKind {
    None = 0,
    Souls = 1,
    Embers = 2,
    SoulFire = 3,
    Snow = 4,
    Sparkles = 5,
    Hearts = 6,
    Notes = 7,
    Magic = 8,
    Glow = 9,
}

impl ParticleEffectKind {
    pub const LABELS: [&'static str; 10] = [
        "Off",
        "Souls",
        "Embers",
        "Soul Fire",
        "Snow",
        "Sparkles",
        "Hearts",
        "Notes",
        "Magic",
        "Glow",
    ];

    pub fn from_index(idx: usize) -> Self {
        match idx {
            1 => Self::Souls,
            2 => Self::Embers,
            3 => Self::SoulFire,
            4 => Self::Snow,
            5 => Self::Sparkles,
            6 => Self::Hearts,
            7 => Self::Notes,
            8 => Self::Magic,
            9 => Self::Glow,
            _ => Self::None,
        }
    }

    pub fn label(self) -> &'static str {
        Self::LABELS[self as usize]
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ZoomConfig {
    pub enabled: bool,
    pub default_factor: f32,
    pub smooth: bool,
    pub scroll_adjust: bool,
    pub reduce_sensitivity: bool,
}

impl Default for ZoomConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            default_factor: 4.0,
            smooth: true,
            scroll_adjust: true,
            reduce_sensitivity: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct CrosshairConfig {
    pub enabled: bool,
    /// 0=Cross, 1=Dot, 2=Circle, 3=T, 4=X, 5=Square, 6=Arrow, 7=Diamond
    pub style: u8,
    pub size: u8,
    pub gap: u8,
    pub thickness: u8,
    pub center_dot: bool,
    pub outline: bool,
    pub argb: u32,
}

impl Default for CrosshairConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            style: 0,
            size: 5,
            gap: 2,
            thickness: 1,
            center_dot: true,
            outline: true,
            argb: 0xEEFF_FFFF,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct WaypointsConfig {
    pub enabled: bool,
    pub show_beams: bool,
    pub show_compass: bool,
    pub show_offscreen_arrows: bool,
    pub auto_death_waypoint: bool,
    pub max_distance: f32,
}

impl Default for WaypointsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            show_beams: true,
            show_compass: true,
            show_offscreen_arrows: true,
            auto_death_waypoint: true,
            max_distance: 2048.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct BlockOutlineConfig {
    pub enabled: bool,
    pub rgb: u32,
    pub alpha: u8,
    pub thickness: f32,
    pub fill: bool,
    pub fill_argb: u32,
    pub ore_highlights: bool,
    /// 11 ore colors (`coal, iron, copper, gold, redstone, lapis, diamond, emerald, quartz, debris, other`), RGB.
    pub ore_colors: [u32; 11],
}

pub const DEFAULT_ORE_COLORS: [u32; 11] = [
    0x3A3A3A, // coal
    0xD8AF93, // iron
    0xE0735A, // copper
    0xFCEE4B, // gold
    0xFF2020, // redstone
    0x2D5F98, // lapis
    0x4AEED9, // diamond
    0x17DD62, // emerald
    0xEDE6FA, // quartz
    0x8A5D4A, // ancient debris
    0xFF6700, // other ores
];

impl Default for BlockOutlineConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            rgb: 0x00FFCC,
            alpha: 210,
            thickness: 2.0,
            fill: false,
            fill_argb: 0x3400_FFCC,
            ore_highlights: false,
            ore_colors: DEFAULT_ORE_COLORS,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct LowFireConfig {
    /// 0..=100 percentage height (`100` = vanilla).
    pub fire_height: u8,
    /// 0=Vanilla flame, 1=Soul fire, 2=Solid tint color
    pub mode: u8,
    pub rgb: u32,
    pub alpha: u8,
}

impl Default for LowFireConfig {
    fn default() -> Self {
        Self {
            fire_height: 55,
            mode: 0,
            rgb: 0x3F8AFF,
            alpha: 230,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PhotoModeConfig {
    pub hide_hud: bool,
    pub grid_rule_of_thirds: bool,
    /// 0=None, 1=Warm, 2=Cool, 3=Dusk, 4=Vintage
    pub filter: u8,
    pub default_roll_deg: f32,
}

impl Default for PhotoModeConfig {
    fn default() -> Self {
        Self {
            hide_hud: true,
            grid_rule_of_thirds: true,
            filter: 0,
            default_roll_deg: 0.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct NametagBadgeConfig {
    pub enabled: bool,
    pub badge: String,
    pub rgb: u32,
}

impl Default for NametagBadgeConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            badge: "✦".to_owned(),
            rgb: 0xFFD25A,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ModConfig {
    pub capes_enabled: bool,
    pub equipped_cape: String,
    /// `0 = Vanilla`, `1 = Classic Stick`, `2 = Cloth 11x17`
    pub physics_mode: u8,
    pub shape: u8,
    pub material: u8,
    pub motion: u8,
    pub particles_enabled: bool,
    pub particle_effect: u8,
    pub glow_enabled: bool,
    pub enchanted_glint: bool,
    pub motion_trail: bool,
    pub cape_sounds: bool,
    pub cape_fx: bool,
    pub wear_tear: u8,
    pub custom_elytra_wings: bool,
    pub player_capes: BTreeMap<String, String>,
    pub zoom: ZoomConfig,
    pub crosshair: CrosshairConfig,
    pub waypoints: WaypointsConfig,
    pub block_outline: BlockOutlineConfig,
    pub low_fire: LowFireConfig,
    pub photo_mode: PhotoModeConfig,
    pub nametag_badge: NametagBadgeConfig,
}

impl Default for ModConfig {
    fn default() -> Self {
        Self {
            capes_enabled: true,
            equipped_cape: "royal".to_owned(),
            physics_mode: CapePhysicsMode::Vanilla as u8,
            shape: 0,
            material: 0,
            motion: 100,
            particles_enabled: true,
            particle_effect: ParticleEffectKind::Sparkles as u8,
            glow_enabled: true,
            enchanted_glint: false,
            motion_trail: false,
            cape_sounds: true,
            cape_fx: true,
            wear_tear: 0,
            custom_elytra_wings: false,
            player_capes: BTreeMap::new(),
            zoom: ZoomConfig::default(),
            crosshair: CrosshairConfig::default(),
            waypoints: WaypointsConfig::default(),
            block_outline: BlockOutlineConfig::default(),
            low_fire: LowFireConfig::default(),
            photo_mode: PhotoModeConfig::default(),
            nametag_badge: NametagBadgeConfig::default(),
        }
    }
}

impl ModConfig {
    pub fn clamp(&mut self) {
        self.physics_mode = self.physics_mode.min(2);
        self.shape = self.shape.min(5);
        self.material = self.material.min(3);
        self.motion = self.motion.min(100);
        self.particle_effect = self.particle_effect.min(9);
        self.wear_tear = self.wear_tear.min(100);
        self.zoom.default_factor = self.zoom.default_factor.clamp(1.5, 50.0);
        self.crosshair.style = self.crosshair.style.min(7);
        self.crosshair.size = self.crosshair.size.clamp(1, 10);
        self.crosshair.gap = self.crosshair.gap.min(8);
        self.crosshair.thickness = self.crosshair.thickness.clamp(1, 4);
        self.waypoints.max_distance = self.waypoints.max_distance.clamp(64.0, 16384.0);
        self.block_outline.rgb &= 0x00FF_FFFF;
        self.block_outline.thickness = self.block_outline.thickness.clamp(1.0, 5.0);
        self.low_fire.fire_height = self.low_fire.fire_height.min(100);
        self.low_fire.mode = self.low_fire.mode.min(2);
        self.low_fire.rgb &= 0x00FF_FFFF;
        self.photo_mode.filter = self.photo_mode.filter.min(4);
        self.photo_mode.default_roll_deg = self.photo_mode.default_roll_deg.clamp(-30.0, 30.0);
        self.nametag_badge.rgb &= 0x00FF_FFFF;
        if self.equipped_cape.trim().is_empty() {
            self.equipped_cape = "royal".to_owned();
        }
    }

    pub fn physics_mode(&self) -> CapePhysicsMode {
        CapePhysicsMode::from_index(self.physics_mode as usize)
    }

    pub fn cape_shape(&self) -> CapeShape {
        CapeShape::from_index(self.shape as usize)
    }

    pub fn cape_material(&self) -> CapeMaterial {
        CapeMaterial::from_index(self.material as usize)
    }

    pub fn effect_kind(&self) -> ParticleEffectKind {
        if !self.particles_enabled {
            ParticleEffectKind::None
        } else {
            ParticleEffectKind::from_index(self.particle_effect as usize)
        }
    }

    pub fn load_from_files(files: &dyn ConfigFiles) -> Self {
        let Ok(path) = ConfigPath::new(CONFIG_FILE) else {
            return Self::default();
        };
        match files.read(&path) {
            Ok(bytes) => {
                let mut cfg: Self = serde_json::from_slice(&bytes).unwrap_or_default();
                cfg.clamp();
                cfg
            }
            Err(_) => Self::default(),
        }
    }

    pub fn save_to_files(&self, files: &dyn ConfigFiles) {
        if let (Ok(path), Ok(bytes)) = (ConfigPath::new(CONFIG_FILE), serde_json::to_vec_pretty(self)) {
            let _ = files.write(&path, &bytes);
        }
    }

    /// Update runtime toggles from Options > Mods settings when modified there.
    pub fn pull_host_settings(&mut self, host: &dyn ClientHost) {
        if let Some(v) = host.setting_bool("capes_enabled") {
            self.capes_enabled = v;
        }
        if let Some(v) = host.setting_choice("physics_mode") {
            self.physics_mode = v.min(2) as u8;
        }
        if let Some(v) = host.setting_choice("shape") {
            self.shape = v.min(5) as u8;
        }
        if let Some(v) = host.setting_choice("material") {
            self.material = v.min(3) as u8;
        }
        if let Some(v) = host.setting_f64("motion") {
            self.motion = v.round().clamp(0.0, 100.0) as u8;
        }
        if let Some(v) = host.setting_choice("particles") {
            self.particle_effect = v.min(9) as u8;
            self.particles_enabled = v != 0;
        }
        if let Some(v) = host.setting_bool("glow") {
            self.glow_enabled = v;
        }
        if let Some(v) = host.setting_bool("enchanted") {
            self.enchanted_glint = v;
        }
        if let Some(v) = host.setting_bool("trail") {
            self.motion_trail = v;
        }
        if let Some(v) = host.setting_bool("sounds") {
            self.cape_sounds = v;
        }
        if let Some(v) = host.setting_bool("fx") {
            self.cape_fx = v;
        }
        if let Some(v) = host.setting_bool("custom_elytra_wings") {
            self.custom_elytra_wings = v;
        }
        if let Some(v) = host.setting_bool("zoom_enabled") {
            self.zoom.enabled = v;
        }
        if let Some(v) = host.setting_f64("zoom_factor") {
            self.zoom.default_factor = (v as f32).clamp(1.5, 50.0);
        }
        if let Some(v) = host.setting_bool("crosshair_enabled") {
            self.crosshair.enabled = v;
        }
        if let Some(v) = host.setting_choice("crosshair_style") {
            self.crosshair.style = v.min(7) as u8;
        }
        if let Some(v) = host.setting_bool("waypoints_enabled") {
            self.waypoints.enabled = v;
        }
        if let Some(v) = host.setting_bool("block_outline_enabled") {
            self.block_outline.enabled = v;
        }
        if let Some(v) = host.setting_bool("ore_highlights") {
            self.block_outline.ore_highlights = v;
        }
        if let Some(v) = host.setting_color("block_outline_color") {
            self.block_outline.rgb = v & 0x00FF_FFFF;
        }
        if let Some(v) = host.setting_f64("fire_height") {
            self.low_fire.fire_height = v.round().clamp(0.0, 100.0) as u8;
        }
        if let Some(v) = host.setting_bool("nametag_badge") {
            self.nametag_badge.enabled = v;
        }
        self.clamp();
    }

    pub fn push_host_settings(&self, host: &dyn ClientHost) {
        host.set_setting(MOD_ID, "capes_enabled", if self.capes_enabled { "true" } else { "false" });
        host.set_setting(MOD_ID, "physics_mode", &self.physics_mode.to_string());
        host.set_setting(MOD_ID, "shape", &self.shape.to_string());
        host.set_setting(MOD_ID, "material", &self.material.to_string());
        host.set_setting(MOD_ID, "motion", &self.motion.to_string());
        host.set_setting(MOD_ID, "particles", &self.particle_effect.to_string());
        host.set_setting(MOD_ID, "glow", if self.glow_enabled { "true" } else { "false" });
        host.set_setting(MOD_ID, "enchanted", if self.enchanted_glint { "true" } else { "false" });
        host.set_setting(MOD_ID, "trail", if self.motion_trail { "true" } else { "false" });
        host.set_setting(MOD_ID, "sounds", if self.cape_sounds { "true" } else { "false" });
        host.set_setting(MOD_ID, "fx", if self.cape_fx { "true" } else { "false" });
        host.set_setting(MOD_ID, "custom_elytra_wings", if self.custom_elytra_wings { "true" } else { "false" });
        host.set_setting(MOD_ID, "zoom_enabled", if self.zoom.enabled { "true" } else { "false" });
        host.set_setting(MOD_ID, "zoom_factor", &format!("{:.1}", self.zoom.default_factor));
        host.set_setting(MOD_ID, "crosshair_enabled", if self.crosshair.enabled { "true" } else { "false" });
        host.set_setting(MOD_ID, "crosshair_style", &self.crosshair.style.to_string());
        host.set_setting(MOD_ID, "waypoints_enabled", if self.waypoints.enabled { "true" } else { "false" });
        host.set_setting(MOD_ID, "block_outline_enabled", if self.block_outline.enabled { "true" } else { "false" });
        host.set_setting(MOD_ID, "ore_highlights", if self.block_outline.ore_highlights { "true" } else { "false" });
        host.set_setting(MOD_ID, "block_outline_color", &format!("#{:06x}", self.block_outline.rgb & 0x00FF_FFFF));
        host.set_setting(MOD_ID, "fire_height", &self.low_fire.fire_height.to_string());
        host.set_setting(MOD_ID, "nametag_badge", if self.nametag_badge.enabled { "true" } else { "false" });
    }
}

pub fn setting_specs() -> Vec<SettingSpec> {
    vec![
        SettingSpec::toggle("capes_enabled", "custom_capes_hzn.setting.capes_enabled", true)
            .tooltip("custom_capes_hzn.setting.capes_enabled.tip"),
        SettingSpec::choice(
            "physics_mode",
            "custom_capes_hzn.setting.physics_mode",
            CapePhysicsMode::LABELS,
            0,
        )
        .tooltip("custom_capes_hzn.setting.physics_mode.tip"),
        SettingSpec::choice(
            "shape",
            "custom_capes_hzn.setting.shape",
            ["Classic", "Tattered", "Pointed", "Short", "Royal", "Tassels"],
            0,
        ),
        SettingSpec::choice(
            "material",
            "custom_capes_hzn.setting.material",
            ["Cloth", "Silk", "Leather", "Chainmail"],
            0,
        ),
        SettingSpec::range("motion", "custom_capes_hzn.setting.motion", 0.0, 100.0, 5.0, 100.0),
        SettingSpec::choice(
            "particles",
            "custom_capes_hzn.setting.particles",
            ParticleEffectKind::LABELS,
            ParticleEffectKind::Sparkles as usize,
        ),
        SettingSpec::toggle("glow", "custom_capes_hzn.setting.glow", true),
        SettingSpec::toggle("enchanted", "custom_capes_hzn.setting.enchanted", false),
        SettingSpec::toggle("trail", "custom_capes_hzn.setting.trail", false),
        SettingSpec::toggle("sounds", "custom_capes_hzn.setting.sounds", true),
        SettingSpec::toggle("fx", "custom_capes_hzn.setting.fx", true),
        SettingSpec::toggle("custom_elytra_wings", "custom_capes_hzn.setting.custom_elytra_wings", false)
            .tooltip("custom_capes_hzn.setting.custom_elytra_wings.tip"),
        SettingSpec::toggle("zoom_enabled", "custom_capes_hzn.setting.zoom_enabled", true),
        SettingSpec::range("zoom_factor", "custom_capes_hzn.setting.zoom_factor", 1.5, 50.0, 0.5, 4.0),
        SettingSpec::toggle("crosshair_enabled", "custom_capes_hzn.setting.crosshair_enabled", false),
        SettingSpec::choice(
            "crosshair_style",
            "custom_capes_hzn.setting.crosshair_style",
            ["Cross", "Dot", "Circle", "T", "X", "Square", "Arrow", "Diamond"],
            0,
        ),
        SettingSpec::toggle("waypoints_enabled", "custom_capes_hzn.setting.waypoints_enabled", true),
        SettingSpec::toggle("block_outline_enabled", "custom_capes_hzn.setting.block_outline_enabled", false),
        SettingSpec::toggle("ore_highlights", "custom_capes_hzn.setting.ore_highlights", false),
        SettingSpec::color("block_outline_color", "Outline Color", 0x00FFCC),
        SettingSpec::range("fire_height", "custom_capes_hzn.setting.fire_height", 0.0, 100.0, 5.0, 55.0),
        SettingSpec::toggle("nametag_badge", "custom_capes_hzn.setting.nametag_badge", true),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_pass_horizon_validation() {
        for spec in setting_specs() {
            assert!(spec.check().is_ok(), "invalid setting {:?}", spec.key);
        }
    }

    #[test]
    fn config_round_trip_and_clamp() {
        let mut cfg = ModConfig::default();
        cfg.shape = 99;
        cfg.low_fire.fire_height = 250;
        cfg.zoom.default_factor = 120.0;
        cfg.clamp();
        assert_eq!(cfg.shape, 5);
        assert_eq!(cfg.low_fire.fire_height, 100);
        assert_eq!(cfg.zoom.default_factor, 50.0);

        let json = serde_json::to_vec(&cfg).unwrap();
        let parsed: ModConfig = serde_json::from_slice(&json).unwrap();
        assert_eq!(parsed.equipped_cape, "royal");
        assert_eq!(parsed.shape, 5);
    }

    #[test]
    fn legacy_cloth_config_defaults_to_vanilla_physics() {
        let legacy_json = br#"{"equipped_cape":"royal","cloth_physics":true,"elytra_cape_wings":true}"#;
        let parsed: ModConfig = serde_json::from_slice(legacy_json).unwrap();
        assert_eq!(parsed.physics_mode(), CapePhysicsMode::Vanilla);
        assert_eq!(parsed.physics_mode, 0);
        assert!(!parsed.custom_elytra_wings);
    }
}
