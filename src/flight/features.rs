#[cfg(feature = "serde")]
use ::serde::{Deserialize, Serialize};
#[cfg(feature = "postcard")]
use postcard::experimental::max_size::MaxSize;
#[cfg(feature = "sequential-storage")]
use sequential_storage::map::PostcardValue;

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "postcard", derive(MaxSize))]
pub struct FeatureFlags {
    flags: u32,
}

#[cfg(feature = "sequential-storage")]
impl PostcardValue<'_> for FeatureFlags {}

impl Default for FeatureFlags {
    fn default() -> Self {
        Self::new()
    }
}

#[allow(unused)]
impl FeatureFlags {
    pub const RX_PPM: u32 = 1 << 0;
    pub const INFLIGHT_ACC_CAL: u32 = 1 << 2;
    pub const RX_SERIAL: u32 = 1 << 3;
    pub const MOTOR_STOP: u32 = 1 << 4;
    pub const SERVO_TILT: u32 = 1 << 5;
    pub const SOFTSERIAL: u32 = 1 << 6;
    pub const GPS: u32 = 1 << 7;
    pub const OPTICAL_FLOW: u32 = 1 << 8;
    pub const RANGEFINDER: u32 = 1 << 9;
    pub const TELEMETRY: u32 = 1 << 10;
    pub const THREE_D: u32 = 1 << 12;
    pub const RX_PARALLEL_PWM: u32 = 1 << 13;
    pub const RX_MSP: u32 = 1 << 14;
    pub const RSSI_ADC: u32 = 1 << 15;
    pub const LED_STRIP: u32 = 1 << 16;
    pub const DASHBOARD: u32 = 1 << 17;
    pub const OSD: u32 = 1 << 18;
    pub const CHANNEL_FORWARDING: u32 = 1 << 20;
    pub const TRANSPONDER: u32 = 1 << 21;
    pub const AIRMODE: u32 = 1 << 22;
    pub const RX_SPI: u32 = 1 << 25;
    //pub const SOFT_SPI:u32 =1 << 26; (removed)
    pub const ESC_SENSOR: u32 = 1 << 27;
    pub const ANTI_GRAVITY: u32 = 1 << 28;
    //pub const DYNAMIC_FILTER:u32 =1 << 29; (removed)

    pub const fn new() -> Self {
        Self { flags: Self::RX_SERIAL | Self::AIRMODE | Self::ANTI_GRAVITY }
    }
    pub fn set(&mut self, feature: u32) {
        self.flags |= feature;
    }

    pub fn is_set(self, feature: u32) -> bool {
        self.flags & feature != 0
    }

    pub fn flags(self) -> u32 {
        self.flags
    }

    pub fn set_flags(&mut self, flags: u32) {
        self.flags = flags;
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
        is_full::<FeatureFlags>();

        #[cfg(feature = "serde")]
        is_serde::<FeatureFlags>();
        #[cfg(feature = "postcard")]
        is_postcard::<FeatureFlags>();
        #[cfg(feature = "sequential-storage")]
        is_storage::<FeatureFlags>();
    }
}
