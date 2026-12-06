//! Persisted configuration (`config.json`) and Horizon Settings registration sync.

use crate::physics::style::{CapeMaterial, CapeShape};
use crate::physics::vanilla::CapePhysicsMode;
use mod_api::{ClientHost, ConfigFiles, ConfigPath, SettingSpec};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MOD_ID: &str = "custom_capes_hzn";
pub const CONFIG_FILE: &str = "custom_capes_hzn/config.json";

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
    CherryBlossom = 10,
}

impl ParticleEffectKind {
    pub const LABELS: [&'static str; 11] = [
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
        "Cherry Blossom",
    ];
    pub const COUNT: usize = Self::LABELS.len();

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
            10 => Self::CherryBlossom,
            _ => Self::None,
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "off" | "none" => Some(Self::None),
            "souls" | "soul" => Some(Self::Souls),
            "embers" | "flame" | "fire" => Some(Self::Embers),
            "soul_fire" | "soulfire" => Some(Self::SoulFire),
            "snow" | "snowflake" => Some(Self::Snow),
            "sparkles" | "end_rod" => Some(Self::Sparkles),
            "hearts" | "heart" => Some(Self::Hearts),
            "notes" | "note" => Some(Self::Notes),
            "magic" | "enchant" => Some(Self::Magic),
            "glow" => Some(Self::Glow),
            "cherry" | "cherry_leaves" | "cherry_blossom" | "sakura" => Some(Self::CherryBlossom),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        Self::LABELS[self as usize]
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    pub player_capes: BTreeMap<String, String>,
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
            player_capes: BTreeMap::new(),
        }
    }
}

