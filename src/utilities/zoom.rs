//! Smooth exponential log-space Zoom utility (`ZoomMixin`, `ZoomScrollMixin`, `ZoomTurnMixin`, `aw.java`).

use crate::config::ZoomConfig;
use mod_api::Zoom;

#[derive(Clone, Debug)]
pub struct ZoomState {
    pub holding_key: bool,
    pub toggled: bool,
    pub target_factor: f32,
    pub current_factor: f32,
    last_ms: u64,
}

impl Default for ZoomState {
    fn default() -> Self {
        Self {
            holding_key: false,
            toggled: false,
            target_factor: 4.0,
            current_factor: 1.0,
            last_ms: 0,
        }
    }
}

impl ZoomState {
    pub fn is_active(&self) -> bool {
        self.holding_key || self.toggled
    }

    pub fn set_holding(&mut self, held: bool, cfg: &ZoomConfig) {
        if held && !self.holding_key {
            self.target_factor = cfg.default_factor.clamp(1.5, 50.0);
        }
        self.holding_key = held;
        if !self.is_active() {
            self.target_factor = 1.0;
        }
    }

    pub fn toggle(&mut self, cfg: &ZoomConfig) {
        self.toggled = !self.toggled;
        if self.toggled {
            self.target_factor = cfg.default_factor.clamp(1.5, 50.0);
        } else if !self.holding_key {
            self.target_factor = 1.0;
        }
    }

    pub fn on_scroll(&mut self, scroll_y: f64, cfg: &ZoomConfig) -> bool {
        if !cfg.enabled || !cfg.scroll_adjust || !self.is_active() {
            return false;
        }
        let mult = 1.25f32.powf(scroll_y as f32);
        self.target_factor = (self.target_factor * mult).clamp(1.5, 50.0);
        true
    }

    /// Update log-space exponential smoothing `exp(-dt * 14.0)` and return active `Zoom` if `factor > 1.001`.
    pub fn sample_zoom(&mut self, now_ms: u64, cfg: &ZoomConfig, photo_zoom_override: Option<f32>) -> Option<Zoom> {
        let dt = if self.last_ms == 0 || now_ms <= self.last_ms {
            0.016f32
        } else {
            ((now_ms - self.last_ms) as f32 * 0.001).clamp(0.001, 0.1)
        };
        self.last_ms = now_ms;

        if let Some(pz) = photo_zoom_override {
            let p = pz.clamp(1.0, 4.0);
            if p > 1.01 {
                return Some(Zoom {
                    factor: p,
                    smooth: cfg.smooth,
                    turn: 1.0 / p,
                });
            }
        }

        if !cfg.enabled {
            self.current_factor = 1.0;
            return None;
        }

        let desired = if self.is_active() {
            self.target_factor.clamp(1.5, 50.0)
        } else {
            1.0
        };

        if cfg.smooth {
            let alpha = 1.0 - (-dt * 14.0).exp();
            let cur_ln = self.current_factor.max(1.0).ln();
            let tgt_ln = desired.max(1.0).ln();
            self.current_factor = (cur_ln + (tgt_ln - cur_ln) * alpha).exp();
        } else {
            self.current_factor = desired;
        }

        if self.current_factor <= 1.005 {
            self.current_factor = 1.0;
            None
        } else {
            Some(Zoom {
                factor: self.current_factor,
                smooth: false,
                turn: if cfg.reduce_sensitivity {
                    1.0 / self.current_factor
                } else {
                    1.0
                },
            })
        }
    }

    pub fn turn_scale(&self, cfg: &ZoomConfig) -> f64 {
        if cfg.enabled && cfg.reduce_sensitivity && self.current_factor > 1.01 {
            1.0 / f64::from(self.current_factor)
        } else {
            1.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_scroll_and_turn_scale() {
        let cfg = ZoomConfig::default();
        let mut st = ZoomState::default();
        st.set_holding(true, &cfg);
        assert!(st.on_scroll(1.0, &cfg));
        assert!((st.target_factor - 5.0).abs() < 0.01);
        for t in 1..=60 {
            let _ = st.sample_zoom(t * 16, &cfg, None);
        }
        assert!(st.current_factor > 4.9);
        assert!(st.turn_scale(&cfg) < 0.25);
    }
}
