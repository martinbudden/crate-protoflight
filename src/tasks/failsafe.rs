use embassy_sync::{
    blocking_mutex::raw::CriticalSectionRawMutex,
    watch::{Receiver, Sender, Watch},
};
use static_cell::StaticCell;

use crate::{
    config::{FailsafeConfig, FailsafeProcedure, FailsafeSwitchMode},
    tasks::{
        FailsafeMessage, RxStatusMessage,
        errors::TaskInitError,
        rx::{RxStatusMessageReceiver, rx_status_message_receiver},
    },
};

static FAILSAFE_CTX: StaticCell<FailsafeContext> = StaticCell::new();

// at least the rx and autopilot are subscribers, possibly also OSD.
const FAILSAFE_WATCH_COUNT: usize = 2;
static FAILSAFE_WATCH: Watch<CriticalSectionRawMutex, FailsafeMessage, FAILSAFE_WATCH_COUNT> = Watch::new();

type FailsafeMessageSender = Sender<'static, CriticalSectionRawMutex, FailsafeMessage, FAILSAFE_WATCH_COUNT>;
fn failsafe_message_sender() -> FailsafeMessageSender {
    FAILSAFE_WATCH.sender()
}

pub type FailsafeMessageReceiver = Receiver<'static, CriticalSectionRawMutex, FailsafeMessage, FAILSAFE_WATCH_COUNT>;
pub fn failsafe_message_receiver() -> Result<FailsafeMessageReceiver, TaskInitError> {
    FAILSAFE_WATCH.receiver().ok_or(TaskInitError::FailsafeControlsWatchCountTooLow)
}
/// Context for Failsafe task.
pub struct FailsafeContext {
    failsafe_state: FailsafeState,
    failsafe_handler: FailsafeHandler,
    rx_status_message_receiver: RxStatusMessageReceiver,
    failsafe_controls_message_sender: FailsafeMessageSender,

    rx_status_message: RxStatusMessage,

    last_rx_timestamp_us: u64,
    rx_signal_received: bool,
}

pub fn init(config: &FailsafeConfig) -> Result<&'static mut FailsafeContext, TaskInitError> {
    let ctx = FailsafeContext {
        failsafe_state: FailsafeState::Idle,
        failsafe_handler: FailsafeHandler::new(config),
        rx_status_message_receiver: rx_status_message_receiver()?,
        failsafe_controls_message_sender: failsafe_message_sender(),

        rx_status_message: RxStatusMessage::default(),

        last_rx_timestamp_us: 0,
        rx_signal_received: false,
    };
    Ok(FAILSAFE_CTX.init(ctx))
}

/// Failsafe Task.
#[embassy_executor::task]
pub async fn run(ctx: &'static mut FailsafeContext) {
    const TASK_FREQUENCY_HZ: u64 = 100;

    log::info!("    FAILSAFE: task started");

    let mut ticker = embassy_time::Ticker::every(embassy_time::Duration::from_hz(TASK_FREQUENCY_HZ));
    let mut tick_count = 0u32;

    loop {
        ticker.next().await;
        tick_count = tick_count.wrapping_add(1);

        // Get the latest RX status.
        if let Some(rx_status_message) = ctx.rx_status_message_receiver.try_changed() {
            ctx.rx_status_message = rx_status_message;
            ctx.last_rx_timestamp_us = rx_status_message.last_rx_timestamp_us;
            ctx.rx_signal_received = rx_status_message.signal_received;
        }

        let timenow_us = embassy_time::Instant::now().as_micros();

        // Determine whether the radio signal is still healthy.
        let rx_healthy = ctx.rx_signal_received
            && ctx.rx_status_message.rx_message.rc_controls.link_status == radio_controllers::RxLinkStatus::Ok
            && timenow_us.saturating_sub(ctx.last_rx_timestamp_us) <= 100_000;

        // TODO: Pilot override will be implemented using the configured stick threshold once the GPS Rescue controls are integrated.
        let pilot_override = false;
        ctx.failsafe_state.update(timenow_us, rx_healthy, pilot_override, &mut ctx.failsafe_handler);
        let disarm = matches!(ctx.failsafe_state, FailsafeState::Landed | FailsafeState::Disarmed);

        let failsafe_active = matches!(
            ctx.failsafe_state,
            FailsafeState::Landing | FailsafeState::Landed | FailsafeState::GpsRescue | FailsafeState::Disarmed
        );

        if failsafe_active {
            //log::warn!("FAILSAFE: state {failsafe_state:?}, healthy {rx_healthy}");
            let failsafe_controls_message =
                FailsafeMessage { state: ctx.failsafe_state, active: failsafe_active, disarm };

            ctx.failsafe_controls_message_sender.send(failsafe_controls_message);
        }

        if tick_count.is_multiple_of(100) {
            log::debug!("FAILSAFE: state {0:?}, healthy {rx_healthy}", ctx.failsafe_state);
        }
    }
}
/*
pub const DISARMED: u8 = 0;
pub const IDLE: u8 = 1;
pub const RX_LOSS_DETECTED: u8 = 2;
pub const RX_LOSS_MONITORING: u8 = 3;
pub const RX_LOSS_RECOVERED: u8 = 4;
pub const LANDING: u8 = 5;
pub const LANDED: u8 = 6;
pub const GPS_RESCUE: u8 = 7;
*/

