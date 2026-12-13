use num_traits::ConstOne;
use radio_controllers::{RxControlsPwm, RxLinkStatus};
use sensor_fusion::ImuIntegral;
use simple_bitset::BitSet64;
use vqm::{UnitQuaternionf32, Vector3f32, Vector4f32};

use crate::tasks::FailsafeState;
/*
Current Estimates for GyroPidMessage:
AccData (4x f32 ): 16 bytes
GyroData (4x f32 ): 16 bytes
GyroUnfiltered (4x f32 ): 16 bytes
Orientation 16 bytes
MotorCommands (4x u16): 8 bytes
Setpoints (3x f32): 12 bytes
PID Errors (3x f32): 12 bytes
 */

// Checks to ensure we don't inadvertently change and message sizes.
// We'd like to keep all these messages smaller than 128 bytes if possible.

const _: () = assert!(core::mem::size_of::<GyroPidMessage>() == 112);
const _: () = assert!(core::mem::size_of::<ImuIntegralMessage>() == 116);
#[cfg(all(feature = "dshot_telemetry", not(feature = "servos"), not(feature = "eight_motors")))]
const _: () = assert!(core::mem::size_of::<SetpointMessage>() == 80);
#[cfg(all(feature = "dshot_telemetry", feature = "servos", not(feature = "eight_motors")))]
const _: () = assert!(core::mem::size_of::<SetpointMessage>() == 96);
const _: () = assert!(core::mem::size_of::<RxStatusMessage>() == 32);
const _: () = assert!(core::mem::size_of::<FailsafeMessage>() == 24);

/// Blackbox telemetry data, updated at approximately 1kHz.
/// Limit this to 128 bytes.
/// On a 32-bit ARM processor, a memcpy of 128 bytes takes roughly 32 to 64 clock cycles.
/// At 200MHz, that is less than 0.4 microseconds.
/// Even with the overhead of the Watch mutex (critical section), this is well under 1μs of total time to dispatch that data.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct GyroPidMessage {
    pub orientation: UnitQuaternionf32,
    pub motor_commands: Vector4f32,
    pub acc_mps2: Vector3f32,
    pub gyro_rps: Vector3f32,
    pub gyro_unfiltered_rps: Vector3f32,
    pub pid_errors_p: [f32; Self::RPY_AXIS_COUNT],
    pub pid_errors_i: [f32; Self::RPY_AXIS_COUNT],
    pub pid_errors_d: [f32; Self::RP_AXIS_COUNT],
    pub time_us: u64,
}

impl Default for GyroPidMessage {
    fn default() -> Self {
        Self::new()
    }
}

impl GyroPidMessage {
    pub const RPY_AXIS_COUNT: usize = 3;
    pub const RP_AXIS_COUNT: usize = 2;

    #[must_use]
    pub const fn new() -> Self {
        Self {
            orientation: UnitQuaternionf32::ONE,
            motor_commands: Vector4f32::new(0.0, 0.0, 0.0, 0.0),
            acc_mps2: Vector3f32::new(0.0, 0.0, 0.0),
            gyro_rps: Vector3f32::new(0.0, 0.0, 0.0),
            gyro_unfiltered_rps: Vector3f32::new(0.0, 0.0, 0.0),
            pid_errors_p: [0f32; Self::RPY_AXIS_COUNT],
            pid_errors_i: [0f32; Self::RPY_AXIS_COUNT],
            pid_errors_d: [0f32; Self::RP_AXIS_COUNT],
            time_us: 0,
        }
    }
}

/// Message to send setpoint data between tasks.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct SetpointMessage {
    pub setpoints: [f32; Self::SETPOINT_COUNT],
    pub pid_errors_s: [f32; Self::RPY_AXIS_COUNT],
    pub pid_errors_k: [f32; Self::RPY_AXIS_COUNT],
    pub rx_controls_pwm: RxControlsPwm,
    /// Motor RPM divided by 2.
    #[cfg(feature = "dshot_telemetry")]
    pub motor_rpm_d2: [i16; Self::MAX_SUPPORTED_MOTOR_COUNT],
    #[cfg(feature = "servos")]
    pub servos: [i16; Self::MAX_SUPPORTED_SERVO_COUNT],
    pub time_us: u64,
    pub rc_modes: BitSet64,
    pub gps_state_flags: u8,
    pub failsafe_phase: u8,
    pub rx_signal_received: bool,
    pub rx_flight_channel_is_valid: bool,
}

