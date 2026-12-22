#![doc = include_str!("README.md")]

mod acc_config;
mod failsafe;
mod flight_dynamics_trims;
mod global_config;
mod imu_config;
mod pid_process_config;
mod pid_profiles;
mod rate_profiles;
mod rc_controls_config;
mod rx_config;
mod schema;
mod sensor_flags;
mod system_config;

#[allow(unused)] // used by MSP
pub use global_config::{config_publisher, fast_config_publisher};

#[allow(unused)]
pub use acc_config::{AccConfig, RollPitchTrims};
#[allow(unused)]
pub use failsafe::{FailsafeConfig, FailsafeProcedure, FailsafeSwitchMode};
pub use flight_dynamics_trims::FlightDynamicsTrims;
pub use global_config::{ConfigItem, ConfigPublisher, ConfigSubscriber, config_subscriber};
pub use global_config::{FastConfigItem, FastConfigPublisher, FastConfigSubscriber, fast_config_subscriber};
#[allow(unused)]
pub use global_config::{GLOBAL_CONFIG, GlobalConfig};
pub use imu_config::ImuConfig;
pub use pid_process_config::PidProcessConfig;
#[allow(unused)]
pub use pid_profiles::{PidProfile, PidProfiles};
#[allow(unused)]
pub use rate_profiles::{RateProfile, RateProfiles};
pub use rc_controls_config::RcControlsConfig;
pub use rx_config::RxConfig;
pub use schema::SchemaVersion;
pub use sensor_flags::SensorFlags;
pub use system_config::SystemConfig;
