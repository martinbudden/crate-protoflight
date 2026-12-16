#[allow(unused)]
use crate::barometer_sensors::{};
use crate::barometer_sensors::{
    BarometerBmp280, BarometerDevice, BarometerDps310, BarometerI2cError, BarometerMock, SharedI2cBus,
};

use embassy_time::{Duration, Instant};

#[cfg(feature = "serde")]
use ::serde::{Deserialize, Serialize};
#[cfg(feature = "postcard")]
use postcard::experimental::max_size::MaxSize;
#[cfg(feature = "sequential-storage")]
use sequential_storage::map::PostcardValue;

#[allow(missing_docs)]
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "postcard", derive(MaxSize))]
pub enum BarometerType {
    #[default]
    Default = 0,
    NoBarometer = 1,
    Bmp085 = 2,
    Ms5611 = 3,
    Bmp280 = 4,
    Lps = 5,
    Qmp6988 = 6,
    Bmp388 = 7,
    Dsp310 = 8,
    Smpb02b = 9,
    Lps22Df = 10,
    Bmp580 = 11,
    Bmp581 = 12,
    Mock = 13,
}

#[cfg(feature = "sequential-storage")]
impl PostcardValue<'_> for BarometerType {}

#[allow(unused)]
impl BarometerType {
    /// Forgiving conversion from u8 to `BarometerType`, converts invalid values to default.
    #[must_use]
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::NoBarometer,
            2 => Self::Bmp085,
            3 => Self::Ms5611,
            4 => Self::Bmp280,
            5 => Self::Lps,
            6 => Self::Qmp6988,
            7 => Self::Bmp388,
            8 => Self::Dsp310,
            9 => Self::Smpb02b,
            10 => Self::Lps22Df,
            11 => Self::Bmp580,
            12 => Self::Bmp581,
            13 => Self::Mock,
            _ => Self::default(),
        }
    }
}

pub enum Barometer {
    Mock(BarometerMock),
    Bmp280(BarometerBmp280),
    Dps310(BarometerDps310),
}

impl Barometer {
    #[allow(unused)]
    #[must_use]
    pub const fn new(barometer_type: BarometerType, i2c_bus: &'static SharedI2cBus) -> Option<Barometer> {
        match barometer_type {
            BarometerType::Mock => Some(Self::Mock(BarometerMock::new())),
            BarometerType::Bmp280 => Some(Self::Bmp280(BarometerBmp280::new(i2c_bus))),
            BarometerType::Dsp310 => Some(Self::Dps310(BarometerDps310::new(i2c_bus))),
            _ => None,
        }
    }
}

impl BarometerDevice for Barometer {
    async fn init(&mut self) -> Result<Duration, BarometerI2cError> {
        match self {
            Self::Mock(barometer) => barometer.init().await,
            Self::Bmp280(barometer) => barometer.init().await,
            Self::Dps310(barometer) => barometer.init().await,
        }
    }
    async fn make_reading(&mut self) -> Result<(Instant, f32, f32), BarometerI2cError> {
        match self {
            Self::Mock(barometer) => barometer.make_reading().await,
            Self::Bmp280(barometer) => barometer.make_reading().await,
            Self::Dps310(barometer) => barometer.make_reading().await,
        }
    }
}

#[cfg(test)]
mod test_traits {
    use super::*;

    fn is_full_eq<T: Sized + Send + Sync + Unpin + Copy + Clone + Default + Eq + PartialEq>() {}
    #[cfg(feature = "serde")]
    fn is_serde<T: Serialize + for<'a> Deserialize<'a>>() {}
    #[cfg(feature = "postcard")]
    fn is_postcard<T: MaxSize>() {}
    #[cfg(feature = "sequential-storage")]
    fn is_storage<T: for<'a> PostcardValue<'a>>() {}

    #[test]
    fn normal_types() {
        is_full_eq::<BarometerType>();
        #[cfg(feature = "serde")]
        is_serde::<BarometerType>();
        #[cfg(feature = "postcard")]
        is_postcard::<BarometerType>();
        #[cfg(feature = "sequential-storage")]
        is_storage::<BarometerType>();
    }
}
