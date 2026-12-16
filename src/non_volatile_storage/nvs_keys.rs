pub struct Nvs;

pub struct NvsKey {}

#[allow(unused)]
impl NvsKey {
    pub const ACC_CALIBRATION_STATE: u16 = 0x01;
    pub const GYRO_CALIBRATION_STATE: u16 = 0x02;
    pub const MAGNETOMETER_CALIBRATION_STATE: u16 = 0x03;
    pub const PID_PROFILE_INDEX: u16 = 0x04;
    pub const RATE_PROFILE_INDEX: u16 = 0x05;
    pub const BATTERY_PROFILE_INDEX: u16 = 0x06;
    pub const OSD_PROFILE_INDEX: u16 = 0x07;

    pub const MOTOR_MIXER_TYPE: u16 = 0x10;
    pub const SENSOR_FLAGS: u16 = 0x11;
    pub const FEATURE_FLAGS: u16 = 0x12;
    pub const SCHEMA: u16 = 0x13;

    pub const ACC_OFFSET: u16 = 0x20;
    pub const GYRO_OFFSET: u16 = 0x21;
    pub const MAC_ADDRESS: u16 = 0x22;

    pub const DYNAMIC_NOTCH_FILTER_CONFIG: u16 = 0x0300;

    // Part of PID profile
    // Note that keys of items in PID profile must go up in jumps of 4, since 1 key is used for each profile
    pub const FLIGHT_CONTROLLER_FILTERS_CONFIG: u16 = 0x0400;
    pub const FLIGHT_CONTROLLER_FLIGHTMODE_CONFIG: u16 = 0x404;
    pub const FLIGHT_CONTROLLER_TPA_CONFIG: u16 = 0x408;
    pub const FLIGHT_CONTROLLER_ANTI_GRAVITY_CONFIG: u16 = 0x040C;
    pub const FLIGHT_CONTROLLER_DMAX_CONFIG: u16 = 0x0410;
    pub const FLIGHT_CONTROLLER_ITERM_RELAX_CONFIG: u16 = 0x0414;
    pub const FLIGHT_CONTROLLER_YAW_SPIN_RECOVERY_CONFIG: u16 = 0x0418;
    pub const FLIGHT_CONTROLLER_CRASH_RECOVERY_CONFIG: u16 = 0x041C;
    pub const FLIGHT_CONTROLLER_SIMPLIFIED_PID_SETTINGS: u16 = 0x0420;
    pub const GYRO_CONFIG: u16 = 0x0424;
    pub const DYNAMIC_IDLE_CONTROLLER_CONFIG: u16 = 0x0428;

    pub const RATES0: u16 = 0x0500; // note jump of 4 to allow storage of 4 rates profiles
    pub const RATES1: u16 = 0x0501; // note jump of 4 to allow storage of 4 rates profiles
    pub const RATES2: u16 = 0x0502; // note jump of 4 to allow storage of 4 rates profiles
    pub const RATES3: u16 = 0x0503; // note jump of 4 to allow storage of 4 rates profiles

    pub const OSD_CONFIG: u16 = 0x0600;

    pub const IMU_CONFIG: u16 = 0x0700;
    pub const IMU_FILTERS_CONFIG: u16 = 0x0701;
    pub const RPM_FILTERS_CONFIG: u16 = 0x0702;
    pub const FAILSAFE_CONFIG: u16 = 0x0703;
    pub const RX_CONFIG: u16 = 0x0704;
    pub const AUTOPILOT_CONFIG: u16 = 0x0705;
    pub const AUTOPILOT_POSITION_CONFIG: u16 = 0x0706;
    pub const ALTITUDE_HOLD_CONFIG: u16 = 0x0707;
    pub const MOTOR_CONFIG: u16 = 0x0708;
    pub const MIXER_CONFIG: u16 = 0x0709;
    pub const MOTOR_DEVICE_CONFIG: u16 = 0x070A;
    pub const VTX_CONFIG: u16 = 0x070B;
    pub const GPS_CONFIG: u16 = 0x070C;
    pub const FLIGHT_CONTROLLER_CRASH_FLIP: u16 = 0x070D;
    pub const RC_MODES_ACTIVATION_CONDITIONS: u16 = 0x070E;
    pub const RC_ADJUSTMENT_RANGES: u16 = 0x070F;
    pub const FEATURES_CONFIG: u16 = 0x0710;
    pub const BLACKBOX_CONFIG: u16 = 0x0711;
    pub const BATTERY_CONFIG: u16 = 0x0712;
    pub const ARMING_CONFIG: u16 = 0x0713;
    pub const BAROMETER_CONFIG: u16 = 0x0714;
    pub const MAGNETOMETER_CONFIG: u16 = 0x0715;
    pub const RANGEFINDER_CONFIG: u16 = 0x0716;
    pub const PILOT_CONFIG: u16 = 0x0717;
    pub const OSD_ELEMENTS_CONFIG: u16 = 0x0718;
    pub const OSD_STATS_CONFIG: u16 = 0x0719;
    pub const SYSTEM_CONFIG: u16 = 0x0720;
}