/// Failsafe behavior
/// Condition                           Action
/// Radio healthy                       Normal radio controls
/// Radio lost                          Start loss delay
/// Radio recovers during delay         Return to normal controls
/// Loss delay expires(`DropIt`)        Disarm
/// Loss delay expires(`AutoLanding`)   Enter Landing
/// Loss delay expires(`GpsRescue`)     Enter GPS Rescue
/// Kill selected                       Immediately disarm
/// Landing time expires                Disarm
/// GPS Rescue pilot override Exit rescue according to configured stick threshold
/// Recovery should require continuously valid radio data for `recovery_delay`_deciseconds.
///
/// For `AutoLanding`, the landing state is retained until the landing procedure completes
/// rather than automatically switching back to pilot control.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum FailsafeState {
    #[default]
    Idle,
    RxLossMonitoring,
    RxLossRecovered,
    Landing,
    Landed,
    GpsRescue,
    Disarmed,
}

impl FailsafeState {
    /// Update the failsafe state machine.
    ///
    /// `rx_healthy` must indicate that a recent, valid radio frame
    /// has been received.
    ///
    /// `pilot_override` indicates that the pilot has exceeded the
    /// configured GPS Rescue stick threshold.
    ///
    /// Both inputs are supplied by the surrounding task architecture, not calculated here.
    fn update(
        &mut self,
        timenow_us: u64,
        rx_healthy: bool,
        pilot_override: bool,
        failsafe_handler: &mut FailsafeHandler,
    ) {
        *self = match core::mem::take(self) {
            Self::Idle => {
                if rx_healthy {
                    Self::Idle
                } else {
                    failsafe_handler.loss_started_at_us = Some(timenow_us);
                    failsafe_handler.recovery_started_at_us = None;
                    if failsafe_handler.kill_on_loss {
                        Self::Disarmed
                    } else if failsafe_handler.delay_us == 0 {
                        Self::activate_failsafe(timenow_us, failsafe_handler)
                    } else {
                        Self::RxLossMonitoring
                    }
                }
            }

            Self::RxLossMonitoring => {
                if rx_healthy {
                    let recovery_started_at = *failsafe_handler.recovery_started_at_us.get_or_insert(timenow_us);
                    if timenow_us.saturating_sub(recovery_started_at) >= failsafe_handler.recovery_delay_us {
                        failsafe_handler.loss_started_at_us = None;
                        failsafe_handler.recovery_started_at_us = None;
                        Self::RxLossRecovered
                    } else {
                        Self::RxLossMonitoring
                    }
                } else {
                    failsafe_handler.recovery_started_at_us = None;
                    let loss_started_at = *failsafe_handler.loss_started_at_us.get_or_insert(timenow_us);
                    if timenow_us.saturating_sub(loss_started_at) >= failsafe_handler.delay_us {
                        Self::activate_failsafe(timenow_us, failsafe_handler)
                    } else {
                        Self::RxLossMonitoring
                    }
                }
            }

            Self::RxLossRecovered => {
                if rx_healthy {
                    Self::Idle
                } else {
                    failsafe_handler.loss_started_at_us = Some(timenow_us);
                    Self::RxLossMonitoring
                }
            }

            Self::Landing => {
                if rx_healthy {
                    let recovery_started_at = *failsafe_handler.recovery_started_at_us.get_or_insert(timenow_us);
                    // Ensure a brief recovery will not immediately cancel the landing procedure.
                    if timenow_us.saturating_sub(recovery_started_at) >= failsafe_handler.recovery_delay_us {
                        failsafe_handler.recovery_started_at_us = None;
                        failsafe_handler.landing_started_at_us = None;
                        failsafe_handler.loss_started_at_us = None;
                        Self::RxLossRecovered
                    } else {
                        Self::Landing
                    }
                } else {
                    // Radio signal lost again; reset the recovery timer.
                    failsafe_handler.recovery_started_at_us = None;
                    let landing_started_at = failsafe_handler.landing_started_at_us.unwrap_or(timenow_us);
                    if timenow_us.saturating_sub(landing_started_at) >= failsafe_handler.landing_time_us {
                        Self::Landed
                    } else {
                        Self::Landing
                    }
                }
            }

            Self::GpsRescue => {
                // Only permit pilot override when the radio link has also recovered.
                if rx_healthy && pilot_override { Self::RxLossRecovered } else { Self::GpsRescue }
            }

            Self::Landed => {
                // Terminal state. Explicit reset/reinitialization is required.
                Self::Landed
            }
            Self::Disarmed => {
                // Terminal state. Explicit reset/reinitialization is required.
                Self::Disarmed
            }
        };
    }

