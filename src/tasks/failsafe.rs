use embassy_sync::{
    blocking_mutex::raw::CriticalSectionRawMutex,
    watch::{Receiver, Sender, Watch},
};
use static_cell::StaticCell;

use crate::{
    config::{FailsafeConfig, FailsafeProcedure},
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
    failsafe_settings: FailsafeSettings,
    rx_status_message_receiver: RxStatusMessageReceiver,
    failsafe_message_sender: FailsafeMessageSender,

    rx_status_message: RxStatusMessage,

    last_rx_timestamp_us: u64,
    rx_signal_received: bool,
}

pub fn init(config: &FailsafeConfig) -> Result<&'static mut FailsafeContext, TaskInitError> {
    let ctx = FailsafeContext {
        failsafe_state: FailsafeState::Idle,
        failsafe_settings: FailsafeSettings::new(config),
        rx_status_message_receiver: rx_status_message_receiver()?,
        failsafe_message_sender: failsafe_message_sender(),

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

    log::info!("        FAILSAFE: task started");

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
        ctx.failsafe_state.update(timenow_us, rx_healthy, pilot_override, &ctx.failsafe_settings);
        let disarm = matches!(ctx.failsafe_state.discriminant(), FailsafeState::LANDED | FailsafeState::DISARMED);

        let failsafe_active = matches!(
            ctx.failsafe_state.discriminant(),
            FailsafeState::LANDING | FailsafeState::LANDED | FailsafeState::GPS_RESCUE | FailsafeState::DISARMED
        );

        if failsafe_active {
            //log::warn!("FAILSAFE: state {failsafe_state:?}, healthy {rx_healthy}");
            let failsafe_message = FailsafeMessage { state: ctx.failsafe_state, active: failsafe_active, disarm };

            ctx.failsafe_message_sender.send(failsafe_message);
        }

        if tick_count.is_multiple_of(100) {
            log::debug!("        FAILSAFE: state {0:?}, healthy {rx_healthy}", ctx.failsafe_state);
        }
    }
}

/// Failsafe behavior
/// Condition                           Action.
///
/// Radio healthy                       Normal radio controls
/// Radio lost                          Start loss delay
/// Radio recovers during delay         Return to normal controls
/// Loss delay expires(`DropIt`)        Disarm
/// Loss delay expires(`AutoLanding`)   Enter Landing
/// Loss delay expires(`GpsRescue`)     Enter GPS Rescue
/// Landing time expires                Enter Landed.
///
/// During both `Landing` and `GpsRescue`, if the radio link has fully recovered,
/// the pilot may override the failsafe procedure and return to normal control.
/// Full recovery requires continuously valid radio data for `recovery_delay` deciseconds.
/// A brief recovery from being is not sufficient to allow return to pilot control.
///
/// Note `GpsRescue` has no termination condition other than pilot override.
/// Other reasons for terminating GPS rescue (eg loss of GPS fix, successful landing, battery low)
/// Are handled outside the failsafe system.
///
/// `RxLossRecovered` is a transient state that allows the surrounding logic to make any actions required when RX loss is recovered.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum FailsafeState {
    #[default]
    Idle,
    RxLossMonitoring {
        // The time when the radio signal was first lost.
        loss_started_at_us: u64,
        recovery_started_at_us: Option<u64>,
    },
    RxLossRecovered,
    Landing {
        landing_started_at_us: u64,
        recovery_started_at_us: Option<u64>,
    },
    Landed,
    GpsRescue {
        recovery_started_at_us: Option<u64>,
    },
    Disarmed,
}

impl FailsafeState {
    const IDLE: u8 = 0;
    const RX_LOSS_MONITORING: u8 = 1;
    const RX_LOSS_RECOVERED: u8 = 2;
    const LANDING: u8 = 3;
    const LANDED: u8 = 4;
    const GPS_RESCUE: u8 = 5;
    const DISARMED: u8 = 6;

    /// Returns the discriminant value of the enum variant, for use in comparisons.
    #[allow(unused)]
    #[must_use]
    pub fn discriminant(&self) -> u8 {
        match self {
            Self::Idle => Self::IDLE,
            Self::RxLossMonitoring { .. } => Self::RX_LOSS_MONITORING,
            Self::RxLossRecovered => Self::RX_LOSS_RECOVERED,
            Self::Landing { .. } => Self::LANDING,
            Self::Landed => Self::LANDED,
            Self::GpsRescue { .. } => Self::GPS_RESCUE,
            Self::Disarmed => Self::DISARMED,
        }
    }
}

