#![cfg(feature = "flash-lsa")]
#![allow(unused)]
use super::nvs_keys::NvsKey as Key;
use crate::{config::GlobalConfig, config::SystemConfig, non_volatile_storage::Nvs};
use flash_lsa::{LsaError, LsaReader, LsaWriter};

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
    #[doc = r" Generate the `save` function."]
    #[allow(unused)]
    #[allow(clippy::trivially_copy_pass_by_ref)]
    pub fn save_rates_config(
        config: &RatesConfig,
        profile: u16,
        lsa_writer: &mut flash_lsa::LsaWriter<'_>,
    ) -> Result<(), ConfigError>
    where
        RatesConfig: PartialEq,
    {
        let key = Key::RATES0 + profile;
        if *config == RatesConfig::default() {
            lsa_writer.delete_record(key);
        } else {
            let mut buffer = [0u8; core::mem::size_of::<RatesConfig>() + 16];
            let serialized = postcard::to_slice(&config, &mut buffer)?;
            lsa_writer.write_record(key, serialized);
        }
        Ok(())
    }
}
impl Nvs {
    #[allow(unused)]
    /// Store all the configs to the flash log structured array.
    pub fn store_configs_to_lsa(config: &mut GlobalConfig, lsa_writer: &mut LsaWriter) -> Result<(), ConfigError> {
        Self::save_imu_config(&config.imu, lsa_writer)?;
        Self::save_arming_config(&config.arming, lsa_writer)?;
        Self::save_rates_config(&config.rates, u16::from(config.system.active_rate_profile), lsa_writer)?;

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
        Self::set_config_by_key(&system_config, config, record.key, record.value)?;
        while let Some((record, next_cursor)) = lsa_reader.read_next_record(cursor)? {
            Self::set_config_by_key(&system_config, config, record.key, record.value)?;
            cursor = next_cursor;
        }

        Ok(())
    }

    pub fn set_config_by_key(
        system_config: &SystemConfig,
        config: &mut GlobalConfig,
        key: u16,
        data: &[u8],
    ) -> Result<(), ConfigError> {
        match key {
            Key::SCHEMA => {
                config.schema_version = postcard::from_bytes(data)?;
            }
            Key::ARMING_CONFIG => {
                config.arming = postcard::from_bytes(data)?;
            }
            Key::RATES0..Key::RATES3 => {
                if key - Key::RATES0 == u16::from(system_config.active_rate_profile) {
                    config.rates = postcard::from_bytes(data)?;
                }
            }
            Key::IMU_CONFIG => {
                config.imu = postcard::from_bytes(data)?;
            }
            Key::IMU_FILTERS_CONFIG => {
                config.imu_filter_bank = postcard::from_bytes(data)?;
            }
            Key::RPM_FILTERS_CONFIG => {
                config.rpm_notch_filter_bank = postcard::from_bytes(data)?;
            }
            Key::FAILSAFE_CONFIG => {
                config.failsafe = postcard::from_bytes(data)?;
            }
            Key::RX_CONFIG => {
                config.rx = postcard::from_bytes(data)?;
            }
            #[cfg(feature = "autopilot")]
            Key::AUTOPILOT_CONFIG => {
                config.autopilot = postcard::from_bytes(data)?;
            }
            Key::MOTOR_CONFIG => {
                config.motor = postcard::from_bytes(data)?;
            }
            Key::MIXER_CONFIG => {
                config.mixer = postcard::from_bytes(data)?;
            }
            Key::MOTOR_DEVICE_CONFIG => {
                config.motor_device = postcard::from_bytes(data)?;
            }
            Key::VTX_CONFIG => {
                config.vtx = postcard::from_bytes(data)?;
            }
            Key::GPS_CONFIG => {
                config.gps = postcard::from_bytes(data)?;
            }
            Key::FEATURES_CONFIG => {
                config.features = postcard::from_bytes(data)?;
            }
            #[cfg(feature = "blackbox")]
            Key::BLACKBOX_CONFIG => {
                config.blackbox = postcard::from_bytes(data)?;
            }
            #[cfg(feature = "battery")]
            Key::BATTERY_CONFIG => {
                config.battery = postcard::from_bytes(data)?;
            }
            #[cfg(feature = "barometer")]
            Key::BAROMETER_CONFIG => {
                config.barometer = postcard::from_bytes(data)?;
            }
            #[cfg(feature = "magnetometer")]
            Key::MAGNETOMETER_CONFIG => {
                config.magnetometer = postcard::from_bytes(data)?;
            }
            #[cfg(feature = "rangefinder")]
            Key::RANGEFINDER_CONFIG => {
                config.rangefinder = postcard::from_bytes(data)?;
            }
            Key::PILOT_CONFIG => {
                config.pilot = postcard::from_bytes(data)?;
            }
            #[cfg(feature = "osd")]
            Key::OSD_ELEMENTS_CONFIG => {
                config.osd_elements = postcard::from_bytes(data)?;
            }
            #[cfg(feature = "osd")]
            Key::OSD_STATS_CONFIG => {
                config.osd_stats = postcard::from_bytes(data)?;
            }
            _ => return Err(ConfigError::NotImplemented(key)),
        }

        Ok(())
    }
}
