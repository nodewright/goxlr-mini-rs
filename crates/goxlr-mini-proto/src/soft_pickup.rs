//! Soft-pickup fader synchronization state machine (`G-P0-4`).
//!
//! Because GoXLR Mini faders are non-motorized pots, overwriting hardware
//! software gains immediately on boot or profile swap causes sudden level jumps
//! when a user next touches a slider. `SyncMode::SoftPickup` preserves the
//! software target without moving it until the physical slider physically
//! crosses or reaches `target +/- PICKUP_DEADBAND`.

use serde::{Deserialize, Serialize};

/// Symmetric deadband around software target (in `0..=255` raw pot units) for soft pickup.
pub const PICKUP_DEADBAND: u8 = 2;

/// Boot / profile synchronization mode for non-motorized faders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SyncMode {
    /// Preserve target until hardware pot crosses `target` (recommended default).
    #[default]
    SoftPickup,
    /// Immediately overwrite channel volume from software/profile target.
    ForceApply,
}

/// Human-readable status of a physical fader's soft-pickup state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PickupStatus {
    Latched,
    WaitingMoveUp { hardware: u8, target: u8 },
    WaitingMoveDown { hardware: u8, target: u8 },
}

/// Deterministic soft-pickup state machine for a single physical slider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaderPickupState {
    pub target: u8,
    pub last_hardware: Option<u8>,
    pub latched: bool,
}

impl FaderPickupState {
    #[must_use]
    pub const fn new(initial_target: u8, latched: bool) -> Self {
        Self {
            target: initial_target,
            last_hardware: None,
            latched,
        }
    }

    /// Updates software target on boot or profile load (`SyncMode::SoftPickup` or `ForceApply`).
    pub const fn apply_software_target(&mut self, new_target: u8, mode: SyncMode) {
        self.target = new_target;
        match mode {
            SyncMode::ForceApply => {
                self.latched = true;
            }
            SyncMode::SoftPickup => {
                if let Some(hw) = self.last_hardware {
                    self.latched = hw.abs_diff(new_target) <= PICKUP_DEADBAND;
                } else {
                    self.latched = false;
                }
            }
        }
    }

    /// Feeds a newly polled hardware slider value (`0..=255`).
    ///
    /// Returns `Some(volume)` ONLY when the fader is latched and the hardware
    /// position should update the channel volume; returns `None` while waiting
    /// for pickup crossing.
    pub fn on_hardware_sample(&mut self, hw: u8) -> Option<u8> {
        let prev = self.last_hardware;
        self.last_hardware = Some(hw);

        if self.latched {
            if prev == Some(hw) {
                return None;
            }
            self.target = hw;
            return Some(hw);
        }

        let within_deadband = hw.abs_diff(self.target) <= PICKUP_DEADBAND;
        let crossed = match prev {
            Some(p) => {
                (p < self.target && hw >= self.target) || (p > self.target && hw <= self.target)
            }
            None => false,
        };

        if within_deadband || crossed {
            self.latched = true;
            self.target = hw;
            Some(hw)
        } else {
            None
        }
    }

    #[must_use]
    pub const fn status(&self) -> PickupStatus {
        if self.latched {
            return PickupStatus::Latched;
        }
        match self.last_hardware {
            Some(hw) if hw < self.target => PickupStatus::WaitingMoveUp {
                hardware: hw,
                target: self.target,
            },
            Some(hw) => PickupStatus::WaitingMoveDown {
                hardware: hw,
                target: self.target,
            },
            None => PickupStatus::WaitingMoveUp {
                hardware: 0,
                target: self.target,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_target_until_pot_crosses_deadband() {
        let mut fader = FaderPickupState::new(200, false);
        assert_eq!(fader.on_hardware_sample(40), None);
        assert!(!fader.latched);
        assert_eq!(fader.on_hardware_sample(120), None);
        assert!(!fader.latched);
        assert_eq!(
            fader.status(),
            PickupStatus::WaitingMoveUp {
                hardware: 120,
                target: 200
            }
        );

        // Moves past target -> latches cleanly!
        assert_eq!(fader.on_hardware_sample(205), Some(205));
        assert!(fader.latched);
        assert_eq!(fader.status(), PickupStatus::Latched);
        assert_eq!(fader.on_hardware_sample(180), Some(180));
    }
}