impl FailsafeState {
    /// Update the failsafe state machine.
    ///
    /// `rx_healthy` must indicate that a recent, valid radio frame has been received.
    ///
    /// `pilot_override` indicates that the pilot has exceeded the configured pilot override stick threshold.
    ///
    /// Both inputs are supplied by the surrounding task architecture, not calculated here.
    fn update(
        &mut self,
        timenow_us: u64,
        rx_healthy: bool,
        pilot_override: bool,
        failsafe_settings: &FailsafeSettings,
    ) {
        *self = match *self {
            Self::Idle | Self::RxLossRecovered => {
                if rx_healthy {
                    Self::Idle
                } else {
                    Self::begin_rx_loss(timenow_us, failsafe_settings)
                }
            }

            Self::RxLossMonitoring { loss_started_at_us, recovery_started_at_us } => {
                if rx_healthy {
                    let (recovery_started_at_us, recovery_complete) = Self::recovery_complete(
                        recovery_started_at_us,
                        timenow_us,
                        failsafe_settings.recovery_delay_us,
                    );
                    if recovery_complete {
                        Self::RxLossRecovered
                    } else {
                        Self::RxLossMonitoring { loss_started_at_us, recovery_started_at_us }
                    }
                } else if timenow_us.saturating_sub(loss_started_at_us) >= failsafe_settings.delay_us {
                    Self::activate_failsafe(timenow_us, failsafe_settings)
                } else {
                    Self::RxLossMonitoring { loss_started_at_us, recovery_started_at_us: None }
                }
            }

            Self::Landing { landing_started_at_us, recovery_started_at_us } => {
                if rx_healthy {
                    let (recovery_started_at_us, recovery_complete) = Self::recovery_complete(
                        recovery_started_at_us,
                        timenow_us,
                        failsafe_settings.recovery_delay_us,
                    );
                    if pilot_override && recovery_complete {
                        Self::RxLossRecovered
                    } else if timenow_us.saturating_sub(landing_started_at_us) >= failsafe_settings.landing_time_us {
                        Self::Landed
                    } else {
                        Self::Landing { landing_started_at_us, recovery_started_at_us }
                    }
                } else if timenow_us.saturating_sub(landing_started_at_us) >= failsafe_settings.landing_time_us {
                    Self::Landed
                } else {
                    Self::Landing { landing_started_at_us, recovery_started_at_us: None }
                }
            }

            Self::GpsRescue { recovery_started_at_us } => {
                if rx_healthy {
                    let (recovery_started_at_us, recovery_complete) = Self::recovery_complete(
                        recovery_started_at_us,
                        timenow_us,
                        failsafe_settings.recovery_delay_us,
                    );
                    if pilot_override && recovery_complete {
                        Self::RxLossRecovered
                    } else {
                        Self::GpsRescue { recovery_started_at_us }
                    }
                } else {
                    Self::GpsRescue { recovery_started_at_us: None }
                }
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

    fn begin_rx_loss(timenow_us: u64, failsafe_settings: &FailsafeSettings) -> Self {
        if failsafe_settings.delay_us == 0 {
            Self::activate_failsafe(timenow_us, failsafe_settings)
        } else {
            Self::RxLossMonitoring { loss_started_at_us: timenow_us, recovery_started_at_us: None }
        }
    }
    /// Activate the configured failsafe procedure.
    fn activate_failsafe(timenow_us: u64, failsafe_settings: &FailsafeSettings) -> Self {
        match failsafe_settings.procedure {
            FailsafeProcedure::DropIt => Self::Disarmed,
            FailsafeProcedure::AutoLanding => {
                let landing_started_at_us = timenow_us;
                Self::Landing { landing_started_at_us, recovery_started_at_us: None }
            }
            FailsafeProcedure::GpsRescue => Self::GpsRescue { recovery_started_at_us: None },
        }
    }
    fn recovery_complete(
        recovery_started_at_us: Option<u64>,
        timenow_us: u64,
        recovery_delay_us: u64,
    ) -> (Option<u64>, bool) {
        let recovery_started_at_us = recovery_started_at_us.unwrap_or(timenow_us);

        let complete = timenow_us.saturating_sub(recovery_started_at_us) >= recovery_delay_us;

        (Some(recovery_started_at_us), complete)
    }
}

pub struct FailsafeSettings {
    procedure: FailsafeProcedure,
    delay_us: u64,
    recovery_delay_us: u64,
    landing_time_us: u64,
}

impl FailsafeSettings {
    pub fn new(config: &FailsafeConfig) -> Self {
        Self {
            procedure: config.procedure,

            delay_us: u64::from(config.delay_deciseconds) * 100_000,
            recovery_delay_us: u64::from(config.recovery_delay_deciseconds) * 100_000,
            landing_time_us: u64::from(config.landing_time_seconds) * 1_000_000,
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
    use super::*;
    use crate::config::FailsafeSwitchMode;

    fn test_config(procedure: FailsafeProcedure) -> FailsafeConfig {
        FailsafeConfig {
            throttle_pwm: 1000,
            throttle_low_delay_deciseconds: 10,
            recovery_delay_deciseconds: 2,
            delay_deciseconds: 10,
            landing_time_seconds: 2,
            procedure,
            switch_mode: FailsafeSwitchMode::Stage1,
            stick_threshold_percent: 20,
        }
    }

    #[test]
    fn healthy_radio_stays_idle() {
        let config = test_config(FailsafeProcedure::DropIt);
        let mut handler = FailsafeSettings::new(&config);

        let mut failsafe_state = FailsafeState::Idle;
        failsafe_state.update(0, true, false, &mut handler);
        assert_eq!(failsafe_state.discriminant(), FailsafeState::IDLE);
    }

    #[test]
    fn radio_loss_starts_monitoring() {
        let config = test_config(FailsafeProcedure::DropIt);
        let mut handler = FailsafeSettings::new(&config);

        let mut failsafe_state =
            FailsafeState::RxLossMonitoring { loss_started_at_us: 0, recovery_started_at_us: None };
        failsafe_state.update(0, false, false, &mut handler);
        assert_eq!(failsafe_state.discriminant(), FailsafeState::RX_LOSS_MONITORING);
    }

    #[test]
    fn drop_it_disarms_after_delay() {
        let config = test_config(FailsafeProcedure::DropIt);
        let mut handler = FailsafeSettings::new(&config);

        let mut failsafe_state =
            FailsafeState::RxLossMonitoring { loss_started_at_us: 0, recovery_started_at_us: None };
        failsafe_state.update(0, false, false, &mut handler);
        assert_eq!(failsafe_state.discriminant(), FailsafeState::RX_LOSS_MONITORING);

        let mut failsafe_state =
            FailsafeState::RxLossMonitoring { loss_started_at_us: 0, recovery_started_at_us: None };
        failsafe_state.update(1_000_000, false, false, &mut handler);
        assert_eq!(failsafe_state.discriminant(), FailsafeState::DISARMED);
    }

    #[test]
    fn radio_recovery_requires_continuous_valid_data() {
        let config = test_config(FailsafeProcedure::DropIt);
        let mut handler = FailsafeSettings::new(&config);
        let mut failsafe_state = FailsafeState::Idle;

        failsafe_state.update(0, false, false, &mut handler);

        // Radio returns, but recovery delay has not elapsed.
        failsafe_state.update(500_000, true, false, &mut handler);
        assert_eq!(failsafe_state.discriminant(), FailsafeState::RX_LOSS_MONITORING);

        // Radio disappears again. Recovery timer must reset.
        failsafe_state.update(600_000, false, false, &mut handler);
        assert_eq!(failsafe_state.discriminant(), FailsafeState::RX_LOSS_MONITORING);

        // Radio returns again.
        failsafe_state.update(700_000, true, false, &mut handler);
        assert_eq!(failsafe_state.discriminant(), FailsafeState::RX_LOSS_MONITORING);

        // Recovery delay is 200 ms (199,999 us elapsed).
        failsafe_state.update(899_999, true, false, &mut handler);
        assert_eq!(failsafe_state.discriminant(), FailsafeState::RX_LOSS_MONITORING);

        // Recovery delay has now elapsed.
        failsafe_state.update(900_000, true, false, &mut handler);
        assert_eq!(failsafe_state.discriminant(), FailsafeState::RX_LOSS_RECOVERED);

        // Recovery complete.
        failsafe_state.update(900_001, true, false, &mut handler);
        assert_eq!(failsafe_state.discriminant(), FailsafeState::IDLE);
    }

    #[test]
    fn auto_landing_transitions_to_landed() {
        let config = test_config(FailsafeProcedure::AutoLanding);
        let mut handler = FailsafeSettings::new(&config);
        let mut failsafe_state = FailsafeState::Idle;

        failsafe_state.update(0, false, false, &mut handler);

        failsafe_state.update(1_000_000, false, false, &mut handler);
        assert_eq!(failsafe_state.discriminant(), FailsafeState::LANDING);

        failsafe_state.update(2_999_999, false, false, &mut handler);
        assert_eq!(failsafe_state.discriminant(), FailsafeState::LANDING);

        failsafe_state.update(3_000_000, false, false, &mut handler);
        assert_eq!(failsafe_state.discriminant(), FailsafeState::LANDED);
    }

    #[test]
    fn gps_rescue_requires_valid_radio_and_override() {
        let config = test_config(FailsafeProcedure::GpsRescue);
        let mut handler = FailsafeSettings::new(&config);

        let mut failsafe_state = FailsafeState::Idle;
        failsafe_state.update(0, false, false, &mut handler);
        failsafe_state.update(1_000_000, false, false, &mut handler);

        failsafe_state.update(1_100_000, false, true, &mut handler);
        assert_eq!(failsafe_state.discriminant(), FailsafeState::GPS_RESCUE);

        failsafe_state.update(1_200_000, true, false, &mut handler);
        assert_eq!(failsafe_state.discriminant(), FailsafeState::GPS_RESCUE);

        failsafe_state.update(1_300_000, true, true, &mut handler);
        assert_eq!(failsafe_state.discriminant(), FailsafeState::RX_LOSS_RECOVERED);

        failsafe_state.update(1_300_001, true, false, &mut handler);
        assert_eq!(failsafe_state.discriminant(), FailsafeState::IDLE);
    }

    #[test]
    fn disarmed_state_is_terminal() {
        let config = test_config(FailsafeProcedure::DropIt);
        let mut handler = FailsafeSettings::new(&config);

        let mut failsafe_state = FailsafeState::Idle;
        failsafe_state.update(0, false, false, &mut handler);

        failsafe_state.update(10_000_000, false, true, &mut handler);
        assert_eq!(failsafe_state.discriminant(), FailsafeState::DISARMED);
    }
}
