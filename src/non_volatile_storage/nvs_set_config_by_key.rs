use super::nvs_keys::NvsKey as Key;
use crate::{config::GlobalConfig, non_volatile_storage::Nvs};

#[derive(Clone, Debug, PartialEq)]
pub enum ConfigError {
    NotImplemented(u16),
    Deserialize(postcard::Error),
}

impl From<postcard::Error> for ConfigError {
    fn from(err: postcard::Error) -> Self {
        Self::Deserialize(err)
    }
}

impl Nvs {
    #[allow(unused)]
    #[allow(clippy::too_many_lines)]
    pub fn set_config_by_key(config: &mut GlobalConfig, key: u16, data: &[u8]) {
        let result = (|| -> Result<(), ConfigError> {
            match key {
                Key::SCHEMA => {
                    config.schema_version = postcard::from_bytes(data)?;
                }
                Key::SYSTEM_CONFIG => {
                    config.system = postcard::from_bytes(data)?;
                }
                Key::ARMING_CONFIG => {
                    config.arming = postcard::from_bytes(data)?;
                }
                Key::RATE_PROFILE0..=Key::RATE_PROFILE3 => {
                    config.rate_profiles[usize::from(key - Key::RATE_PROFILE0)].rates = postcard::from_bytes(data)?;
                }
                Key::BATTERY_PROFILE0..=Key::BATTERY_PROFILE2 => {
                    config.battery_profiles[usize::from(key - Key::BATTERY_PROFILE0)] = postcard::from_bytes(data)?;
                }
                Key::ANTI_GRAVITY_CONFIG0..=Key::ANTI_GRAVITY_CONFIG3 => {
                    config.pid_profiles[usize::from(key - Key::ANTI_GRAVITY_CONFIG0)].anti_gravity =
                        postcard::from_bytes(data)?;
                }
                Key::TPA_CONFIG0..=Key::TPA_CONFIG3 => {
                    config.pid_profiles[usize::from(key - Key::TPA_CONFIG0)].tpa = postcard::from_bytes(data)?;
                }
                Key::ACC_CONFIG => {
                    config.acc = postcard::from_bytes(data)?;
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
        })();

        if let Err(err) = result {
            log::error!("Failed to set config for key {key}: {err:?}");
        }
    }
}
