//! Cape catalog, active player state matching, and texture selection.

pub mod builtin;
pub mod loader;

use loader::{CapePixels, DecodedImage};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum CapeState {
    Sneak = 0,
    Sprint = 1,
    Glide = 2,
    Swim = 3,
    Hurt = 4,
}

impl CapeState {
    /// Priority order matching `CapeStates.java`: Hurt -> Glide -> Swim -> Sneak -> Sprint.
    pub const PRIORITY: [Self; 5] = [
        Self::Hurt,
        Self::Glide,
        Self::Swim,
        Self::Sneak,
        Self::Sprint,
    ];

    pub const LOW_HEALTH_RATIO: f32 = 0.30;

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn select(
        crouching: bool,
        sprinting: bool,
        gliding: bool,
        swimming: bool,
        health: f32,
        max_health: f32,
    ) -> Option<Self> {
        let hurt = max_health > 0.0 && (health / max_health) <= Self::LOW_HEALTH_RATIO;
        let active = [crouching, sprinting, gliding, swimming, hurt];
        for st in Self::PRIORITY {
            if active[st.index()] {
                return Some(st);
            }
        }
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapeOrigin {
    Builtin,
    LocalFile,
}

#[derive(Clone, Debug)]
pub struct CapeDefinition {
    pub id: String,
    pub name: String,
    pub origin: CapeOrigin,
    pub accent_rgb: u32,
    pub has_elytra_texture: bool,
    pub main: CapePixels,
    pub glow: Option<DecodedImage>,
    pub states: [Option<CapePixels>; 5],
}

impl CapeDefinition {
    pub fn pixels_for_state(&self, state: Option<CapeState>) -> &CapePixels {
        if let Some(st) = state {
            if let Some(over) = &self.states[st.index()] {
                return over;
            }
        }
        &self.main
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_priority_orders_hurt_before_glide() {
        assert_eq!(
            CapeState::select(true, true, true, true, 4.0, 20.0),
            Some(CapeState::Hurt)
        );
        assert_eq!(
            CapeState::select(true, true, true, true, 20.0, 20.0),
            Some(CapeState::Glide)
        );
        assert_eq!(
            CapeState::select(true, true, false, false, 20.0, 20.0),
            Some(CapeState::Sneak)
        );
        assert_eq!(
            CapeState::select(false, false, false, false, 20.0, 20.0),
            None
        );
    }
}
