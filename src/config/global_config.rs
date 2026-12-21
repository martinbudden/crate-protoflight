use embassy_sync::{
    blocking_mutex::raw::CriticalSectionRawMutex,
    mutex::Mutex,
    pubsub::{PubSubChannel, Publisher, Subscriber},
};

use imu_sensors::ImuDeviceConfig;
use motor_mixers::{DynamicIdleControllerConfig, MixerConfig, MotorConfig, MotorDeviceConfig};
use radio_controllers::{RatesConfig, RcModes};

use crate::{
    autopilot::{AutopilotConfig, PositionHoldConfig},
    battery_sensors::{CurrentSensorAdcConfig, CurrentSensorVirtualConfig, VoltageSensorAdcConfig},
    config::{
        AccConfig, FailsafeConfig, ImuConfig, PidProcessConfig, RateProfiles, RcControlsConfig, RxConfig,
        SchemaVersion, SensorFlags, SystemConfig,
    },
    flight::{
        AntiGravityConfig, ArmingConfig, CrashFlipConfig, CrashRecoveryConfig, DMaxConfig, FeatureFlags,
        FlightControllerFiltersConfig, GyroConfig, ImuFilterBankConfig, ItermRelaxConfig, PidConfig, TpaConfig,
        YawSpinRecoveryConfig,
    },
    tasks::TaskInitError,
};

#[cfg(feature = "barometer")]
use crate::barometers::BarometerConfig;

#[cfg(feature = "battery")]
use crate::battery_sensors::{BatteryConfig, BatteryProfiles};

#[cfg(feature = "blackbox")]
use blackbox_logger::BlackboxConfig;

#[cfg(feature = "gps")]
use crate::gps::{GpsConfig, GpsRescueConfig};

#[cfg(feature = "magnetometer")]
use crate::magnetometers::MagnetometerConfig;

#[cfg(feature = "optical_flow")]
use crate::optical_flow_sensors::OpticalFlowConfig;

#[cfg(feature = "osd")]
use crate::osd::{OsdConfig, OsdElementsConfig, OsdStatsConfig, PilotConfig};

#[cfg(feature = "rangefinder")]
use crate::rangefinder_sensors::RangefinderConfig;

#[cfg(feature = "rpm_filters")]
use motor_mixers::RpmNotchFilterBankConfig;

#[cfg(feature = "vtx")]
use crate::vtx::VtxConfig;

/// The global configuration is a global static protected by a mutex, since it is used by several tasks.
/// A `CriticalSectionRawMutex` is used since we need to be safe across multiple executors and interrupts.
pub static GLOBAL_CONFIG: Mutex<CriticalSectionRawMutex, GlobalConfig> = Mutex::new(GlobalConfig::new());

const MAX_CONFIG_SUBSCRIBER_COUNT: usize = 8;
const CONFIG_PUBLISHER_COUNT: usize = 2;
const CONFIG_CAPACITY: usize = 8;

/// `PubSubChannel` for handling `GlobalConfig` updates.
static CONFIG_PUB_SUB_CHANNEL: PubSubChannel<
    CriticalSectionRawMutex,
    ConfigItem,
    CONFIG_CAPACITY,
    MAX_CONFIG_SUBSCRIBER_COUNT,
    CONFIG_PUBLISHER_COUNT,
> = PubSubChannel::new();

pub type ConfigPublisher = Publisher<
    'static,
    CriticalSectionRawMutex,
    ConfigItem,
    CONFIG_CAPACITY,
    MAX_CONFIG_SUBSCRIBER_COUNT,
    CONFIG_PUBLISHER_COUNT,
>;

#[allow(unused)]
pub fn config_publisher() -> Result<ConfigPublisher, TaskInitError> {
    CONFIG_PUB_SUB_CHANNEL.publisher().map_err(|_| TaskInitError::ConfigPublisherFailed)
}

pub type ConfigSubscriber = Subscriber<
    'static,
    CriticalSectionRawMutex,
    ConfigItem,
    CONFIG_CAPACITY,
    MAX_CONFIG_SUBSCRIBER_COUNT,
    CONFIG_PUBLISHER_COUNT,
>;

pub fn config_subscriber() -> Result<ConfigSubscriber, TaskInitError> {
    CONFIG_PUB_SUB_CHANNEL.subscriber().map_err(|_| TaskInitError::ConfigSubscriberFailed)
}

/// The only subscriber is the `gyro_pid_task`.
const FAST_CONFIG_SUBSCRIBER_COUNT: usize = 1;
const FAST_CONFIG_PUBLISHER_COUNT: usize = 2;
const FAST_CONFIG_CAPACITY: usize = 4;