impl Default for SetpointMessage {
    fn default() -> Self {
        Self::new()
    }
}

#[allow(unused)]
impl SetpointMessage {
    pub const RC_COMMAND_COUNT: usize = 4;
    pub const SETPOINT_COUNT: usize = 4;
    pub const THROTTLE: usize = 3;
    pub const RPY_AXIS_COUNT: usize = 3;

    #[cfg(feature = "eight_motors")]
    pub const MAX_SUPPORTED_MOTOR_COUNT: usize = 8;
    #[cfg(not(feature = "eight_motors"))]
    pub const MAX_SUPPORTED_MOTOR_COUNT: usize = 4;

    // ailerons, elevator, rudder, throttle (which may be controlled by a servo, if the motor is an internal combustion engine)
    #[cfg(feature = "servos")]
    pub const MAX_SUPPORTED_SERVO_COUNT: usize = 8;

    #[must_use]
    pub const fn new() -> Self {
        Self {
            setpoints: [0.0; Self::SETPOINT_COUNT],
            pid_errors_s: [0.0; Self::RPY_AXIS_COUNT],
            pid_errors_k: [0.0; Self::RPY_AXIS_COUNT],
            rx_controls_pwm: RxControlsPwm::new(),
            #[cfg(feature = "dshot_telemetry")]
            motor_rpm_d2: [0i16; Self::MAX_SUPPORTED_MOTOR_COUNT],
            #[cfg(feature = "servos")]
            servos: [0i16; Self::MAX_SUPPORTED_SERVO_COUNT],
            time_us: 0,
            rc_modes: BitSet64::new(),
            gps_state_flags: 0,
            failsafe_phase: 0,
            rx_signal_received: false,
            rx_flight_channel_is_valid: false,
        }
    }
}

/// Message to send IMU integral from `gyro_pid` task to `autopilot` task..
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct ImuIntegralMessage {
    pub imu_integral: ImuIntegral,
}

impl Default for ImuIntegralMessage {
    fn default() -> Self {
        Self::new()
    }
}

#[allow(unused)]
impl ImuIntegralMessage {
    #[must_use]
    pub const fn new() -> Self {
        Self { imu_integral: ImuIntegral::new() }
    }
}

/// RX -> Failsafe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RxStatusMessage {
    /// Has a valid channel frame been received?
    pub signal_received: bool,
    /// Timestamp of the most recently received valid channel frame.
    pub last_rx_timestamp_us: u64,
    pub rc_modes: BitSet64,
    pub rx_controls_pwm: RxControlsPwm,
    pub link_status: RxLinkStatus,
    pub rssi: u8,
}

impl Default for RxStatusMessage {
    fn default() -> Self {
        Self::new()
    }
}

impl RxStatusMessage {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            signal_received: false,
            last_rx_timestamp_us: 0,
            rc_modes: BitSet64::new(),
            rx_controls_pwm: RxControlsPwm::new(),
            link_status: RxLinkStatus::Ok,
            rssi: 0,
        }
    }
}

/// Failsafe -> RX.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FailsafeMessage {
    pub state: FailsafeState,
}

impl Default for FailsafeMessage {
    fn default() -> Self {
        Self::new()
    }
}

impl FailsafeMessage {
    pub const fn new() -> Self {
        Self { state: FailsafeState::Idle }
    }
}

#[cfg(test)]
mod test_traits {
    use super::*;

    fn _is_normal<T: Sized + Send + Sync + Unpin>() {}
    fn is_full<T: Sized + Send + Sync + Unpin + Copy + Clone + Default + PartialEq>() {}

    #[test]
    fn normal_types() {
        is_full::<GyroPidMessage>();
        is_full::<SetpointMessage>();
        is_full::<ImuIntegralMessage>();
        is_full::<RxStatusMessage>();
        is_full::<FailsafeMessage>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizeof() {
        assert_eq!(112, core::mem::size_of::<GyroPidMessage>());
        #[cfg(all(feature = "dshot_telemetry", not(any(feature = "servos", feature = "eight_motors"))))]
        assert_eq!(80, core::mem::size_of::<SetpointMessage>());
    }
    #[test]
    fn gyro_pid_message_new() {
        let telemetry_data = GyroPidMessage::default();
        assert_eq!(0, telemetry_data.time_us);
    }
}