impl ModConfig {
    pub fn clamp(&mut self) {
        self.physics_mode = self.physics_mode.min(2);
        self.shape = self.shape.min(5);
        self.material = self.material.min(3);
        self.motion = self.motion.min(100);
        self.particle_effect = self.particle_effect.min((ParticleEffectKind::COUNT - 1) as u8);
        self.wear_tear = self.wear_tear.min(100);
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

    /// Applies a single host setting by key without re-clamping; returns `true` for known keys.
    fn apply_host_setting(&mut self, host: &dyn ClientHost, key: &str) -> bool {
        match key {
            "capes_enabled" => {
                if let Some(v) = host.setting_bool(key) {
                    self.capes_enabled = v;
                }
            }
            "physics_mode" => {
                if let Some(v) = host.setting_choice(key) {
                    self.physics_mode = v.min(2) as u8;
                }
            }
            "shape" => {
                if let Some(v) = host.setting_choice(key) {
                    self.shape = v.min(5) as u8;
                }
            }
            "material" => {
                if let Some(v) = host.setting_choice(key) {
                    self.material = v.min(3) as u8;
                }
            }
            "motion" => {
                if let Some(v) = host.setting_f64(key) {
                    self.motion = v.round().clamp(0.0, 100.0) as u8;
                }
            }
            "particles" => {
                if let Some(v) = host.setting_choice(key) {
                    self.particle_effect = v.min((ParticleEffectKind::COUNT - 1) as u32) as u8;
                    self.particles_enabled = v != 0;
                }
            }
            "glow" => {
                if let Some(v) = host.setting_bool(key) {
                    self.glow_enabled = v;
                }
            }
            "enchanted" => {
                if let Some(v) = host.setting_bool(key) {
                    self.enchanted_glint = v;
                }
            }
            "trail" => {
                if let Some(v) = host.setting_bool(key) {
                    self.motion_trail = v;
                }
            }
            "sounds" => {
                if let Some(v) = host.setting_bool(key) {
                    self.cape_sounds = v;
                }
            }
            "fx" => {
                if let Some(v) = host.setting_bool(key) {
                    self.cape_fx = v;
                }
            }
            "wear_tear" => {
                if let Some(v) = host.setting_f64(key) {
                    self.wear_tear = v.round().clamp(0.0, 100.0) as u8;
                }
            }
            _ => return false,
        }
        true
    }

    /// Update a single setting from Options > Mods (used by `Hooks::setting_changed`).
    pub fn pull_single_host_setting(&mut self, host: &dyn ClientHost, key: &str) -> bool {
        if self.apply_host_setting(host, key) {
            self.clamp();
            true
        } else {
            false
        }
    }

    /// Update runtime toggles from Options > Mods settings at startup.
    pub fn pull_host_settings(&mut self, host: &dyn ClientHost) {
        for key in [
            "capes_enabled",
            "physics_mode",
            "shape",
            "material",
            "motion",
            "particles",
            "glow",
            "enchanted",
            "trail",
            "sounds",
            "fx",
            "wear_tear",
        ] {
            let _ = self.apply_host_setting(host, key);
        }
        self.clamp();
    }

    /// Persist only Options > Mods fields that changed compared to `prev`.
    pub fn push_changed_host_settings(&self, prev: &ModConfig, host: &dyn ClientHost) {
        let b = |v: bool| if v { "true" } else { "false" };
        if prev.capes_enabled != self.capes_enabled {
            host.set_setting(MOD_ID, "capes_enabled", b(self.capes_enabled));
        }
        if prev.physics_mode != self.physics_mode {
            host.set_setting(MOD_ID, "physics_mode", &self.physics_mode.to_string());
        }
        if prev.shape != self.shape {
            host.set_setting(MOD_ID, "shape", &self.shape.to_string());
        }
        if prev.material != self.material {
            host.set_setting(MOD_ID, "material", &self.material.to_string());
        }
        if prev.motion != self.motion {
            host.set_setting(MOD_ID, "motion", &self.motion.to_string());
        }
        if prev.particle_effect != self.particle_effect || prev.particles_enabled != self.particles_enabled {
            let val = if self.particles_enabled { self.particle_effect } else { 0 };
            host.set_setting(MOD_ID, "particles", &val.to_string());
        }
        if prev.glow_enabled != self.glow_enabled {
            host.set_setting(MOD_ID, "glow", b(self.glow_enabled));
        }
        if prev.enchanted_glint != self.enchanted_glint {
            host.set_setting(MOD_ID, "enchanted", b(self.enchanted_glint));
        }
        if prev.motion_trail != self.motion_trail {
            host.set_setting(MOD_ID, "trail", b(self.motion_trail));
        }
        if prev.cape_sounds != self.cape_sounds {
            host.set_setting(MOD_ID, "sounds", b(self.cape_sounds));
        }
        if prev.cape_fx != self.cape_fx {
            host.set_setting(MOD_ID, "fx", b(self.cape_fx));
        }
        if prev.wear_tear != self.wear_tear {
            host.set_setting(MOD_ID, "wear_tear", &self.wear_tear.to_string());
        }
    }

    pub fn json_fields_differ(&self, other: &ModConfig) -> bool {
        self.equipped_cape != other.equipped_cape || self.player_capes != other.player_capes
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
        SettingSpec::range("wear_tear", "custom_capes_hzn.setting.wear_tear", 0.0, 100.0, 5.0, 0.0),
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
        cfg.motion = 200;
        cfg.wear_tear = 250;
        cfg.physics_mode = 9;
        cfg.clamp();
        assert_eq!(cfg.shape, 5);
        assert_eq!(cfg.motion, 100);
        assert_eq!(cfg.wear_tear, 100);
        assert_eq!(cfg.physics_mode, 2);

        let json = serde_json::to_vec(&cfg).unwrap();
        let parsed: ModConfig = serde_json::from_slice(&json).unwrap();
        assert_eq!(parsed.equipped_cape, "royal");
        assert_eq!(parsed.shape, 5);
        assert_eq!(parsed.motion, 100);
        assert_eq!(parsed.wear_tear, 100);
        assert_eq!(parsed.physics_mode, 2);
    }

    #[test]
    fn legacy_cloth_config_defaults_to_vanilla_physics() {
        let legacy_json = br#"{"equipped_cape":"royal","cloth_physics":true,"elytra_cape_wings":true,"zoom":{"enabled":true},"waypoints":{"enabled":true}}"#;
        let parsed: ModConfig = serde_json::from_slice(legacy_json).unwrap();
        assert_eq!(parsed.physics_mode(), CapePhysicsMode::Vanilla);
        assert_eq!(parsed.physics_mode, 0);
    }

    #[test]
    fn cherry_blossom_particle_lookup_and_clamp() {
        assert_eq!(ParticleEffectKind::from_index(10), ParticleEffectKind::CherryBlossom);
        assert_eq!(ParticleEffectKind::CherryBlossom.label(), "Cherry Blossom");
        assert_eq!(ParticleEffectKind::from_name("cherry"), Some(ParticleEffectKind::CherryBlossom));
        assert_eq!(ParticleEffectKind::from_name("sakura"), Some(ParticleEffectKind::CherryBlossom));
        assert_eq!(
            ParticleEffectKind::from_name("cherry_blossom"),
            Some(ParticleEffectKind::CherryBlossom)
        );
        assert_eq!(ParticleEffectKind::from_name("cherry_leaves"), Some(ParticleEffectKind::CherryBlossom));

        let mut cfg = ModConfig::default();
        cfg.particle_effect = 99;
        cfg.clamp();
        assert_eq!(cfg.particle_effect, 10);
        assert_eq!(cfg.effect_kind(), ParticleEffectKind::CherryBlossom);
    }

    #[test]
    fn json_fields_differ_tracks_equipped_and_player_capes_only() {
        let a = ModConfig::default();
        let mut b = ModConfig::default();
        b.shape = 3;
        b.wear_tear = 50;
        b.motion_trail = true;
        assert!(!a.json_fields_differ(&b));

        b.equipped_cape = "flame".to_owned();
        assert!(a.json_fields_differ(&b));

        b.equipped_cape = a.equipped_cape.clone();
        b.player_capes.insert("steve".to_owned(), "royal".to_owned());
        assert!(a.json_fields_differ(&b));
    }

    #[test]
    fn wear_tear_is_registered_in_setting_specs() {
        let specs = setting_specs();
        assert!(specs.iter().any(|s| s.key == "wear_tear"));
    }
}