/// High speed `PubSubChannel` for handling `GlobalConfig` updates in the  `gyro_pid` task.
static FAST_CONFIG_PUB_SUB_CHANNEL: PubSubChannel<
    CriticalSectionRawMutex,
    FastConfigItem,
    FAST_CONFIG_CAPACITY,
    FAST_CONFIG_SUBSCRIBER_COUNT,
    FAST_CONFIG_PUBLISHER_COUNT,
> = PubSubChannel::new();

pub type FastConfigPublisher = Publisher<
    'static,
    CriticalSectionRawMutex,
    FastConfigItem,
    FAST_CONFIG_CAPACITY,
    FAST_CONFIG_SUBSCRIBER_COUNT,
    FAST_CONFIG_PUBLISHER_COUNT,
>;

#[allow(unused)]
pub fn fast_config_publisher() -> Result<FastConfigPublisher, TaskInitError> {
    FAST_CONFIG_PUB_SUB_CHANNEL.publisher().map_err(|_| TaskInitError::FastConfigPublisherFailed)
}

pub type FastConfigSubscriber = Subscriber<
    'static,
    CriticalSectionRawMutex,
    FastConfigItem,
    FAST_CONFIG_CAPACITY,
    FAST_CONFIG_SUBSCRIBER_COUNT,
    FAST_CONFIG_PUBLISHER_COUNT,
>;

pub fn fast_config_subscriber() -> Result<FastConfigSubscriber, TaskInitError> {
    FAST_CONFIG_PUB_SUB_CHANNEL.subscriber().map_err(|_| TaskInitError::FastConfigSubscriberFailed)
}

