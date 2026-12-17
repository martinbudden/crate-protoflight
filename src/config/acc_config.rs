use crate::config::FlightDynamicsTrims;

#[cfg(feature = "serde")]
use ::serde::{Deserialize, Serialize};
#[cfg(feature = "postcard")]
use postcard::experimental::max_size::MaxSize;
#[cfg(feature = "sequential-storage")]
use sequential_storage::map::PostcardValue;

/// Accelerometer configuration.<br><br>
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "postcard", derive(MaxSize))]
pub struct AccConfig {
    // cutoff frequency for attitude anti-aliasing filter
    lpf_hz: u16,
    // Which acc hardware to use on boards with more than one device
    hardware: u8,
    high_fsr: bool,
    flight_dynamics_trims: FlightDynamicsTrims,
    roll_pitch_trims: RollPitchTrims,
}

#[cfg(feature = "sequential-storage")]
impl PostcardValue<'_> for AccConfig {}

impl Default for AccConfig {
    fn default() -> Self {
        Self::new()
    }
}

impl AccConfig {
    /// Constructor.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            lpf_hz: 0,
            hardware: 0,
            high_fsr: false,
            flight_dynamics_trims: FlightDynamicsTrims::new(),
            roll_pitch_trims: RollPitchTrims::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "postcard", derive(MaxSize))]
pub struct RollPitchTrims {
    pub roll: u16,
    pub pitch: u16,
}

#[cfg(feature = "sequential-storage")]
impl PostcardValue<'_> for RollPitchTrims {}

impl Default for RollPitchTrims {
    fn default() -> Self {
        Self::new()
    }
}

impl RollPitchTrims {
    /// Constructor.
    #[must_use]
    pub const fn new() -> Self {
        Self { roll: 0, pitch: 0 }
    }
}

#[cfg(test)]
mod test_traits {
    use super::*;

    fn is_full<T: Sized + Send + Sync + Unpin + Copy + Clone + Default + PartialEq>() {}
    #[cfg(feature = "serde")]
    fn is_serde<T: Serialize + for<'a> Deserialize<'a>>() {}
    #[cfg(feature = "postcard")]
    fn is_postcard<T: MaxSize>() {}
    #[cfg(feature = "sequential-storage")]
    fn is_storage<T: for<'a> PostcardValue<'a>>() {}

    #[test]
    fn normal_types() {
        is_full::<AccConfig>();
        #[cfg(feature = "serde")]
        is_serde::<AccConfig>();
        #[cfg(feature = "postcard")]
        is_postcard::<AccConfig>();
        #[cfg(feature = "sequential-storage")]
        is_storage::<AccConfig>();
    }
}
