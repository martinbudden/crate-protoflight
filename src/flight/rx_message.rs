use num_traits::ConstOne;
use radio_controllers::{Rates, RcModes, RcSticks, RxControlsPwm, RxLinkStatus};
use simple_bitset::BitSet64;
use vqm::UnitQuaternionf32;

use crate::tasks::FailsafeState;

/// Message for communicating a radio control command between tasks.<br><br>
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct RcControls {
    pub tick_count: u32,
    pub throttle_stick: f32,
    pub roll_stick_dps: f32,
    pub pitch_stick_dps: f32,
    pub yaw_stick_dps: f32,
    pub roll_stick_degrees: f32,
    pub pitch_stick_degrees: f32,
    pub target_attitude: UnitQuaternionf32,
    pub rx_controls_pwm: RxControlsPwm,
    pub link_status: RxLinkStatus,
    pub rssi: u8,
    pub failsafe_state: u8,
}
const _: () = assert!(core::mem::size_of::<RcControls>() == 56);

impl Default for RcControls {
    fn default() -> Self {
        Self::new()
    }
}

impl RcControls {
    pub const fn new() -> Self {
        Self {
            tick_count: 0,
            throttle_stick: 0.0,
            roll_stick_dps: 0.0,
            pitch_stick_dps: 0.0,
            yaw_stick_dps: 0.0,
            roll_stick_degrees: 0.0,
            pitch_stick_degrees: 0.0,
            target_attitude: UnitQuaternionf32::ONE,
            rx_controls_pwm: RxControlsPwm::new(),
            link_status: RxLinkStatus::Ok,
            rssi: 0,
            failsafe_state: 0,
        }
    }
}

/// Message for communicating a radio control command between tasks.<br><br>
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct RxMessage {
    pub rc_modes: BitSet64,
    pub rc_controls: RcControls,
}
const _: () = assert!(core::mem::size_of::<RxMessage>() == 64);

impl Default for RxMessage {
    fn default() -> Self {
        Self::new()
    }
}

impl RxMessage {
    pub const fn new() -> Self {
        Self { rc_modes: BitSet64::new(), rc_controls: RcControls::new() }
    }
}

impl RxMessage {
    /// Create a `RadioControlMessage` data from an `RxFrame`, applying rates and including `RcModes`.
    pub fn new_from(
        rx_controls_pwm: RxControlsPwm,
        rx_link_status: RxLinkStatus,
        failsafe_state: FailsafeState,
        rates: &Rates,
        rc_modes: &RcModes,
        tick_count: u32,
    ) -> RxMessage {
        // get the stick values from the rx_frame.
        // RcSticks are scaled to the range [-1.0, 1.0] for roll, pitch, yaw, [0.0, 1.0] for throttle.
        let sticks = RcSticks::from(rx_controls_pwm);

        // apply rates to the stick values.
        let roll_stick_dps = rates.apply(Rates::ROLL, sticks.roll);
        let pitch_stick_dps = rates.apply(Rates::PITCH, sticks.pitch);
        let yaw_stick_dps = rates.apply(Rates::YAW, sticks.yaw);

        // scale the stick angles.
        let roll_stick_degrees = sticks.roll * rates.max_roll_angle_degrees;
        let pitch_stick_degrees = sticks.pitch * rates.max_pitch_angle_degrees;

        let target_attitude = UnitQuaternionf32::from_roll_pitch_degrees(roll_stick_degrees, pitch_stick_degrees);

        // Get the rc_modes (eg altitude hold, gps home) (used by the autopilot),
        // and the stabilization mode (eg STABILIZATION_MODE_RATE) (used by the flight controller).

        let link_status = rx_link_status;
        RxMessage {
            rc_modes: rc_modes.active_modes,
            rc_controls: RcControls {
                tick_count,

                throttle_stick: sticks.throttle,
                roll_stick_dps,
                pitch_stick_dps,
                yaw_stick_dps,
                roll_stick_degrees,
                pitch_stick_degrees,
                target_attitude,
                rx_controls_pwm,

                link_status,
                rssi: 0,
                failsafe_state: failsafe_state.discriminant(),
            },
        }
    }
}

impl RxMessage {
    #[allow(unused)]
    pub fn log_rc_controls(&self) {
        let rc_controls = self.rc_controls;
        log::info!("RX roll: {}", rc_controls.roll_stick_dps);
        log::info!("RX pitch: {}", rc_controls.pitch_stick_dps);
        log::info!("RX yaw: {}", rc_controls.yaw_stick_dps);
        log::info!("RX throttle: {}", rc_controls.throttle_stick);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn _is_normal<T: Sized + Send + Sync + Unpin>() {}
    fn is_full<T: Sized + Send + Sync + Unpin + Copy + Clone + Default + PartialEq>() {}

    #[test]
    fn normal_types() {
        is_full::<RxMessage>();
    }
    #[test]
    fn sizeof() {
        assert_eq!(64, core::mem::size_of::<RxMessage>());
    }
}