/// Macro to generate the `GlobalConfig` struct.<br>
/// Creates a new function that calls the new function of all the member configs.<br>
/// Also generates data-carrying enums for the `config` and `gyro_pid` `PubSubChannel`s.<br>
/// All member configs must define a const `new` function.<br>
macro_rules! define_configs {
    (
        general: [ $( $(#[$g_meta:meta])* ($g_enum:ident, $g_field:ident, $g_type:ty)),* $(,)?],
        // profiles are included in `struct GlobalConfig` but not `enum ConfigItem`
        profile: [ $( $(#[$p_meta:meta])* ($p_enum:ident, $p_field:ident, $p_type:ty)),* $(,)?],
        // items are included in `enum ConfigItem` but not `struct GlobalConfig`
        item: [ $( $(#[$i_meta:meta])* ($i_enum:ident, $i_field:ident, $i_type:ty)),* $(,)?],
        // fast are included in `struct GlobalConfig` and `enum FastConfigItem`
        fast: [ $( $(#[$f_meta:meta])* ($f_enum:ident, $f_field:ident, $f_type:ty)),* $(,)?],
    ) => {
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct GlobalConfig {
            $(
                $(#[$g_meta])*
                pub $g_field: $g_type,
            )*
            $(
                $(#[$p_meta])*
                pub $p_field: $p_type,
            )*
            $(
                $(#[$f_meta])*
                pub $f_field: $f_type,
            )*
        }

        impl GlobalConfig {
            pub const fn new() -> Self {
                Self {
                    $(
                        $(#[$g_meta])*
                        $g_field: <$g_type>::new(),
                    )*
                    $(
                        $(#[$p_meta])*
                        $p_field: <$p_type>::new(),
                    )*
                    $(
                        $(#[$f_meta])*
                        $f_field: <$f_type>::new(),
                    )*
                 }
            }
        }

        impl Default for GlobalConfig {
            fn default() -> Self {
                Self::new()
            }
        }

        #[allow(unused)]
        #[derive(Clone, Copy, Debug, PartialEq)]
        #[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
        pub enum ConfigItem {
            $(
                $(#[$g_meta])*
                $g_enum($g_type)
            ),*,
            $(
                $(#[$i_meta])*
                $i_enum($i_type)
            ),*,
        }

        #[allow(unused)]
        #[derive(Clone, Copy, Debug, PartialEq)]
        #[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
        pub enum FastConfigItem {
            $(
                $(#[$f_meta])*
                $f_enum($f_type)
            ),*
        }
    };
}

define_configs!(
    // (enum, field, struct)
    general: [
        (System, system, SystemConfig),
        (Schema, schema_version, SchemaVersion),
        (Failsafe, failsafe, FailsafeConfig),
        (FlightControlFilters, flight_control_filters, FlightControllerFiltersConfig),
        (ImuFilters, imu_filter_bank, ImuFilterBankConfig),
        (Gyro, gyro, GyroConfig),
        (PidProcess, pid_process, PidProcessConfig),
        (Mixer, mixer, MixerConfig),
        (Motor, motor, MotorConfig),
        (MotorDevice, motor_device, MotorDeviceConfig),
        (DynamicIdleController, dynamic_idle_controller, DynamicIdleControllerConfig),
        (Tpa, tpa, TpaConfig),
        (YawSpinRecovery, yaw_spin_recovery, YawSpinRecoveryConfig),
        (CrashFlip, crash_flip, CrashFlipConfig),
        (CrashRecovery, crash_recovery, CrashRecoveryConfig),
        (AntiGravity, anti_gravity, AntiGravityConfig),
        (DMax, dmax, DMaxConfig),
        (ItermRelax, iterm_relax, ItermRelaxConfig),
        (Rx, rx, RxConfig),
        (RcModes, rc_modes, RcModes),
        (RcControls, rc_controls, RcControlsConfig),
        (Arming, arming, ArmingConfig),
        (Features, features, FeatureFlags),
        (Acc, acc, AccConfig),
        (Imu, imu, ImuConfig),
        (ImuDevice, imu_device, ImuDeviceConfig),
        (Sensors, sensors, SensorFlags),
        (CurrentSensorAdc, current_sensor_adc, CurrentSensorAdcConfig),
        (CurrentSensorVirtual, current_sensor_virtual, CurrentSensorVirtualConfig),
        (VoltageSensorAdc, voltage_sensor_adc, VoltageSensorAdcConfig),

        (Autopilot, autopilot, AutopilotConfig),
        (PositionHold, position_hold, PositionHoldConfig),

        #[cfg(feature = "barometer")]
        (Barometer, barometer, BarometerConfig),

        #[cfg(feature = "battery")]
        (Battery, battery, BatteryConfig),

        #[cfg(feature = "blackbox")]
        (Blackbox, blackbox, BlackboxConfig),

        #[cfg(feature = "gps")]
        (Gps, gps, GpsConfig),
        #[cfg(feature = "gps")]
        (GpsRescue, gps_rescue, GpsRescueConfig),

        #[cfg(feature = "magnetometer")]
        (Magnetometer, magnetometer, MagnetometerConfig),

        #[cfg(feature = "osd")]
        (Osd, osd, OsdConfig),
        #[cfg(feature = "osd")]
        (OsdElements, osd_elements, OsdElementsConfig),
        #[cfg(feature = "osd")]
        (OsdStats, osd_stats, OsdStatsConfig),
        #[cfg(feature = "osd")]
        (Pilot, pilot, PilotConfig),

        #[cfg(feature = "optical_flow")]
        (OpticalFlow, optical_flow, OpticalFlowConfig),

        #[cfg(feature = "rangefinder")]
        (Rangefinder, rangefinder, RangefinderConfig),

        #[cfg(feature = "rpm_filters")]
        (RpmNotchFilterBank, rpm_notch_filter_bank, RpmNotchFilterBankConfig),

        #[cfg(feature = "vtx")]
        (Vtx, vtx, VtxConfig),
    ],
    profile: [
        (RateProfiles, rate_profiles, RateProfiles), // for saving to config
        #[cfg(feature = "battery")]
        (BatteryProfile, battery_profiles, BatteryProfiles),
    ],
    item: [
        (Rates, rates, RatesConfig), // for messaging
    ],
    // GyroPid configs are defined separately so they can have their own PubSub channel.
    fast: [
        (RollRate, pid_roll_rate, PidConfig),
        (PitchRate, pid_pitch_rate, PidConfig),
        (YawRate, pid_yaw_rate, PidConfig),
        (RollAngle, pid_roll_angle, PidConfig),
        (PitchAngle, pid_pitch_angle, PidConfig),
    ],
);

#[cfg(test)]
mod tests {
    use super::*;

    fn _is_normal<T: Sized + Send + Sync + Unpin>() {}
    fn is_full<T: Sized + Send + Sync + Unpin + Copy + Clone + Default + PartialEq>() {}
    fn is_full_no_default<T: Sized + Send + Sync + Unpin + Copy + Clone + PartialEq>() {}

    #[test]
    fn normal_types() {
        is_full::<GlobalConfig>();
        is_full_no_default::<ConfigItem>();
        is_full_no_default::<FastConfigItem>();
    }
    #[test]
    fn global_config_new() {
        let config = GlobalConfig::new();
        assert_eq!(config.system, SystemConfig::new());
    }
}
