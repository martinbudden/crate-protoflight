#![cfg(feature = "flash-lsa")]
#![allow(unused)]
use super::nvs_keys::NvsKey as Key;
use crate::{
    config::{GlobalConfig, RateProfile},
    non_volatile_storage::Nvs,
};
use flash_lsa::{LsaError, LsaReader, LsaWriter};

#[derive(Clone, Debug, PartialEq)]
pub enum ConfigError {
    NotImplemented(u16),
    Deserialize(postcard::Error),
    Lsa(LsaError),
}

impl From<postcard::Error> for ConfigError {
    fn from(err: postcard::Error) -> Self {
        Self::Deserialize(err)
    }
}

impl From<LsaError> for ConfigError {
    fn from(err: LsaError) -> Self {
        Self::Lsa(err)
    }
}

//generate_config_handlers!(crate::flight, Arming, Key::ARMING_CONFIG);
generate_config_saver!(crate::config, System, Key::SYSTEM_CONFIG);
generate_config_saver!(crate::config, Acc, Key::ACC_CONFIG);
generate_config_saver!(crate::config, Imu, Key::IMU_CONFIG);
generate_config_saver!(motor_mixers, Mixer, Key::MIXER_CONFIG);
generate_config_saver!(motor_mixers, Motor, Key::MOTOR_CONFIG);
generate_config_saver!(motor_mixers, MotorDevice, Key::MOTOR_DEVICE_CONFIG);
generate_config_saver!(motor_mixers, DynamicIdleController, Key::DYNAMIC_IDLE_CONTROLLER_CONFIG);
//generate_config_saver!(radio_controllers, Rates, Key::RATES);
#[cfg(feature = "autopilot")]
generate_config_saver!(crate::autopilot, Autopilot, Key::AUTOPILOT_CONFIG);
#[cfg(feature = "barometer")]
generate_config_saver!(crate::barometers, Barometer, Key::BAROMETER_CONFIG);
#[cfg(feature = "magnetometer")]
generate_config_saver!(crate::magnetometers, Magnetometer, Key::MAGNETOMETER_CONFIG);
#[cfg(feature = "rangefinder")]
generate_config_saver!(crate::rangefinder_sensors, Rangefinder, Key::RANGEFINDER_CONFIG);
#[cfg(feature = "battery")]
generate_config_saver!(crate::battery_sensors, Battery, Key::BATTERY_CONFIG);
#[cfg(feature = "blackbox")]
generate_config_saver!(blackbox_logger, Blackbox, Key::BLACKBOX_CONFIG);
#[cfg(feature = "osd")]
generate_config_saver!(crate::osd, Osd, Key::OSD_CONFIG);

use crate::flight::ArmingConfig;
impl Nvs {
    #[allow(unused)]
    #[allow(clippy::trivially_copy_pass_by_ref)]
    pub fn save_arming_config(
        config: &ArmingConfig,
        lsa_writer: &mut flash_lsa::LsaWriter<'_>,
    ) -> Result<(), ConfigError>
    where
        ArmingConfig: PartialEq,
    {
        if *config == ArmingConfig::default() {
            lsa_writer.delete_record(Key::ARMING_CONFIG);
        } else {
            let mut buffer = [0u8; core::mem::size_of::<ArmingConfig>() + 16];
            let serialized = postcard::to_slice(&config, &mut buffer)?;
            lsa_writer.write_record(Key::ARMING_CONFIG, serialized);
        }
        Ok(())
    }
}

use radio_controllers::RatesConfig;
impl Nvs {
    #[allow(unused)]
    pub fn save_rate_profile(
        profile: &RateProfile,
        profile_index: u16,
        lsa_writer: &mut flash_lsa::LsaWriter<'_>,
    ) -> Result<(), ConfigError> {
        let key = Key::RATE_PROFILE0 + profile_index;
        if *profile == RateProfile::default() {
            lsa_writer.delete_record(key);
        } else {
            let mut buffer = [0u8; core::mem::size_of::<RateProfile>() + 16];
            let serialized = postcard::to_slice(&profile, &mut buffer)?;
            lsa_writer.write_record(key, serialized);
        }
        Ok(())
    }
}

use crate::battery_sensors::BatteryProfile;
impl Nvs {
    #[allow(unused)]
    pub fn save_battery_profile(
        profile: &BatteryProfile,
        profile_index: u16,
        lsa_writer: &mut flash_lsa::LsaWriter<'_>,
    ) -> Result<(), ConfigError> {
        let key = Key::BATTERY_PROFILE0 + profile_index;
        if *profile == BatteryProfile::default() {
            lsa_writer.delete_record(key);
        } else {
            let mut buffer = [0u8; core::mem::size_of::<BatteryProfile>() + 16];
            let serialized = postcard::to_slice(&profile, &mut buffer)?;
            lsa_writer.write_record(key, serialized);
        }
        Ok(())
    }
}

impl Nvs {
    #[allow(unused)]
    /// Store all the configs to the flash log structured array.
    pub fn store_configs_to_lsa(config: &mut GlobalConfig, lsa_writer: &mut LsaWriter) -> Result<(), ConfigError> {
        Self::save_system_config(&config.system, lsa_writer)?;
        Self::save_acc_config(&config.acc, lsa_writer)?;
        Self::save_imu_config(&config.imu, lsa_writer)?;
        Self::save_arming_config(&config.arming, lsa_writer)?;
        //Self::save_rates_config(&config.rates, u16::from(config.system.active_rate_profile), lsa_writer)?;
        Self::save_battery_profile(&config.battery_profiles[0], 0, lsa_writer)?;
        Self::save_battery_profile(&config.battery_profiles[1], 1, lsa_writer)?;
        Self::save_battery_profile(&config.battery_profiles[2], 2, lsa_writer)?;

        Ok(())
    }

    /// Load all the configs from the flash log structured array.
    /// This is done by walking the array, reading each config record and setting the appropriate config using its key.
    /// This is much more efficient than looking up each config by its key.
    pub fn load_configs_from_lsa(config: &mut GlobalConfig, lsa_reader: &mut LsaReader) -> Result<(), ConfigError> {
        // First we need to read the system config record to get the profile indices.
        let mut system_config = SystemConfig::default();
        if let Ok(option) = lsa_reader.read_record(Key::SYSTEM_CONFIG)
            && let Some(record) = option
        {
            let result: Result<SystemConfig, postcard::Error> = postcard::from_bytes(record.value);
            if let Ok(config) = result {
                system_config = config;
            }
        }

        let Some((record, mut cursor)) = lsa_reader.read_first_record()? else {
            return Ok(());
        };
        Self::set_config_by_key(config, &system_config, record.key, record.value);
        while let Some((record, next_cursor)) = lsa_reader.read_next_record(cursor)? {
            Self::set_config_by_key(config, &system_config, record.key, record.value);
            cursor = next_cursor;
        }

        Ok(())
    }
}

#[cfg(test)]
mod test_traits {
    use super::*;

    fn is_full_no_copy_default<T: Sized + Send + Sync + Unpin + Clone + PartialEq>() {}

    #[test]
    fn normal_types() {
        is_full_no_copy_default::<ConfigError>();
    }
}
