#![doc = include_str!("README.md")]

mod battery;
mod current_sensor;
mod voltage_sensor;

pub use current_sensor::{CurrentSensorAdcConfig, CurrentSensorVirtualConfig};
pub use voltage_sensor::VoltageSensorAdcConfig;

#[allow(unused)]
#[cfg(feature = "battery")]
pub use battery::{
    BatteryConfig, BatteryMessage, BatteryProfile, BatteryProfiles, CurrentMeterReading, VoltageMeterReading,
};
