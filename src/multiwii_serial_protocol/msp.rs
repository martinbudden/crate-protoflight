use radio_controllers::{ModeActivationConditions, Rates, RcMode, RcModeDescriptor, RcModeLogic, RxChannel};
use stream_buf::{StreamBufReader, StreamBufWriter};
use vqm::{Quaternion, Vector3};

#[cfg(feature = "serde")]
use ::serde::{Deserialize, Serialize};
#[cfg(feature = "postcard")]
use postcard::experimental::max_size::MaxSize;
#[cfg(feature = "sequential-storage")]
use sequential_storage::map::PostcardValue;

use crate::config::{
    ConfigItem, ConfigPublisher, FailsafeProcedure, FailsafeSwitchMode, FastConfigItem, FastConfigPublisher,
    GLOBAL_CONFIG,
};

#[cfg(feature = "barometer")]
use crate::barometers::BarometerType;

#[cfg(feature = "gps")]
use crate::gps::GpsSolutionAbridged;

#[cfg(feature = "optical_flow")]
use crate::optical_flow_sensors::OpticalFlowType;

#[cfg(feature = "rangefinder")]
use crate::rangefinder_sensors::RangefinderType;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum MspResult {
    Ack = 1,
    Error = -1,
    #[default]
    NoReply = 0,
    /// Don't know how to process command, so try next handler.
    CmdUnknown = -2,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MspSensorData {
    #[cfg(feature = "barometer")]
    pub barometer_altitude_cm: u32,
    #[cfg(feature = "battery")]
    pub battery_voltage_x100: u16,
    #[cfg(feature = "rangefinder")]
    pub rangefinder_altitude_cm: u32,
    pub attitude: Vector3<i16>,
    // an unexpected use of generic - I didn't expect it might be used this way when I wrote the quaternion code!.
    pub attitude_quaternion: Quaternion<u16>,
    pub acc: Vector3<i16>,
    pub gyro: Vector3<i16>,
    pub mag: Vector3<i16>,
    #[cfg(feature = "gps")]
    pub gps_solution: GpsSolutionAbridged,
}

impl MspSensorData {
    pub const fn new() -> Self {
        Self {
            #[cfg(feature = "barometer")]
            barometer_altitude_cm: 0,
            #[cfg(feature = "battery")]
            battery_voltage_x100: 0,
            #[cfg(feature = "rangefinder")]
            rangefinder_altitude_cm: 0,
            attitude: Vector3::<i16>::new(0, 0, 0),
            attitude_quaternion: Quaternion::<u16>::new(0, 0, 0, 0),
            acc: Vector3::<i16>::new(0, 0, 0),
            gyro: Vector3::<i16>::new(0, 0, 0),
            mag: Vector3::<i16>::new(0, 0, 0),
            #[cfg(feature = "gps")]
            gps_solution: GpsSolutionAbridged::new(),
        }
    }
}
/// MSP configurator. Reads and writes data in Betaflight MSP-compatible format.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "postcard", derive(MaxSize))]
pub struct Msp {
    pub version: u8,
}

#[cfg(feature = "sequential-storage")]
impl PostcardValue<'_> for Msp {}

impl Default for Msp {
    fn default() -> Self {
        Self::new()
    }
}

impl Msp {
    pub const fn new() -> Self {
        Self { version: 0 }
    }
}

#[cfg(feature = "serde")]
impl Msp {
    async fn write_to_nvs() -> MspResult {
        if crate::non_volatile_storage::Nvs::store_global_configs().await.is_ok() {
            MspResult::Ack
        } else {
            MspResult::Error
        }
    }
}

#[allow(unused)]
impl Msp {
    const PID_CONTROLLER_BETAFLIGHT: u8 = 1;

    /// Write the configuration data to the MSP stream.
    pub async fn process_write_command(
        cmd_msp: u16,
        dst: &mut StreamBufWriter<'_>,
        sensor_data: &MspSensorData,
    ) -> MspResult {
        match cmd_msp {
            Msp::API_VERSION => {
                dst.write_u8(Msp::PROTOCOL_VERSION.to_le_bytes()[0]);
                dst.write_u8(Msp::API_VERSION_MAJOR.to_le_bytes()[0]);
                dst.write_u8(Msp::API_VERSION_MINOR.to_le_bytes()[0]);
                MspResult::Ack
            }
            Msp::MODE_RANGES => Self::mode_ranges(dst).await,
            Msp::MODE_RANGES_EXTRA => Self::mode_ranges_extra(dst).await,
            Msp::FEATURE_CONFIG => Self::feature_config(dst).await,
            Msp::MIXER_CONFIG => Self::mixer_config(dst).await,
            Msp::RX_CONFIG => Self::rx_config(dst).await,
            Msp::RSSI_CONFIG => Self::rssi_config(dst).await,
            Msp::PID_CONTROLLER => {
                dst.write_u8(Self::PID_CONTROLLER_BETAFLIGHT);
                MspResult::Ack
            }
            #[cfg(feature = "rangefinder")]
            Msp::SONAR_ALTITUDE => {
                dst.write_u32(sensor_data.rangefinder_altitude_cm);
                MspResult::Ack
            }
            Msp::ARMING_CONFIG => Self::arming_config(dst).await,
            Msp::FAILSAFE_CONFIG => Self::failsafe_config(dst).await,
            #[cfg(feature = "blackbox")]
            Msp::DATAFLASH_SUMMARY => Self::dataflash_summary(dst).await,
            #[cfg(feature = "blackbox")]
            Msp::DATAFLASH_READ => Self::dataflash_read(dst).await,
            #[cfg(feature = "blackbox")]
            Msp::DATAFLASH_ERASE => Self::dataflash_erase().await,
            #[cfg(feature = "blackbox")]
            Msp::BLACKBOX_CONFIG => Self::blackbox_config(dst).await,
            Msp::ADVANCED_CONFIG => Self::advanced_config(dst).await,
            Msp::FILTER_CONFIG => Self::filter_config(dst).await,
            Msp::PID_ADVANCED => Self::pid_advanced(dst).await,
            Msp::SENSOR_CONFIG => Self::sensor_config(dst).await,
            Msp::STATUS => Self::status(dst).await,
            Msp::RAW_IMU => Self::raw_imu(dst, sensor_data),
            Msp::RC => Self::rc(dst).await,
            #[cfg(feature = "barometer")]
            Msp::ALTITUDE => {
                dst.write_u32(sensor_data.barometer_altitude_cm);
                dst.write_u16(0);
                MspResult::Ack
            }
            Msp::ATTITUDE => {
                dst.write_u16(sensor_data.attitude.x.cast_unsigned());
                dst.write_u16(sensor_data.attitude.y.cast_unsigned());
                dst.write_u16(sensor_data.attitude.z.cast_unsigned());
                MspResult::Ack
            }
            Msp::ANALOG => {
                // TODO: Msp:ANALOG
                dst.write_u8(0); // legacy battery voltage
                dst.write_u16(0); // mAh drawn from battery
                dst.write_u16(0); // RSSI
                dst.write_u16(0); // current in 0.01 A steps, range is -320A to 320A
                dst.write_u16(0); // battery voltage
                MspResult::Ack
            }
            Msp::ATTITUDE_QUATERNION => {
                dst.write_u16(sensor_data.attitude_quaternion.w);
                dst.write_u16(sensor_data.attitude_quaternion.x);
                dst.write_u16(sensor_data.attitude_quaternion.y);
                dst.write_u16(sensor_data.attitude_quaternion.z);
                MspResult::Ack
            }
            Msp::RC_TUNING => Self::rc_tuning(dst).await,
            Msp::PID => Self::pid(dst).await,

            #[cfg(feature = "magnetometer")]
            Msp::COMPASS_CONFIG => Self::compass_config(dst).await,

            #[cfg(feature = "battery")]
            Msp::BATTERY_CONFIG => Self::battery_config(dst).await,

            #[cfg(feature = "gps")]
            Msp::GPS_RESCUE => Self::gps_rescue(dst).await,

            #[cfg(feature = "gps")]
            Msp::RAW_GPS => Self::raw_gps(dst, sensor_data),

            #[cfg(feature = "gps")]
            Msp::GPS_CONFIG => Self::gps_config(dst).await,

            Msp::MOTOR_CONFIG => Self::motor_config(dst).await,
            Msp::RC_DEADBAND => Self::rc_controls_config(dst).await,

            Msp::MOTOR_TELEMETRY | Msp::COMPASS_CONFIG | Msp::ACC_TRIM | Msp::MSP2_MOTOR_OUTPUT_REORDERING => {
                MspResult::CmdUnknown
            }

            _ => {
                // we do not know how to handle the (valid) message, indicate an error MSP `$M!`.
                MspResult::Error
            }
        }
    }

    /// Read in configuration from MSP stream.
    /// If the configuration has changed then publish it to either the `config_publisher` or the `fast_config_publisher`
    /// depending on the configuration settings.
    /// Not that the is a check to see if the configuration has changed before it is published,
    /// Than makes each `set_config` function less efficient, but it means the higher priority tasks
    /// don't need to waste there time processing unnecessary messages.
    pub async fn process_read_command(
        cmd_msp: u16,
        src: &mut StreamBufReader<'_>,
        config_publisher: &ConfigPublisher,
        fast_config_publisher: &FastConfigPublisher,
    ) -> MspResult {
        match cmd_msp {
            #[cfg(feature = "battery")]
            Msp::SET_BATTERY_CONFIG => Self::set_battery_config(src, config_publisher).await,
            Msp::SET_MODE_RANGE => Self::set_mode_range(src, config_publisher).await,
            Msp::SET_FEATURE_CONFIG => Self::set_feature_config(src, config_publisher).await,
            Msp::SET_MIXER_CONFIG => Self::set_mixer_config(src, config_publisher).await,
            Msp::SET_RX_CONFIG => Self::set_rx_config(src, config_publisher).await,
            Msp::SET_RSSI_CONFIG => Self::set_rssi_config(src, config_publisher).await,
            Msp::SET_ARMING_CONFIG => Self::set_arming_config(src, config_publisher).await,
            Msp::SET_FAILSAFE_CONFIG => Self::set_failsafe_config(src, config_publisher).await,
            #[cfg(feature = "blackbox")]
            Msp::SET_BLACKBOX_CONFIG => Self::set_blackbox_config(src, config_publisher).await,
            Msp::SET_ADVANCED_CONFIG => Self::set_advanced_config(src, config_publisher).await,
            Msp::SET_FILTER_CONFIG => Self::set_filter_config(src, config_publisher).await,
            Msp::SET_PID_ADVANCED => Self::set_pid_advanced(src, config_publisher).await,
            Msp::SET_SENSOR_CONFIG => Self::set_sensor_config(src, config_publisher).await,
            Msp::SET_PID => Self::set_pid(src, fast_config_publisher).await,
            Msp::SET_RC_TUNING => Self::set_rc_tuning(src, config_publisher).await,
            Msp::SELECT_SETTING => Self::select_setting(src),
            Msp::SET_HEADING => Self::set_heading(src),
            Msp::SET_MOTOR_CONFIG => Self::set_motor_config(src, config_publisher).await,
            Msp::SET_RC_DEADBAND => Self::set_rc_controls_config(src, config_publisher).await,
            #[cfg(feature = "gps")]
            Msp::SET_GPS_CONFIG => Self::set_gps_config(src, config_publisher).await,
            #[cfg(feature = "magnetometer")]
            Msp::SET_COMPASS_CONFIG => Self::set_compass_config(src, config_publisher).await,
            #[cfg(feature = "gps")]
            Msp::SET_GPS_RESCUE => Self::set_gps_rescue(src, config_publisher).await,
            #[cfg(feature = "serde")]
            Msp::EEPROM_WRITE => Self::write_to_nvs().await,

            _ => {
                // we do not know how to handle the (valid) message, indicate an error MSP `$M!`.
                MspResult::CmdUnknown
            }
        }
    }
}

impl Msp {
    async fn feature_config(dst: &mut StreamBufWriter<'_>) -> MspResult {
        let feature = {
            let global_config = GLOBAL_CONFIG.lock().await;
            global_config.features
        };
        dst.write_u32(feature.flags());
        MspResult::Ack
    }
    async fn set_feature_config(src: &mut StreamBufReader<'_>, publisher: &ConfigPublisher) -> MspResult {
        // Check if enough data is present before locking anything
        if src.bytes_remaining() < 4 {
            return MspResult::Error;
        }
        let mut global_config = GLOBAL_CONFIG.lock().await;
        let mut features = global_config.features;

        features.set_flags(src.read_u32());
        if features != global_config.features {
            global_config.features = features;
            publisher.publish(ConfigItem::Features(features)).await;
        }
        MspResult::Ack
    }

    async fn mode_ranges(dst: &mut StreamBufWriter<'_>) -> MspResult {
        let rc_modes = {
            let global_config = GLOBAL_CONFIG.lock().await;
            global_config.rc_modes
        };
        for mac in rc_modes.macs.into_iter().flatten() {
            let Some(rc_mode) = RcModeDescriptor::find_rc_mode_by_id(mac.mode_id) else {
                return MspResult::CmdUnknown;
            };
            dst.write_u8(rc_mode.permanent_id);
            dst.write_u8(mac.channel as u8);
            dst.write_u8(mac.range.start);
            dst.write_u8(mac.range.end);
        }
        MspResult::Ack
    }
    async fn mode_ranges_extra(dst: &mut StreamBufWriter<'_>) -> MspResult {
        let rc_modes = {
            let global_config = GLOBAL_CONFIG.lock().await;
            global_config.rc_modes
        };
        for mac in rc_modes.macs.into_iter().flatten() {
            let Some(rc_mode) = RcModeDescriptor::find_rc_mode_by_id(mac.mode_id) else {
                return MspResult::CmdUnknown;
            };
            let Some(linked_mode) = RcModeDescriptor::find_rc_mode_by_id(mac.mode_id) else {
                return MspResult::CmdUnknown;
            };
            dst.write_u8(rc_mode.permanent_id);
            dst.write_u8(mac.mode_logic as u8);
            dst.write_u8(linked_mode.permanent_id);
        }
        MspResult::Ack
    }
    async fn set_mode_range(src: &mut StreamBufReader<'_>, publisher: &ConfigPublisher) -> MspResult {
        if src.bytes_remaining() < 1 {
            return MspResult::Error;
        }
        let mut global_config = GLOBAL_CONFIG.lock().await;
        let mut rc_modes = global_config.rc_modes;

        let mac_index = usize::from(src.read_u8());
        if mac_index >= ModeActivationConditions::COUNT {
            return MspResult::Error;
        }
        let rc_mode_id = src.read_u8();
        let rc_mode = RcMode::from_u8(rc_mode_id);
        let Some(rc_mode) = RcModeDescriptor::find_rc_mode_by_id(rc_mode) else { return MspResult::CmdUnknown };

        let mac = rc_modes.mac(mac_index);
        if let Some(mut mac) = mac {
            mac.mode_id = rc_mode.id;
            mac.channel = RxChannel::from_u8(src.read_u8());
            mac.range.start = src.read_u8();
            mac.range.end = src.read_u8();

            if src.bytes_remaining() >= 2 {
                mac.mode_logic = RcModeLogic::from_u8(src.read_u8());
                let linked_to_index = src.read_u8();
                let link = RcModeDescriptor::find_rc_mode_by_permanent_id(linked_to_index);
                if let Some(rc_mode) = link {
                    mac.linked_to = rc_mode.id as u8;
                }
            }

            rc_modes.set_mac(mac_index, mac);
            rc_modes.analyze_macs();
        }

        if rc_modes != global_config.rc_modes {
            global_config.rc_modes = rc_modes;
            publisher.publish(ConfigItem::RcModes(rc_modes)).await;
        }
        MspResult::Ack
    }

    async fn mixer_config(dst: &mut StreamBufWriter<'_>) -> MspResult {
        let config = {
            let global_config = GLOBAL_CONFIG.lock().await;
            global_config.mixer
        };
        dst.write_u8(config.mixer_type as u8);
        dst.write_u8(config.yaw_motors_reversed);
        MspResult::Ack
    }
    async fn set_mixer_config(src: &mut StreamBufReader<'_>, publisher: &ConfigPublisher) -> MspResult {
        if src.bytes_remaining() < 1 {
            return MspResult::Error;
        }
        let mut global_config = GLOBAL_CONFIG.lock().await;
        let mut config = global_config.mixer;

        config.set_mixer_type(src.read_u8());
        if src.bytes_remaining() > 0 {
            config.yaw_motors_reversed = src.read_u8();
        }

        if config != global_config.mixer {
            global_config.mixer = config;
            publisher.publish(ConfigItem::Mixer(config)).await;
        }
        MspResult::Ack
    }

    fn select_setting(_src: &mut StreamBufReader<'_>) -> MspResult {
        /*const RATE_PROFILE_MASK:u8 = 1 << 7;
        const BATTERY_PROFILE_MASK:u8 = 1 << 6;
        let mut value = src.read_u8();
        if value & BATTERY_PROFILE_MASK != 0 {
            value = (value & !BATTERY_PROFILE_MASK).clamp(0, BatteryProfiles::MAX);
            change_battery_profile(value);
        } else if value & RATE_PROFILE_MASK == 0 {
            if not armed ) {
                value = value.clamp(0, 4);
                change_pid_profile(value);
            }
        } else {
            value = (value & !RATE_PROFILE_MASK).clamp(0, 3);
            change_rate_profile(value);
        }*/
        MspResult::Ack
    }

    async fn motor_config(dst: &mut StreamBufWriter<'_>) -> MspResult {
        let config = {
            let global_config = GLOBAL_CONFIG.lock().await;
            global_config.motor
        };
        dst.write_u16(0); // min_throttle deprecated in 4.6
        dst.write_u16(config.max_throttle);
        dst.write_u16(config.min_command);
        dst.write_u8(config.motor_pole_count);
        dst.write_u8(0); // use_dshot_telemetry
        MspResult::Ack
    }
    async fn set_motor_config(src: &mut StreamBufReader<'_>, publisher: &ConfigPublisher) -> MspResult {
        if src.bytes_remaining() < 6 {
            return MspResult::Error;
        }
        let mut global_config = GLOBAL_CONFIG.lock().await;
        let mut config = global_config.motor;

        _ = src.read_u16(); // min_throttle deprecated in 4.6
        config.max_throttle = src.read_u16();
        config.min_command = src.read_u16();

        // version 1.42
        if src.bytes_remaining() > 2 {
            config.motor_pole_count = src.read_u8();
            _ = src.read_u8(); // TODO: use_dshot_telemetry
        }

        if config != global_config.motor {
            global_config.motor = config;
            publisher.publish(ConfigItem::Motor(config)).await;
        }
        MspResult::Ack
    }
}

#[cfg(feature = "magnetometer")]
impl Msp {
    async fn compass_config(dst: &mut StreamBufWriter<'_>) -> MspResult {
        let config = {
            let global_config = GLOBAL_CONFIG.lock().await;
            global_config.imu
        };
        dst.write_u16(config.mag_declination_degrees_x10.cast_unsigned());
        MspResult::Ack
    }
    async fn set_compass_config(src: &mut StreamBufReader<'_>, publisher: &ConfigPublisher) -> MspResult {
        let mut global_config = GLOBAL_CONFIG.lock().await;
        let mut config = global_config.imu;

        config.mag_declination_degrees_x10 = src.read_u16().cast_signed();

        if config != global_config.imu {
            global_config.imu = config;
            publisher.publish(ConfigItem::Imu(config)).await;
        }
        MspResult::Ack
    }
}

impl Msp {
    async fn rc_controls_config(dst: &mut StreamBufWriter<'_>) -> MspResult {
        let (rc_controls, position_hold) = {
            let global_config = GLOBAL_CONFIG.lock().await;
            (global_config.rc_controls, global_config.position_hold)
        };
        dst.write_u8(rc_controls.deadband);
        dst.write_u8(rc_controls.yaw_deadband);
        dst.write_u8(position_hold.deadband);
        dst.write_u16(50); // TODO: deadband3d throttle from flight3D config
        MspResult::Ack
    }
    async fn set_rc_controls_config(src: &mut StreamBufReader<'_>, publisher: &ConfigPublisher) -> MspResult {
        if src.bytes_remaining() < 2 {
            return MspResult::Error;
        }
        let mut global_config = GLOBAL_CONFIG.lock().await;
        let mut rc_controls = global_config.rc_controls;
        let mut position_hold = global_config.position_hold;

        rc_controls.deadband = src.read_u8();
        rc_controls.yaw_deadband = src.read_u8();

        if src.bytes_remaining() > 1 {
            position_hold.deadband = src.read_u8();
        }
        if src.bytes_remaining() > 1 {
            _ = src.read_u8();
        }

        if rc_controls != global_config.rc_controls {
            global_config.rc_controls = rc_controls;
            publisher.publish(ConfigItem::RcControls(rc_controls)).await;
        }
        if position_hold != global_config.position_hold {
            global_config.position_hold = position_hold;
            publisher.publish(ConfigItem::PositionHold(position_hold)).await;
        }
        MspResult::Ack
    }

    async fn rssi_config(dst: &mut StreamBufWriter<'_>) -> MspResult {
        let rx = {
            let global_config = GLOBAL_CONFIG.lock().await;
            global_config.rx
        };
        dst.write_u8(rx.rssi_channel);
        MspResult::Ack
    }
    async fn set_rssi_config(src: &mut StreamBufReader<'_>, publisher: &ConfigPublisher) -> MspResult {
        // Check if enough data is even present before locking anything
        if src.bytes_remaining() < 1 {
            return MspResult::Error;
        }
        let mut global_config = GLOBAL_CONFIG.lock().await;
        let mut rx = global_config.rx;

        rx.rssi_channel = src.read_u8();
        if rx != global_config.rx {
            global_config.rx = rx;
            publisher.publish(ConfigItem::Rx(rx)).await;
        }
        MspResult::Ack
    }

    async fn arming_config(dst: &mut StreamBufWriter<'_>) -> MspResult {
        let (arming_config, imu_config) = {
            let global_config = GLOBAL_CONFIG.lock().await;
            (global_config.arming, global_config.imu)
        };
        dst.write_u8(arming_config.auto_disarm_delay);
        dst.write_u8(0); // was disarm_kill_switch
        dst.write_u8(imu_config.small_angle);
        dst.write_u8(arming_config.gyro_calibrate_on_first_arm);
        MspResult::Ack
    }
    async fn set_arming_config(src: &mut StreamBufReader<'_>, publisher: &ConfigPublisher) -> MspResult {
        // Check if enough data is even present before locking anything
        if src.bytes_remaining() < 1 {
            return MspResult::Error;
        }
        let mut global_config = GLOBAL_CONFIG.lock().await;
        let mut arming_config = global_config.arming;
        let mut imu_config = global_config.imu;

        arming_config.auto_disarm_delay = src.read_u8();
        _ = src.read_u8(); // disarm_kill_switch has been removed
        if src.bytes_remaining() < 1 {
            imu_config.small_angle = src.read_u8();
        }
        if src.bytes_remaining() < 1 {
            arming_config.gyro_calibrate_on_first_arm = src.read_u8();
        }
        if global_config.arming != arming_config {
            global_config.arming = arming_config;
            publisher.publish(ConfigItem::Arming(arming_config)).await;
        }
        if imu_config != global_config.imu {
            global_config.imu = imu_config;
            publisher.publish(ConfigItem::Imu(imu_config)).await;
        }
        MspResult::Ack
    }

    async fn rx_config(dst: &mut StreamBufWriter<'_>) -> MspResult {
        let rx = {
            let global_config = GLOBAL_CONFIG.lock().await;
            global_config.rx
        };
        dst.write_u8(rx.serial_rx_provider as u8);
        dst.write_u16(rx.max_check);
        dst.write_u16(rx.mid_rc);
        dst.write_u16(rx.min_check);
        dst.write_u8(rx.spektrum_sat_bind);
        dst.write_u16(rx.rx_min_us);
        dst.write_u16(rx.rx_max_us);
        dst.write_u8(0); // not required in API 1.44, was rx.rcInterpolation
        dst.write_u8(0); // not required in API 1.44, was rx.rcInterpolationInterval
        dst.write_u16(u16::from(rx.air_mode_activate_threshold) * 10 + 1000);
        dst.write_u8(0);
        dst.write_u32(0);
        dst.write_u8(0);
        dst.write_u8(rx.fpv_cam_angle_degrees);
        dst.write_u8(0); // not required in API 1.44, was rx.rcSmoothingChannels
        dst.write_u8(0);
        dst.write_u8(0);
        dst.write_u8(0);
        dst.write_u8(0);
        dst.write_u8(0);
        dst.write_u8(0);
        MspResult::Ack
    }
    async fn set_rx_config(src: &mut StreamBufReader<'_>, publisher: &ConfigPublisher) -> MspResult {
        // Check if enough data is even present before locking anything.
        if src.bytes_remaining() < 8 {
            return MspResult::Error;
        }
        let mut global_config = GLOBAL_CONFIG.lock().await;
        let mut rx = global_config.rx;

        rx.serial_rx_provider = radio_controllers::RadioType::from_u8(src.read_u8());
        rx.max_check = src.read_u16();
        rx.mid_rc = src.read_u16();
        rx.min_check = src.read_u16();
        rx.spektrum_sat_bind = src.read_u8();
        if src.bytes_remaining() >= 4 {
            rx.rx_min_us = src.read_u16();
            rx.rx_max_us = src.read_u16();
        }
        #[allow(clippy::cast_possible_truncation)]
        if src.bytes_remaining() >= 4 {
            _ = src.read_u8(); // not required in API 1.44, was rx.rcInterpolation
            _ = src.read_u8(); // not required in API 1.44, was rx.rcInterpolationInterval
            rx.air_mode_activate_threshold = ((src.read_u16() - 1000) / 10) as u8;
        }
        if src.bytes_remaining() >= 6 {
            // skip RX_SPI values
            _ = src.read_u8();
            _ = src.read_u32();
            _ = src.read_u8();
        }
        if src.bytes_remaining() >= 1 {
            rx.fpv_cam_angle_degrees = src.read_u8();
        }

        if rx != global_config.rx {
            global_config.rx = rx;
            publisher.publish(ConfigItem::Rx(rx)).await;
        }
        MspResult::Ack
    }

    async fn failsafe_config(dst: &mut StreamBufWriter<'_>) -> MspResult {
        let config = {
            let global_config = GLOBAL_CONFIG.lock().await;
            global_config.failsafe
        };
        dst.write_u8(config.delay_deciseconds);
        dst.write_u8(config.landing_time_seconds);
        dst.write_u16(config.throttle_pwm);
        dst.write_u8(config.switch_mode as u8);
        dst.write_u16(config.throttle_low_delay_deciseconds);
        dst.write_u8(config.procedure as u8);
        MspResult::Ack
    }
    async fn set_failsafe_config(src: &mut StreamBufReader<'_>, publisher: &ConfigPublisher) -> MspResult {
        // Check if enough data is even present before locking anything
        if src.bytes_remaining() < 8 {
            return MspResult::Error;
        }
        let mut global_config = GLOBAL_CONFIG.lock().await;
        let mut config = global_config.failsafe;

        config.delay_deciseconds = src.read_u8();
        config.landing_time_seconds = src.read_u8();
        config.throttle_pwm = src.read_u16();
        config.switch_mode = FailsafeSwitchMode::from_u8(src.read_u8());
        config.throttle_low_delay_deciseconds = src.read_u16();
        config.procedure = FailsafeProcedure::from_u8(src.read_u8());

        if config != global_config.failsafe {
            global_config.failsafe = config;
            publisher.publish(ConfigItem::Failsafe(config)).await;
        }
        MspResult::Ack
    }
}

#[cfg(feature = "blackbox")]
impl Msp {
    async fn dataflash_read(_dst: &mut StreamBufWriter<'_>) -> MspResult {
        let blackbox_device = {
            let global_config = GLOBAL_CONFIG.lock().await;
            global_config.blackbox.device
        };
        _ = blackbox_device;
        MspResult::Error
    }
    async fn dataflash_summary(_dst: &mut StreamBufWriter<'_>) -> MspResult {
        let blackbox_device = {
            let global_config = GLOBAL_CONFIG.lock().await;
            global_config.blackbox.device
        };
        _ = blackbox_device;
        MspResult::Error
    }
    async fn dataflash_erase() -> MspResult {
        let blackbox_device = {
            let global_config = GLOBAL_CONFIG.lock().await;
            global_config.blackbox.device
        };
        _ = blackbox_device;
        MspResult::Error
    }
    async fn blackbox_config(dst: &mut StreamBufWriter<'_>) -> MspResult {
        let config = {
            let global_config = GLOBAL_CONFIG.lock().await;
            global_config.blackbox
        };
        dst.write_u8(1); //Blackbox supported
        dst.write_u8(config.device as u8);
        dst.write_u8(1); // Rate numerator, not used anymore
        dst.write_u8(8); // TODO: blackbox p_interval
        dst.write_u16(64); // TODO: blackbox i_interval / p_interval
        dst.write_u8(config.sample_rate);
        // Added in MSP API 1.45
        dst.write_u32(config.fields_disabled_mask);
        MspResult::Ack
    }
    async fn set_blackbox_config(src: &mut StreamBufReader<'_>, publisher: &ConfigPublisher) -> MspResult {
        // Check if enough data is even present before locking anything
        if src.bytes_remaining() < 8 {
            return MspResult::Error;
        }
        let mut global_config = GLOBAL_CONFIG.lock().await;
        let mut config = global_config.blackbox;

        // Don't allow config to be updated while Blackbox is logging
        //if blackboxMayEditConfig() {
        config.device = blackbox_logger::BlackboxDevice::from_u8(src.read_u8());
        let rate_numerator = u16::from(src.read_u8());
        let rate_denominator = u16::from(src.read_u8());
        let p_ratio = if src.bytes_remaining() >= 2 {
            // p_ratio specified, so use it directly
            src.read_u16()
        } else {
            // p_ratio not specified in MSP, so calculate it from old rateNum and rateDenom
            let blackbox_i_interval = 256; // TODO: blackbox i_interval
            blackbox_i_interval * rate_numerator / rate_denominator
        };

        if src.bytes_remaining() >= 1 {
            // sample_rate specified, so use it directly
            config.sample_rate = src.read_u8().max(1);
        } else {
            // sample_rate not specified in MSP, so calculate it from old p_ratio
            _ = p_ratio;
            config.sample_rate = blackbox_logger::BlackboxConfig::default().sample_rate; // TODO calculate blackbox sample rate from p_ratio.
        }

        // Added in MSP API 1.45
        if src.bytes_remaining() >= 4 {
            config.fields_disabled_mask = src.read_u32();
        }

        if config != global_config.blackbox {
            global_config.blackbox = config;
            publisher.publish(ConfigItem::Blackbox(config)).await;
        }
        MspResult::Ack
    }
}

impl Msp {
    async fn advanced_config(dst: &mut StreamBufWriter<'_>) -> MspResult {
        let (gyro, motor, motor_device, pid_process) = {
            let global_config = GLOBAL_CONFIG.lock().await;
            (global_config.gyro, global_config.motor, global_config.motor_device, global_config.pid_process)
        };
        dst.write_u8(1); // was gyro_sync_denom - removed in API 1.43
        dst.write_u8(pid_process.pid_process_denom);
        dst.write_u8(motor_device.use_continuous_update);
        dst.write_u8(motor_device.motor_protocol as u8);
        dst.write_u16(motor_device.motor_pwm_rate);
        dst.write_u16(motor.motor_idle);
        dst.write_u8(0); // Deprecated: gyro_use_32kHz
        dst.write_u8(motor_device.motor_inversion);
        dst.write_u8(0); // Deprecated: gyro_to_use
        dst.write_u8(gyro.gyro_high_fsr);
        dst.write_u8(gyro.gyro_movement_calibration_threshold);
        dst.write_u16(gyro.gyro_calibration_duration);
        dst.write_u16(gyro.gyro_offset_yaw.cast_unsigned());
        dst.write_u8(gyro.check_overflow);
        // Added in MSP API 1.42
        #[cfg(feature = "debug")]
        {
            dst.write_u8(crate::tasks::GLOBAL_DEBUG.mode());
            dst.write_u8(crate::tasks::GlobalDebug::COUNT_U8);
        }
        #[cfg(not(feature = "debug"))]
        {
            dst.write_u8(0);
            dst.write_u8(8);
        }
        MspResult::Ack
    }
    async fn set_advanced_config(src: &mut StreamBufReader<'_>, publisher: &ConfigPublisher) -> MspResult {
        // Check if enough data is even present before locking anything
        if src.bytes_remaining() < 8 {
            return MspResult::Error;
        }
        let mut global_config = GLOBAL_CONFIG.lock().await;
        let mut gyro = global_config.gyro;
        let mut motor = global_config.motor;
        let mut motor_device = global_config.motor_device;
        let mut pid_process = global_config.pid_process;

        _ = src.read_u8(); // was gyro_sync_denom - removed in API 1.43
        pid_process.pid_process_denom = src.read_u8();
        motor_device.use_continuous_update = src.read_u8();
        motor_device.set_motor_protocol(src.read_u8());
        motor_device.motor_pwm_rate = src.read_u16();
        motor.motor_idle = src.read_u16();
        _ = src.read_u8(); // Deprecated: gyro_use_32kHz
        motor_device.motor_inversion = src.read_u8();
        _ = src.read_u8(); // Deprecated gyro_to_use
        gyro.gyro_high_fsr = src.read_u8();
        gyro.gyro_movement_calibration_threshold = src.read_u8();
        gyro.gyro_calibration_duration = src.read_u16();
        gyro.gyro_offset_yaw = src.read_u16().cast_signed();
        gyro.check_overflow = src.read_u8();
        if src.bytes_remaining() >= 1 {
            #[allow(unused)]
            let debug_mode = src.read_u8();
            #[cfg(feature = "debug")]
            crate::tasks::GLOBAL_DEBUG.set_mode_u8(debug_mode);
        }

        if gyro != global_config.gyro {
            global_config.gyro = gyro;
            publisher.publish(ConfigItem::Gyro(gyro)).await;
        }
        if motor != global_config.motor {
            global_config.motor = motor;
            publisher.publish(ConfigItem::Motor(motor)).await;
        }
        if motor_device != global_config.motor_device {
            global_config.motor_device = motor_device;
            publisher.publish(ConfigItem::MotorDevice(motor_device)).await;
        }
        if pid_process != global_config.pid_process {
            global_config.pid_process = pid_process;
            publisher.publish(ConfigItem::PidProcess(pid_process)).await;
        }
        MspResult::Ack
    }

    async fn sensor_config(dst: &mut StreamBufWriter<'_>) -> MspResult {
        #[allow(unused)]
        let global_config = GLOBAL_CONFIG.lock().await;
        dst.write_u8(0); // acc hardware
        #[cfg(feature = "barometer")]
        dst.write_u8(global_config.barometer.hardware as u8);
        #[cfg(not(feature = "barometer"))]
        dst.write_u8(0);

        // Added in MSP API 1.46
        #[cfg(feature = "rangefinder")]
        dst.write_u8(global_config.rangefinder.hardware as u8);
        #[cfg(not(feature = "rangefinder"))]
        dst.write_u8(0);
        #[cfg(feature = "optical_flow")]
        dst.write_u8(global_config.optical_flow.hardware as u8);
        #[cfg(not(feature = "optical_flow"))]
        dst.write_u8(0);

        MspResult::Ack
    }
    #[allow(unused)]
    async fn set_sensor_config(src: &mut StreamBufReader<'_>, publisher: &ConfigPublisher) -> MspResult {
        // Check if enough data is even present before locking anything
        if src.bytes_remaining() < 3 {
            return MspResult::Error;
        }
        _ = src.read_u8(); // acc hardware

        let mut global_config = GLOBAL_CONFIG.lock().await;

        let barometer_type = src.read_u8();
        #[cfg(feature = "barometer")]
        {
            let mut barometer = global_config.barometer;
            barometer.hardware = BarometerType::from_u8(barometer_type);
            if barometer != global_config.barometer {
                global_config.barometer = barometer;
                publisher.publish(ConfigItem::Barometer(barometer)).await;
            }
        }

        let rangefinder_type = src.read_u8();
        #[cfg(feature = "rangefinder")]
        {
            let mut rangefinder = global_config.rangefinder;
            rangefinder.hardware = RangefinderType::from_u8(rangefinder_type);
            if rangefinder != global_config.rangefinder {
                global_config.rangefinder = rangefinder;
                publisher.publish(ConfigItem::Rangefinder(rangefinder)).await;
            }
        }

        let optical_flow_type = src.read_u8();
        #[cfg(feature = "optical_flow")]
        {
            let mut optical_flow = global_config.optical_flow;
            optical_flow.hardware = OpticalFlowType::from_u8(optical_flow_type);
            if optical_flow != global_config.optical_flow {
                global_config.optical_flow = optical_flow;
                publisher.publish(ConfigItem::OpticalFlow(optical_flow)).await;
            }
        }

        MspResult::Ack
    }

    async fn filter_config(dst: &mut StreamBufWriter<'_>) -> MspResult {
        let (imu_filters, fc_filters) = {
            let global_config = GLOBAL_CONFIG.lock().await;
            (global_config.imu_filter_bank, global_config.flight_control_filters)
        };

        #[allow(clippy::cast_possible_truncation)]
        dst.write_u8(imu_filters.gyro_lpf1_hz as u8);
        dst.write_u16(fc_filters.dterm_lpf1_hz);
        dst.write_u16(fc_filters.yaw_lpf_hz);
        #[allow(clippy::cast_possible_truncation)]
        dst.write_u8(imu_filters.gyro_lpf1_hz as u8);
        dst.write_u16(fc_filters.dterm_lpf1_hz);
        dst.write_u16(fc_filters.yaw_lpf_hz);
        dst.write_u16(imu_filters.gyro_notch1_hz);
        dst.write_u16(imu_filters.gyro_notch1_cutoff);
        dst.write_u16(fc_filters.dterm_notch_hz);
        dst.write_u16(fc_filters.dterm_notch_cutoff);
        dst.write_u16(imu_filters.gyro_notch2_hz);
        dst.write_u16(imu_filters.gyro_notch2_cutoff);
        dst.write_u8(fc_filters.dterm_lpf1_type);
        dst.write_u8(0); // gyro_hardware_lpf set in driver
        dst.write_u8(0); // was gyro_32khz_hardware_lpf
        dst.write_u16(imu_filters.gyro_lpf1_hz);
        dst.write_u16(imu_filters.gyro_lpf2_hz);
        dst.write_u8(0); // TODO: imu_filters.gyro_lpf1_type);
        dst.write_u8(0); // TODO: imu_filters.gyro_lpf2_type);
        dst.write_u16(fc_filters.dterm_lpf2_hz);
        // Added in MSP API 1.41
        dst.write_u8(fc_filters.dterm_lpf2_type);
        dst.write_u16(0); // imu_filters.gyro_dynamic_lpf1_min_hz);
        dst.write_u16(0); //imu_filters.gyro_dynamic_lpf1_max_hz);
        dst.write_u16(fc_filters.dterm_dynamic_lpf1_min_hz);
        dst.write_u16(fc_filters.dterm_dynamic_lpf1_max_hz);
        // Added in MSP API 1.42
        dst.write_u8(0); // Deprecated 1.43: dyn_notch_range
        dst.write_u8(0); // Deprecated 1.44: dyn_notch_width_percent
        dst.write_u16(0); // dynNotchConfig.dyn_notch_q
        dst.write_u16(0); // dynNotchConfig.dyn_notch_min_hz
        #[cfg(feature = "rpm_filters")]
        dst.write_u8(0); // imu_filters.rpm_filters.rpm_filter_harmonics);
        #[cfg(feature = "rpm_filters")]
        dst.write_u8(imu_filters.rpm_filters.rpm_filter_min_hz);
        // Added in MSP API 1.43
        dst.write_u16(0); // dynNotchConfig.dyn_notch_max_hz

        MspResult::Ack
    }
    async fn set_filter_config(src: &mut StreamBufReader<'_>, publisher: &ConfigPublisher) -> MspResult {
        // Check if enough data is even present before locking anything
        if src.bytes_remaining() < 8 {
            return MspResult::Error;
        }
        let mut global_config = GLOBAL_CONFIG.lock().await;
        let mut fc_filters = global_config.flight_control_filters;
        let mut imu_filters = global_config.imu_filter_bank;

        imu_filters.gyro_lpf1_hz = u16::from(src.read_u8());
        fc_filters.dterm_lpf1_hz = src.read_u16();
        fc_filters.yaw_lpf_hz = src.read_u16();
        if src.bytes_remaining() >= 8 {
            imu_filters.gyro_notch1_hz = src.read_u16();
            imu_filters.gyro_notch1_cutoff = src.read_u16();
            fc_filters.dterm_notch_hz = src.read_u16();
            fc_filters.dterm_notch_cutoff = src.read_u16();
        }
        if src.bytes_remaining() >= 4 {
            imu_filters.gyro_notch2_hz = src.read_u16();
            imu_filters.gyro_notch2_cutoff = src.read_u16();
        }
        if src.bytes_remaining() >= 1 {
            fc_filters.dterm_lpf1_type = src.read_u8();
        }
        if src.bytes_remaining() >= 10 {
            _ = src.read_u8(); // ignored gyro_hardware_lpf set in driver
            _ = src.read_u8(); // was gyro_32khz_hardware_lpf
            imu_filters.gyro_lpf1_hz = src.read_u16();
            imu_filters.gyro_lpf2_hz = src.read_u16();
            //imu_filters.gyro_lpf1_type = src.read_u8();
            //imu_filters.gyro_lpf2_type = src.read_u8();
            _ = src.read_u8();
            _ = src.read_u8();
            fc_filters.dterm_lpf2_hz = src.read_u16();
        }

        if src.bytes_remaining() >= 9 {
            // Added in MSP API 1.41
            fc_filters.dterm_lpf2_type = src.read_u8();
            /*imu_filters.gyro_dynamic_lpf1_min_hz = */
            _ = src.read_u16();
            /*imu_filters.gyro_dynamic_lpf1_max_hz = */
            _ = src.read_u16();
            fc_filters.dterm_dynamic_lpf1_min_hz = src.read_u16();
            fc_filters.dterm_dynamic_lpf1_max_hz = src.read_u16();
        }

        if src.bytes_remaining() >= 8 {
            // Added in MSP API 1.42
            _ = src.read_u8(); // Deprecated 1.43: dyn_notch_range
            _ = src.read_u8(); // Deprecated 1.44: dyn_notch_width_percent
            //dynamic_notch_q =
            _ = src.read_u16();
            //dynamic_notch_min_hz =
            _ = src.read_u16();
            #[cfg(feature = "rpm_filters")]
            {
                _ = src.read_u8(); // was rpm_filter_harmonics_count
                imu_filters.rpm_filters.rpm_filter_min_hz = src.read_u8();
            }
            #[cfg(not(feature = "rpm_filters"))]
            {
                _ = src.read_u16();
            }
        }
        if src.bytes_remaining() >= 2 {
            // Added in MSP API 1.43
            //dynamic_notch_max_hz =
            _ = src.read_u16();
        }
        if src.bytes_remaining() >= 2 {
            // Added in MSP API 1.44
            // dterm_lpf1_dyn_expo =
            _ = src.read_u8();
            // dynamic_notch_count =
            _ = src.read_u8();
        }

        if fc_filters != global_config.flight_control_filters {
            global_config.flight_control_filters = fc_filters;
            publisher.publish(ConfigItem::FlightControlFilters(fc_filters)).await;
        }
        if imu_filters != global_config.imu_filter_bank {
            global_config.imu_filter_bank = imu_filters;
            publisher.publish(ConfigItem::ImuFilters(imu_filters)).await;
        }

        MspResult::Ack
    }

    async fn pid_advanced(dst: &mut StreamBufWriter<'_>) -> MspResult {
        _ = dst;
        let (dmax, iterm_relax) = {
            let global_config = GLOBAL_CONFIG.lock().await;
            (global_config.dmax, global_config.iterm_relax)
        };
        dst.write_u16(0);
        dst.write_u16(0);
        dst.write_u16(0); // was pidProfile.yaw_p_limit
        dst.write_u8(0); // reserved
        dst.write_u8(0); // was vbatPidCompensation
        dst.write_u8(0); //currentPidProfile->feedforward_transition);
        dst.write_u8(0); // was low byte of currentPidProfile->dtermSetpointWeight
        dst.write_u8(0); // reserved
        dst.write_u8(0); // reserved
        dst.write_u8(0); // reserved
        dst.write_u16(0); //currentPidProfile->rateAccelLimit);
        dst.write_u16(0); //currentPidProfile->yawRateAccelLimit);
        dst.write_u8(0); //currentPidProfile->angle_limit);
        dst.write_u8(0); // was pidProfile.levelSensitivity
        dst.write_u16(0); // was currentPidProfile->itermThrottleThreshold
        dst.write_u16(0); //currentPidProfile->anti_gravity_gain);
        dst.write_u16(0); // was currentPidProfile->dtermSetpointWeight
        dst.write_u8(0); //currentPidProfile->iterm_rotation);
        dst.write_u8(0); // was currentPidProfile->smart_feedforward
        dst.write_u8(0); //iterm_relax);
        dst.write_u8(iterm_relax.relax_type);
        dst.write_u8(0); //currentPidProfile->abs_control_gain);
        dst.write_u8(0); //currentPidProfile->throttle_boost);
        dst.write_u8(0); //currentPidProfile->acro_trainer_angle_limit);
        dst.write_u16(0); //currentPidProfile->pid[PID_ROLL].F);
        dst.write_u16(0); //currentPidProfile->pid[PID_PITCH].F);
        dst.write_u16(0); //currentPidProfile->pid[PID_YAW].F);
        dst.write_u8(0); // was currentPidProfile->antiGravityMode
        dst.write_u8(0); //currentPidProfile->d_max[PID_ROLL]);
        dst.write_u8(0); //currentPidProfile->d_max[PID_PITCH]);
        dst.write_u8(0); //currentPidProfile->d_max[PID_YAW]);
        dst.write_u8(dmax.gain);
        dst.write_u8(dmax.advance);
        dst.write_u8(0); //currentPidProfile->use_integrated_yaw);
        dst.write_u8(0); //currentPidProfile->integrated_yaw_relax);
        // Added in MSP API 1.42
        dst.write_u8(0); //currentPidProfile->iterm_relax_cutoff);
        // Added in MSP API 1.43
        dst.write_u8(0); //currentPidProfile->motor_output_limit);
        dst.write_u8(0); //currentPidProfile->auto_profile_cell_count);
        dst.write_u8(0); //currentPidProfile->dyn_idle_min_rpm);
        // Added in MSP API 1.44
        dst.write_u8(0); //currentPidProfile->feedforward_averaging);
        dst.write_u8(0); //currentPidProfile->feedforward_smooth_factor);
        dst.write_u8(0); //currentPidProfile->feedforward_boost);
        dst.write_u8(0); //currentPidProfile->feedforward_max_rate_limit);
        dst.write_u8(0); //currentPidProfile->feedforward_jitter_factor);
        dst.write_u8(0); //currentPidProfile->vbat_sag_compensation);
        dst.write_u8(0); //currentPidProfile->thrustLinearization);
        dst.write_u8(0); //currentPidProfile->tpa_mode);
        dst.write_u8(0); //currentPidProfile->tpa_rate);
        dst.write_u16(0); //currentPidProfile->tpa_breakpoint);   // was currentControlRateProfile->tpa_breakpoint
        MspResult::Ack
    }
    async fn set_pid_advanced(src: &mut StreamBufReader<'_>, publisher: &ConfigPublisher) -> MspResult {
        if src.bytes_remaining() < 6 {
            return MspResult::Error;
        }
        let mut global_config = GLOBAL_CONFIG.lock().await;
        let mut dmax = global_config.dmax;
        let mut iterm_relax = global_config.iterm_relax;

        _ = src.read_u16();
        _ = src.read_u16();
        _ = src.read_u16(); // was pidProfile.yaw_p_limit
        _ = src.read_u8(); // reserved
        _ = src.read_u8(); // was vbatPidCompensation

        /* currentPidProfile->feedforward_transition = */
        _ = src.read_u8();
        _ = src.read_u8(); // was low byte of currentPidProfile->dtermSetpointWeight
        _ = src.read_u8(); // reserved
        _ = src.read_u8(); // reserved
        _ = src.read_u8(); // reserved

        /* currentPidProfile->rateAccelLimit = */
        _ = src.read_u16();
        /* currentPidProfile->yawRateAccelLimit = */
        _ = src.read_u16();
        if src.bytes_remaining() >= 2 {
            /* currentPidProfile->angle_limit = */
            _ = src.read_u8();
            _ = src.read_u8(); // was pidProfile.levelSensitivity
        }
        if src.bytes_remaining() >= 4 {
            _ = src.read_u16(); // was currentPidProfile->itermThrottleThreshold

            /* currentPidProfile->anti_gravity_gain = */
            _ = src.read_u16();
        }
        if src.bytes_remaining() >= 2 {
            _ = src.read_u16(); // was currentPidProfile->dtermSetpointWeight
        }
        if src.bytes_remaining() >= 14 {
            // Added in MSP API 1.40
            /* currentPidProfile->iterm_rotation = */
            _ = src.read_u8();
            _ = src.read_u8(); // was currentPidProfile->smart_feedforward
            // currentPidProfile->iterm_relax =
            _ = src.read_u8();
            iterm_relax.relax_type = src.read_u8();
            /* currentPidProfile->abs_control_gain = */
            _ = src.read_u8();
            /* currentPidProfile->throttle_boost = */
            _ = src.read_u8();
            /* currentPidProfile->acro_trainer_angle_limit = */
            _ = src.read_u8();
            // PID controller feedforward terms
            /* currentPidProfile->pid[PID_ROLL].F = */
            _ = src.read_u16();
            /* currentPidProfile->pid[PID_PITCH].F = */
            _ = src.read_u16();
            /* currentPidProfile->pid[PID_YAW].F = */
            _ = src.read_u16();
            _ = src.read_u8(); // was currentPidProfile->antiGravityMode
        }
        if src.bytes_remaining() >= 7 {
            // Added in MSP API 1.41
            /* currentPidProfile->d_max[PID_ROLL] = */
            _ = src.read_u8();
            /* currentPidProfile->d_max[PID_PITCH] = */
            _ = src.read_u8();
            /* currentPidProfile->d_max[PID_YAW] = */
            _ = src.read_u8();
            dmax.gain = src.read_u8();
            dmax.advance = src.read_u8();
            /* currentPidProfile->use_integrated_yaw = */
            _ = src.read_u8();
            /* currentPidProfile->integrated_yaw_relax = */
            _ = src.read_u8();
        }
        if src.bytes_remaining() >= 1 {
            // Added in MSP API 1.42
            /* currentPidProfile->iterm_relax_cutoff = */
            _ = src.read_u8();
        }
        if src.bytes_remaining() >= 3 {
            // Added in MSP API 1.43
            /* currentPidProfile->motor_output_limit = */
            _ = src.read_u8();
            /* currentPidProfile->auto_profile_cell_count = */
            _ = src.read_u8();
            /* currentPidProfile->dyn_idle_min_rpm = */
            _ = src.read_u8();
        }
        if src.bytes_remaining() >= 7 {
            // Added in MSP API 1.44
            let i = src.read_u8();
            if i > 3 {
                return MspResult::Error;
            }
            /* currentPidProfile->feedforward_averaging = i; */
            /* currentPidProfile->feedforward_smooth_factor = */
            _ = src.read_u8();
            /* currentPidProfile->feedforward_boost = */
            _ = src.read_u8();
            /* currentPidProfile->feedforward_max_rate_limit = */
            _ = src.read_u8();
            /* currentPidProfile->feedforward_jitter_factor = */
            _ = src.read_u8();
            /* currentPidProfile->vbat_sag_compensation = */
            _ = src.read_u8();
            /* currentPidProfile->thrustLinearization = */
            _ = src.read_u8();
        }
        if src.bytes_remaining() >= 4 {
            // Added in API 1.45
            /* currentPidProfile->tpa_mode = */
            _ = src.read_u8();
            /* currentPidProfile->tpa_rate = MIN(_ = src.read_u8(), TPA_MAX);*/
            /* currentPidProfile->tpa_breakpoint = */
            _ = src.read_u16();
        }

        if dmax != global_config.dmax {
            global_config.dmax = dmax;
            publisher.publish(ConfigItem::DMax(dmax)).await;
        }
        if iterm_relax != global_config.iterm_relax {
            global_config.iterm_relax = iterm_relax;
            publisher.publish(ConfigItem::ItermRelax(iterm_relax)).await;
        }

        MspResult::Ack
    }

    // TODO: MSP status placeholder
    async fn status(dst: &mut StreamBufWriter<'_>) -> MspResult {
        let (sensors, pid_profile_index) = {
            let global_config = GLOBAL_CONFIG.lock().await;
            (global_config.sensors, global_config.system.pid_profile_index)
        };
        dst.write_u16(0); // pid task delta time
        dst.write_u16(0); // I2C error counter
        #[allow(clippy::cast_possible_truncation)]
        dst.write_u16(sensors.flags() as u16); // sensors
        dst.write_u32(0); // flightmode flags
        dst.write_u8(pid_profile_index);

        MspResult::Ack
    }

    fn raw_imu(dst: &mut StreamBufWriter<'_>, sensor_data: &MspSensorData) -> MspResult {
        dst.write_u16(sensor_data.acc.x.cast_unsigned());
        dst.write_u16(sensor_data.acc.y.cast_unsigned());
        dst.write_u16(sensor_data.acc.z.cast_unsigned());
        dst.write_u16(sensor_data.gyro.x.cast_unsigned());
        dst.write_u16(sensor_data.gyro.y.cast_unsigned());
        dst.write_u16(sensor_data.gyro.z.cast_unsigned());
        dst.write_u16(sensor_data.mag.x.cast_unsigned());
        dst.write_u16(sensor_data.mag.y.cast_unsigned());
        dst.write_u16(sensor_data.mag.z.cast_unsigned());
        MspResult::Ack
    }

    async fn rc(_dst: &mut StreamBufWriter<'_>) -> MspResult {
        // Dummy await statement to satisfy the compiler and yield control
        // Will be removed once function fully implemented.
        embassy_time::Timer::after_ticks(0).await;
        MspResult::Ack
    }

    async fn rc_tuning(dst: &mut StreamBufWriter<'_>) -> MspResult {
        let rates = {
            let global_config = GLOBAL_CONFIG.lock().await;
            let rate_profile_index = global_config.system.active_rate_profile as usize;
            global_config.rate_profiles[rate_profile_index].rates
        };
        dst.write_u8(rates.rc_rates[Rates::ROLL]);
        dst.write_u8(rates.rc_expos[Rates::ROLL]);
        dst.write_u8(rates.rates[Rates::ROLL]);
        dst.write_u8(rates.rates[Rates::PITCH]);
        dst.write_u8(rates.rates[Rates::YAW]);
        dst.write_u8(0); // was tpa_rate
        dst.write_u8(rates.throttle_midpoint);
        dst.write_u8(rates.throttle_expo);
        dst.write_u16(0); // was tpa_breakpoint
        dst.write_u8(rates.rc_expos[Rates::YAW]);
        dst.write_u8(rates.rc_rates[Rates::YAW]);
        dst.write_u8(rates.rc_rates[Rates::PITCH]);
        dst.write_u8(rates.rc_expos[Rates::PITCH]);
        // added in 1.41
        dst.write_u8(rates.throttle_limit_type as u8);
        dst.write_u8(rates.throttle_limit_percent);
        // added in 1.42
        dst.write_u16(rates.limits[Rates::ROLL]);
        dst.write_u16(rates.limits[Rates::PITCH]);
        dst.write_u16(rates.limits[Rates::YAW]);
        // added in 1.43
        dst.write_u8(radio_controllers::RatesType::Actual as u8); // hardcoded, since we only support RateTypes::Actual.
        MspResult::Ack
    }
    async fn set_rc_tuning(src: &mut StreamBufReader<'_>, publisher: &ConfigPublisher) -> MspResult {
        if src.bytes_remaining() < 10 {
            return MspResult::Error;
        }
        let mut global_config = GLOBAL_CONFIG.lock().await;
        let rate_profile_index = global_config.system.active_rate_profile as usize;
        let mut rates = global_config.rate_profiles[rate_profile_index].rates;

        let value = src.read_u8();
        if rates.rc_rates[Rates::PITCH] == rates.rc_rates[Rates::ROLL] {
            rates.rc_rates[Rates::PITCH] = value;
        }
        rates.rc_rates[Rates::ROLL] = value;

        let value = src.read_u8();
        if rates.rc_expos[Rates::PITCH] == rates.rc_expos[Rates::ROLL] {
            rates.rc_expos[Rates::PITCH] = value;
        }
        rates.rc_expos[Rates::ROLL] = value;

        rates.rc_rates[Rates::ROLL] = src.read_u8();
        rates.rc_rates[Rates::PITCH] = src.read_u8();
        rates.rc_rates[Rates::YAW] = src.read_u8();
        _ = src.read_u8(); // skip tpa_rate
        rates.throttle_midpoint = src.read_u8();
        rates.throttle_expo = src.read_u8();
        _ = src.read_u16(); // skip tpa_breakpoint

        if src.bytes_remaining() >= 1 {
            rates.rc_expos[Rates::YAW] = src.read_u8();
        }
        if src.bytes_remaining() >= 1 {
            rates.rc_rates[Rates::YAW] = src.read_u8();
        }
        if src.bytes_remaining() >= 1 {
            rates.rc_rates[Rates::PITCH] = src.read_u8();
        }
        if src.bytes_remaining() >= 1 {
            rates.rc_expos[Rates::PITCH] = src.read_u8();
        }
        // version 1.41
        if src.bytes_remaining() >= 2 {
            rates.throttle_limit_type = radio_controllers::ThrottleLimitType::from_u8(src.read_u8());
            rates.throttle_limit_percent = src.read_u8();
        }
        // version 1.42
        if src.bytes_remaining() >= 6 {
            rates.limits[Rates::ROLL] = src.read_u16();
            rates.limits[Rates::PITCH] = src.read_u16();
            rates.limits[Rates::YAW] = src.read_u16();
        }
        // version 1.43
        if src.bytes_remaining() >= 1 {
            _ = src.read_u8(); // hardcoded to RATES_TYPE_ACTUAL
        }
        if rates != global_config.rate_profiles[rate_profile_index].rates {
            global_config.rate_profiles[rate_profile_index].rates = rates;
            publisher.publish(ConfigItem::Rates(rates)).await;
        }
        MspResult::Ack
    }

    async fn pid(dst: &mut StreamBufWriter<'_>) -> MspResult {
        let (roll_rate, pitch_rate, yaw_rate, roll_angle, pitch_angle) = {
            let global_config = GLOBAL_CONFIG.lock().await;
            (
                global_config.pid_roll_rate,
                global_config.pid_pitch_rate,
                global_config.pid_yaw_rate,
                global_config.pid_roll_angle,
                global_config.pid_pitch_angle,
            )
        };
        dst.write_u8(roll_rate.kp);
        dst.write_u8(roll_rate.ki);
        dst.write_u8(roll_rate.kd);
        dst.write_u8(pitch_rate.kp);
        dst.write_u8(pitch_rate.ki);
        dst.write_u8(pitch_rate.kd);
        dst.write_u8(yaw_rate.kp);
        dst.write_u8(yaw_rate.ki);
        dst.write_u8(yaw_rate.kd);
        dst.write_u8(roll_angle.kp);
        dst.write_u8(roll_angle.ki);
        dst.write_u8(roll_angle.kd);
        // NOTE: Betaflight uses same values for roll_angle and pitch_angle pids, and saves mag_pid here
        dst.write_u8(pitch_angle.kp);
        dst.write_u8(pitch_angle.ki);
        dst.write_u8(pitch_angle.kd);
        MspResult::Ack
    }
    async fn set_pid(src: &mut StreamBufReader<'_>, publisher: &FastConfigPublisher) -> MspResult {
        if src.bytes_remaining() < 1 {
            return MspResult::Error;
        }
        let mut global_config = GLOBAL_CONFIG.lock().await;

        let mut roll_rate = global_config.pid_roll_rate;
        roll_rate.kp = src.read_u8();
        roll_rate.ki = src.read_u8();
        roll_rate.kd = src.read_u8();
        if roll_rate != global_config.pid_roll_rate {
            global_config.pid_roll_rate = roll_rate;
            publisher.publish(FastConfigItem::PitchRate(roll_rate)).await;
        }
        let mut pitch_rate = global_config.pid_pitch_rate;
        pitch_rate.kp = src.read_u8();
        pitch_rate.ki = src.read_u8();
        pitch_rate.kd = src.read_u8();
        if pitch_rate != global_config.pid_pitch_rate {
            global_config.pid_pitch_rate = pitch_rate;
            publisher.publish(FastConfigItem::PitchRate(pitch_rate)).await;
        }
        let mut yaw_rate = global_config.pid_yaw_rate;
        yaw_rate.kp = src.read_u8();
        yaw_rate.ki = src.read_u8();
        yaw_rate.kd = src.read_u8();
        if yaw_rate != global_config.pid_yaw_rate {
            global_config.pid_yaw_rate = yaw_rate;
            publisher.publish(FastConfigItem::PitchRate(yaw_rate)).await;
        }
        let mut roll_angle = global_config.pid_roll_angle;
        roll_angle.kp = src.read_u8();
        roll_angle.ki = src.read_u8();
        roll_angle.kd = src.read_u8();
        if roll_angle != global_config.pid_roll_angle {
            global_config.pid_roll_angle = roll_angle;
            publisher.publish(FastConfigItem::PitchRate(roll_angle)).await;
        }
        let mut pitch_angle = global_config.pid_pitch_angle;
        pitch_angle.kp = src.read_u8();
        pitch_angle.ki = src.read_u8();
        pitch_angle.kd = src.read_u8();
        if pitch_angle != global_config.pid_pitch_angle {
            global_config.pid_pitch_angle = pitch_angle;
            publisher.publish(FastConfigItem::PitchRate(pitch_angle)).await;
        }

        MspResult::Ack
    }

    fn set_heading(src: &mut StreamBufReader<'_>) -> MspResult {
        if src.bytes_remaining() < 2 {
            return MspResult::Error;
        }
        _ = src.read_u16();
        // TODO: update the sensor fusion filter with the new heading
        MspResult::Ack
    }
}

#[cfg(feature = "battery")]
impl Msp {
    async fn battery_config(dst: &mut StreamBufWriter<'_>) -> MspResult {
        let (config, profiles) = {
            let global_config = GLOBAL_CONFIG.lock().await;
            (global_config.battery, global_config.battery_profiles)
        };

        let profile = profiles.profiles[0];
        #[allow(clippy::cast_possible_truncation)]
        {
            dst.write_u8(((profile.min_cell_voltage_v_x100 + 5) / 10) as u8);
            dst.write_u8(((profile.max_cell_voltage_v_x100 + 5) / 10) as u8);
            dst.write_u8(((profile.warning_cell_voltage_v_x100 + 5) / 10) as u8);
        }
        dst.write_u16(profile.battery_capacity_mah);
        dst.write_u8(config.voltage_meter_source);
        dst.write_u8(config.current_meter_source);
        dst.write_u16(profile.min_cell_voltage_v_x100);
        dst.write_u16(profile.max_cell_voltage_v_x100);
        dst.write_u16(profile.warning_cell_voltage_v_x100);

        MspResult::Ack
    }
    async fn set_battery_config(src: &mut StreamBufReader<'_>, publisher: &ConfigPublisher) -> MspResult {
        use crate::battery_sensors::{CurrentMeterReading, VoltageMeterReading};

        if src.bytes_remaining() < 7 {
            return MspResult::Error;
        }
        let mut global_config = GLOBAL_CONFIG.lock().await;
        let mut config = global_config.battery;
        let profile_index = global_config.system.active_battery_profile() as usize;
        let mut profile = global_config.battery_profiles[profile_index];

        let mut min_voltage = u16::from(src.read_u8()) * 10 - 5;
        let mut max_voltage = u16::from(src.read_u8()) * 10 - 5;
        let mut warning_voltage = u16::from(src.read_u8()) * 10 - 5;
        config.voltage_meter_source = src.read_u8().clamp(0, VoltageMeterReading::SOURCE_MAX);
        config.current_meter_source = src.read_u8().clamp(0, CurrentMeterReading::SOURCE_MAX);
        if src.bytes_remaining() >= 6 {
            min_voltage = src.read_u16();
            max_voltage = src.read_u16();
            warning_voltage = src.read_u16();
        }
        if config != global_config.battery {
            global_config.battery = config;
            publisher.publish(ConfigItem::Battery(config)).await;
        }
        if !(min_voltage..=max_voltage).contains(&warning_voltage) {
            return MspResult::Error;
        }
        profile.min_cell_voltage_v_x100 = min_voltage;
        profile.max_cell_voltage_v_x100 = max_voltage;
        profile.warning_cell_voltage_v_x100 = warning_voltage;
        if profile != global_config.battery_profiles.profiles[profile_index] {
            global_config.battery_profiles[profile_index] = profile;
            // TODO: publisher.publish(ConfigItem::BatteryProfiles(profile)).await;
        }
        MspResult::Ack
    }
}

#[cfg(feature = "gps")]
impl Msp {
    fn raw_gps(dst: &mut StreamBufWriter<'_>, sensor_data: &MspSensorData) -> MspResult {
        dst.write_u8(0); //STATE(GPS_FIX));
        dst.write_u8(sensor_data.gps_solution.satellite_count);
        dst.write_u32(sensor_data.gps_solution.latitude_degrees_x1e7.cast_unsigned());
        dst.write_u32(sensor_data.gps_solution.longitude_degrees_x1e7.cast_unsigned());
        // Altitude changed from 1m to 0.01m per lsb since MSP API 1.39 by RTH.
        // To maintain backwards compatibility compensate to 1m per lsb in MSP.
        #[allow(clippy::cast_possible_truncation)]
        dst.write_u16((sensor_data.gps_solution.altitude_cm / 100).cast_unsigned() as u16);
        dst.write_u16(sensor_data.gps_solution.ground_speed_cmps);
        dst.write_u16(sensor_data.gps_solution.ground_course_degrees_x10);
        // Added in API version 1.44
        dst.write_u16(sensor_data.gps_solution.pdop);
        MspResult::Ack
    }

    async fn gps_config(dst: &mut StreamBufWriter<'_>) -> MspResult {
        let config = {
            let global_config = GLOBAL_CONFIG.lock().await;
            global_config.gps
        };
        dst.write_u8(config.provider as u8);
        dst.write_u8(config.sbas_mode as u8);
        dst.write_u8(config.auto_config as u8);
        dst.write_u8(config.auto_baud as u8);
        // Added in API version 1.43
        dst.write_u8(config.gps_set_home_point_once);
        dst.write_u8(config.gps_ublox_use_galileo);

        MspResult::Ack
    }
    async fn set_gps_config(src: &mut StreamBufReader<'_>, publisher: &ConfigPublisher) -> MspResult {
        use crate::gps::{GpsOffOn, GpsProvider, SbasMode};

        if src.bytes_remaining() < 4 {
            return MspResult::Error;
        }
        let mut global_config = GLOBAL_CONFIG.lock().await;
        let mut config = global_config.gps;

        config.provider = GpsProvider::from_u8(src.read_u8());
        config.sbas_mode = SbasMode::from_u8(src.read_u8());
        config.auto_config = GpsOffOn::from_u8(src.read_u8());
        config.auto_baud = GpsOffOn::from_u8(src.read_u8());
        if src.bytes_remaining() >= 2 {
            // Added in API version 1.43
            config.gps_set_home_point_once = src.read_u8();
            config.gps_ublox_use_galileo = src.read_u8();
        }

        if config != global_config.gps {
            global_config.gps = config;
            publisher.publish(ConfigItem::Gps(config)).await;
        }
        MspResult::Ack
    }

    async fn gps_rescue(dst: &mut StreamBufWriter<'_>) -> MspResult {
        let (gps_rescue_config, autopilot_config) = {
            let global_config = GLOBAL_CONFIG.lock().await;
            (global_config.gps_rescue, global_config.autopilot)
        };
        dst.write_u16(gps_rescue_config.max_rescue_angle_degrees);
        dst.write_u16(gps_rescue_config.return_altitude_m);
        dst.write_u16(gps_rescue_config.descent_distance_m);
        dst.write_u16(gps_rescue_config.ground_speed_cmps);
        dst.write_u16(autopilot_config.throttle_min);
        dst.write_u16(autopilot_config.throttle_max);
        dst.write_u16(autopilot_config.hover_throttle);
        dst.write_u8(gps_rescue_config.sanity_checks as u8);
        dst.write_u8(gps_rescue_config.min_sats);
        // Added in API version 1.43
        dst.write_u16(gps_rescue_config.ascend_rate);
        dst.write_u16(gps_rescue_config.descend_rate);
        dst.write_u8(gps_rescue_config.allow_arming_without_fix);
        dst.write_u8(gps_rescue_config.altitude_mode as u8);
        // Added in API version 1.44
        dst.write_u16(gps_rescue_config.min_start_dist_m);
        // Added in API version 1.46
        dst.write_u16(gps_rescue_config.initial_climb_m);

        MspResult::Ack
    }
    async fn set_gps_rescue(src: &mut StreamBufReader<'_>, publisher: &ConfigPublisher) -> MspResult {
        if src.bytes_remaining() < 18 {
            return MspResult::Error;
        }
        let mut global_config = GLOBAL_CONFIG.lock().await;
        let mut gps_rescue_config = global_config.gps_rescue;
        let mut autopilot_config = global_config.autopilot;

        gps_rescue_config.max_rescue_angle_degrees = src.read_u16();
        gps_rescue_config.return_altitude_m = src.read_u16();
        gps_rescue_config.descent_distance_m = src.read_u16();
        gps_rescue_config.ground_speed_cmps = src.read_u16();
        autopilot_config.throttle_min = src.read_u16();
        autopilot_config.throttle_max = src.read_u16();
        autopilot_config.hover_throttle = src.read_u16();
        gps_rescue_config.sanity_checks = crate::gps::GpsRescueSanityChecks::from_u8(src.read_u8());
        gps_rescue_config.min_sats = src.read_u8();

        if src.bytes_remaining() >= 6 {
            // Added in API version 1.43
            gps_rescue_config.ascend_rate = src.read_u16();
            gps_rescue_config.descend_rate = src.read_u16();
            gps_rescue_config.allow_arming_without_fix = src.read_u8();
            gps_rescue_config.altitude_mode = crate::gps::GpsRescueAltitudeMode::from_u8(src.read_u8());
        }
        if src.bytes_remaining() >= 2 {
            // Added in API version 1.44
            gps_rescue_config.min_start_dist_m = src.read_u16();
        }
        if src.bytes_remaining() >= 2 {
            // Added in API version 1.46
            gps_rescue_config.initial_climb_m = src.read_u16();
        }

        if gps_rescue_config != global_config.gps_rescue {
            global_config.gps_rescue = gps_rescue_config;
            publisher.publish(ConfigItem::GpsRescue(gps_rescue_config)).await;
        }
        if autopilot_config != global_config.autopilot {
            global_config.autopilot = autopilot_config;
            publisher.publish(ConfigItem::Autopilot(autopilot_config)).await;
        }
        MspResult::Ack
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn _is_normal<T: Sized + Send + Sync + Unpin>() {}
    fn is_full<T: Sized + Send + Sync + Unpin + Copy + Clone + Default + PartialEq>() {}

    #[test]
    fn normal_types() {
        is_full::<MspResult>();
        is_full::<MspSensorData>();
    }
}
