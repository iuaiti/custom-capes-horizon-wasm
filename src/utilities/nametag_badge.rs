//! Player Nametag Badge appending (`NametagBadgeMixin`, `CapeInfo`).

use crate::config::NametagBadgeConfig;

pub fn format_badge_name(base_name: &str, cfg: &NametagBadgeConfig) -> Option<String> {
    if !cfg.enabled || cfg.badge.trim().is_empty() {
        return None;
    }
    Some(format!("{} {}", cfg.badge.trim(), base_name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badge_formats_prefix_when_enabled() {
        let cfg = NametagBadgeConfig::default();
        assert_eq!(format_badge_name("Steve", &cfg).as_deref(), Some("✦ Steve"));
    }
}