    /// Activate the configured failsafe procedure.
    fn activate_failsafe(now_us: u64, failsafe_handler: &mut FailsafeHandler) -> Self {
        failsafe_handler.loss_started_at_us = None;
        failsafe_handler.recovery_started_at_us = None;

        match failsafe_handler.procedure {
            FailsafeProcedure::DropIt => Self::Disarmed,

            FailsafeProcedure::AutoLanding => {
                failsafe_handler.landing_started_at_us = Some(now_us);
                Self::Landing
            }

            FailsafeProcedure::GpsRescue => Self::GpsRescue,
        }
    }
}

pub struct FailsafeHandler {
    procedure: FailsafeProcedure,
    kill_on_loss: bool,
    delay_us: u64,
    recovery_delay_us: u64,
    landing_time_us: u64,
    loss_started_at_us: Option<u64>,
    recovery_started_at_us: Option<u64>,
    landing_started_at_us: Option<u64>,
}

impl FailsafeHandler {
    pub fn new(config: &FailsafeConfig) -> Self {
        let kill_on_loss = matches!(&config.switch_mode, FailsafeSwitchMode::Kill);

        Self {
            procedure: config.procedure,
            kill_on_loss,

            delay_us: u64::from(config.delay_deciseconds) * 100_000,
            recovery_delay_us: u64::from(config.recovery_delay_deciseconds) * 100_000,
            landing_time_us: u64::from(config.landing_time_seconds) * 1_000_000,

            loss_started_at_us: None,
            recovery_started_at_us: None,
            landing_started_at_us: None,
        }
    }
}

#[cfg(test)]
mod test_traits {
    use super::*;

    fn is_full<T: Sized + Send + Sync + Unpin + Copy + Clone + Default + PartialEq>() {}

    #[test]
    fn normal_types() {
        is_full::<FailsafeState>();
        is_full::<FailsafeMessage>();
    }
}

#[cfg(test)]
mod tests {
    use crate::tasks::failsafe;

    use super::*;

    fn test_config(procedure: FailsafeProcedure, switch_mode: FailsafeSwitchMode) -> FailsafeConfig {
        FailsafeConfig {
            throttle_pwm: 1000,
            throttle_low_delay_deciseconds: 10,
            recovery_delay_deciseconds: 2,
            delay_deciseconds: 10,
            landing_time_seconds: 2,
            procedure,
            switch_mode,
            stick_threshold_percent: 20,
        }
    }

    #[test]
    fn healthy_radio_stays_idle() {
        let config = test_config(FailsafeProcedure::DropIt, FailsafeSwitchMode::Stage1);
        let mut handler = FailsafeHandler::new(&config);

        let mut failsafe_state = FailsafeState::Idle;
        failsafe_state.update(0, true, false, &mut handler);
        assert_eq!(failsafe_state, FailsafeState::Idle);
    }

    #[test]
    fn radio_loss_starts_monitoring() {
        let config = test_config(FailsafeProcedure::DropIt, FailsafeSwitchMode::Stage1);
        let mut handler = FailsafeHandler::new(&config);

        let mut failsafe_state = FailsafeState::RxLossMonitoring;
        failsafe_state.update(0, false, false, &mut handler);
        assert_eq!(failsafe_state, FailsafeState::RxLossMonitoring);
    }

