#[cfg(feature = "serde")]
use ::serde::{Deserialize, Serialize};
#[cfg(feature = "postcard")]
use postcard::experimental::max_size::MaxSize;
#[cfg(feature = "sequential-storage")]
use sequential_storage::map::PostcardValue;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "postcard", derive(MaxSize))]
pub struct VoltageSensorAdcConfig {
    /// adjust this to match battery voltage to reported value.
    pub scale: u8,
    /// resistor divider R2 (default NAZE 10K).
    pub divider: u8,
    /// Multiplier for scale (eg 2.5:1 ratio with multiplier of 4 can use '100' instead of '25' in ratio) to get better precision.
    pub multiplier: u8,
}

#[cfg(feature = "sequential-storage")]
impl PostcardValue<'_> for VoltageSensorAdcConfig {}

impl Default for VoltageSensorAdcConfig {
    fn default() -> Self {
        Self::new()
    }
}

impl VoltageSensorAdcConfig {
    pub const fn new() -> Self {
        Self { scale: 110, divider: 10, multiplier: 1 }
    }
}

impl VoltageSensorAdcConfig {
    #[allow(unused)]
    pub fn reading_to_voltage(self, reading: u16, voltage_reference_mv: u16) -> i32 {
        const ADC_12_BIT: i32 = 0xFFF;
        // calculate battery voltage based on ADC reading
        // result is voltage in 0.01V steps.
        let reading = i32::from(reading);
        let scale = i32::from(self.scale);
        let voltage_reference_mv = i32::from(voltage_reference_mv);
        let divider = i32::from(self.divider);
        let multiplier = i32::from(self.multiplier);

        ((reading * scale * voltage_reference_mv / 10 + (ADC_12_BIT * 5)) / (ADC_12_BIT * divider)) / multiplier
    }
}

#[allow(unused)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "postcard", derive(MaxSize))]
pub enum VoltageSensorType {
    #[default]
    Vbat,
    Adc12V,
    Adc9V,
    Adc5V,
}

#[cfg(feature = "sequential-storage")]
impl PostcardValue<'_> for VoltageSensorType {}

impl_try_from_u8!(VoltageSensorType);

#[allow(unused)]
impl VoltageSensorType {
    /// Forgiving conversion from u8 to `VoltageSensorType`, converts invalid values to default.
    #[must_use]
    pub fn from_u8(value: u8) -> Self {
        match value {
            0 => Self::Vbat,
            1 => Self::Adc12V,
            2 => Self::Adc9V,
            3 => Self::Adc5V,
            _ => Self::default(),
        }
    }
}

#[cfg(test)]
mod test_traits {
    use super::*;

    fn is_full<T: Sized + Send + Sync + Unpin + Copy + Clone + Default + PartialEq>() {}
    fn is_full_eq<T: Sized + Send + Sync + Unpin + Copy + Clone + Default + Eq + PartialEq>() {}
    #[cfg(feature = "serde")]
    fn is_serde<T: Serialize + for<'a> Deserialize<'a>>() {}
    #[cfg(feature = "postcard")]
    fn is_postcard<T: MaxSize>() {}
    #[cfg(feature = "sequential-storage")]
    fn is_storage<T: for<'a> PostcardValue<'a>>() {}

    #[test]
    fn normal_types() {
        is_full::<VoltageSensorAdcConfig>();
        is_full_eq::<VoltageSensorType>();
    }
    #[cfg(feature = "serde")]
    #[test]
    fn serde_types() {
        is_serde::<VoltageSensorAdcConfig>();
        is_serde::<VoltageSensorType>();
    }
    #[cfg(feature = "postcard")]
    #[test]
    fn postcard_types() {
        is_postcard::<VoltageSensorAdcConfig>();
        is_postcard::<VoltageSensorType>();
    }
    #[cfg(feature = "sequential-storage")]
    #[test]
    fn storage_types() {
        is_storage::<VoltageSensorAdcConfig>();
        is_storage::<VoltageSensorType>();
    }
}
