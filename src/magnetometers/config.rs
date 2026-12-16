use super::MagnetometerType;

#[cfg(feature = "serde")]
use ::serde::{Deserialize, Serialize};
use imu_sensors::AxisOrder;
#[cfg(feature = "postcard")]
use postcard::experimental::max_size::MaxSize;
#[cfg(feature = "sequential-storage")]
use sequential_storage::map::PostcardValue;

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "postcard", derive(MaxSize))]
pub struct FlightDynamicsTrims {
    pub roll: u16,
    pub pitch: u16,
    pub yaw: u16,
    pub calibration_completed: u16,
}
#[cfg(feature = "sequential-storage")]
impl PostcardValue<'_> for FlightDynamicsTrims {}

#[allow(unused)]
impl FlightDynamicsTrims {
    pub const fn new() -> Self {
        Self { roll: 0, pitch: 0, yaw: 0, calibration_completed: 0 }
    }
}

impl Default for FlightDynamicsTrims {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "postcard", derive(MaxSize))]
pub struct MagnetometerConfig {
    pub axis_order: AxisOrder,
    pub hardware: MagnetometerType,
    pub i2c_address: u8,
    pub zero: FlightDynamicsTrims,
}

#[cfg(feature = "sequential-storage")]
impl PostcardValue<'_> for MagnetometerConfig {}

impl Default for MagnetometerConfig {
    fn default() -> Self {
        Self::new()
    }
}

impl MagnetometerConfig {
    #[allow(unused)]
    pub const fn new() -> Self {
        Self {
            axis_order: AxisOrder::XPOS_YPOS_ZPOS,
            hardware: MagnetometerType::NoMagnetometer,
            i2c_address: 0,
            zero: FlightDynamicsTrims::new(),
        }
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
        is_full::<MagnetometerConfig>();
        #[cfg(feature = "serde")]
        is_serde::<MagnetometerConfig>();
        #[cfg(feature = "postcard")]
        is_postcard::<MagnetometerConfig>();
        #[cfg(feature = "sequential-storage")]
        is_storage::<MagnetometerConfig>();
    }
}