    #[test]
    fn drop_it_disarms_after_delay() {
        let config = test_config(FailsafeProcedure::DropIt, FailsafeSwitchMode::Stage1);
        let mut handler = FailsafeHandler::new(&config);

        let mut failsafe_state = FailsafeState::RxLossMonitoring;
        failsafe_state.update(0, false, false, &mut handler);
        assert_eq!(failsafe_state, FailsafeState::RxLossMonitoring);

        let mut failsafe_state = FailsafeState::RxLossMonitoring;
        failsafe_state.update(1_000_000, false, false, &mut handler);
        assert_eq!(failsafe_state, FailsafeState::Disarmed);
    }

    #[test]
    fn radio_recovery_requires_continuous_valid_data() {
        let config = test_config(FailsafeProcedure::DropIt, FailsafeSwitchMode::Stage1);
        let mut handler = FailsafeHandler::new(&config);
        let mut failsafe_state = FailsafeState::Idle;

        failsafe_state.update(0, false, false, &mut handler);

        // Radio returns, but recovery delay has not elapsed.
        failsafe_state.update(500_000, true, false, &mut handler);
        assert_eq!(failsafe_state, FailsafeState::RxLossMonitoring);

        // Radio disappears again. Recovery timer must reset.
        failsafe_state.update(600_000, false, false, &mut handler);
        assert_eq!(failsafe_state, FailsafeState::RxLossMonitoring);

        // Radio returns again.
        failsafe_state.update(700_000, true, false, &mut handler);
        assert_eq!(failsafe_state, FailsafeState::RxLossMonitoring);

        // Recovery delay is 200 ms (199,999 us elapsed).
        failsafe_state.update(899_999, true, false, &mut handler);
        assert_eq!(failsafe_state, FailsafeState::RxLossMonitoring);

        // Recovery delay has now elapsed.
        failsafe_state.update(900_000, true, false, &mut handler);
        assert_eq!(failsafe_state, FailsafeState::RxLossRecovered);

        // Recovery complete.
        failsafe_state.update(900_001, true, false, &mut handler);
        assert_eq!(failsafe_state, FailsafeState::Idle);
    }
    #[test]
    fn kill_disarms_immediately() {
        let config = test_config(FailsafeProcedure::AutoLanding, FailsafeSwitchMode::Kill);
        let mut handler = FailsafeHandler::new(&config);

        let mut failsafe_state = FailsafeState::Idle;
        failsafe_state.update(0, false, false, &mut handler);
        assert_eq!(failsafe_state, FailsafeState::Disarmed);
    }

    #[test]
    fn auto_landing_transitions_to_landed() {
        let config = test_config(FailsafeProcedure::AutoLanding, FailsafeSwitchMode::Stage1);
        let mut handler = FailsafeHandler::new(&config);
        let mut failsafe_state = FailsafeState::Idle;

        failsafe_state.update(0, false, false, &mut handler);

        failsafe_state.update(1_000_000, false, false, &mut handler);
        assert_eq!(failsafe_state, FailsafeState::Landing);

        failsafe_state.update(2_999_999, false, false, &mut handler);
        assert_eq!(failsafe_state, FailsafeState::Landing);

        failsafe_state.update(3_000_000, false, false, &mut handler);
        assert_eq!(failsafe_state, FailsafeState::Landed);
    }

    #[test]
    fn gps_rescue_requires_valid_radio_and_override() {
        let config = test_config(FailsafeProcedure::GpsRescue, FailsafeSwitchMode::Stage1);
        let mut handler = FailsafeHandler::new(&config);

        let mut failsafe_state = FailsafeState::Idle;
        failsafe_state.update(0, false, false, &mut handler);
        failsafe_state.update(1_000_000, false, false, &mut handler);

        failsafe_state.update(1_100_000, false, true, &mut handler);
        assert_eq!(failsafe_state, FailsafeState::GpsRescue);

        failsafe_state.update(1_200_000, true, false, &mut handler);
        assert_eq!(failsafe_state, FailsafeState::GpsRescue);

        failsafe_state.update(1_300_000, true, true, &mut handler);
        assert_eq!(failsafe_state, FailsafeState::RxLossRecovered);

        failsafe_state.update(1_300_001, true, false, &mut handler);
        assert_eq!(failsafe_state, FailsafeState::Idle);
    }

    #[test]
    fn disarmed_state_is_terminal() {
        let config = test_config(FailsafeProcedure::DropIt, FailsafeSwitchMode::Kill);
        let mut handler = FailsafeHandler::new(&config);

        let mut failsafe_state = FailsafeState::Idle;
        failsafe_state.update(0, false, false, &mut handler);

        failsafe_state.update(10_000_000, true, true, &mut handler);
        assert_eq!(failsafe_state, FailsafeState::Disarmed);
    }
}
