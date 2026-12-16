#[cfg(feature = "serde")]
use ::serde::{Deserialize, Serialize};
#[cfg(feature = "postcard")]
use postcard::experimental::max_size::MaxSize;
#[cfg(feature = "sequential-storage")]
use sequential_storage::map::PostcardValue;

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "postcard", derive(MaxSize))]
pub struct PidProcessConfig {
    // Processing denominator for PID controller vs gyro sampling rate
    pub pid_process_denom: u8,
    // off, on - enables pid sum runaway disarm logic
    pub runaway_takeoff_prevention: u8,
    // delay in ms for "in-flight" conditions before deactivation (successful flight)
    pub runaway_takeoff_deactivate_delay_ms: u16,
    // minimum throttle percent required during deactivation phase
    pub runaway_takeoff_deactivate_throttle_percent: u8,
}

#[cfg(feature = "sequential-storage")]
impl PostcardValue<'_> for PidProcessConfig {}

impl PidProcessConfig {
    pub const fn new() -> Self {
        Self {
            pid_process_denom: 1,
            runaway_takeoff_prevention: 0,
            runaway_takeoff_deactivate_delay_ms: 0,
            runaway_takeoff_deactivate_throttle_percent: 0,
        }
    }
}

impl Default for PidProcessConfig {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn _is_normal<T: Sized + Send + Sync + Unpin>() {}
    fn is_full<T: Sized + Send + Sync + Unpin + Copy + Clone + Default + PartialEq>() {}
    #[cfg(feature = "serde")]
    fn is_serde<T: Serialize + for<'a> Deserialize<'a>>() {}
    #[cfg(feature = "postcard")]
    fn is_postcard<T: MaxSize>() {}
    #[cfg(feature = "sequential-storage")]
    fn is_storage<T: for<'a> PostcardValue<'a>>() {}

    #[test]
    fn normal_types() {
        is_full::<PidProcessConfig>();
        #[cfg(feature = "serde")]
        is_serde::<PidProcessConfig>();
        #[cfg(feature = "postcard")]
        is_postcard::<PidProcessConfig>();
        #[cfg(feature = "sequential-storage")]
        is_storage::<PidProcessConfig>();
    }
    #[test]
    fn test_new() {
        let _config = PidProcessConfig::new();
    }
}
