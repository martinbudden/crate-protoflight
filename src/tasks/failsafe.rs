#![allow(unused)]

use embassy_sync::{
    blocking_mutex::raw::CriticalSectionRawMutex,
    pubsub::{PubSubChannel, Publisher, Subscriber},
    watch::{Receiver, Sender, Watch},
};
use embassy_time::Instant;
use radio_controllers::{RcMode, RxFrame, RxLinkStatus};
use simple_bitset::BitSet64;
use static_cell::StaticCell;

use crate::{
    config::{FailsafeConfig, FailsafeProcedure, FailsafeSwitchMode},
    flight::{RcControls, RxMessage},
    tasks::{
        FailsafeMessage, RxStatusMessage,
        errors::TaskInitError,
        rx::{RxMessageReceiver, RxStatusMessageReceiver, rx_message_receiver, rx_status_message_receiver},
    },
};

static FAILSAFE_CTX: StaticCell<FailsafeContext> = StaticCell::new();

// at least the rx and autopilot are subscribers, possibly also OSD.
const MAX_FAILSAFE_SUBSCRIBER_COUNT: usize = 3;
const FAILSAFE_PUBLISHER_COUNT: usize = 1;
const FAILSAFE_PUB_SUB_CAPACITY: usize = 1; // only keep the last item

/// `PubSubChannel` for handling `failsafe` updates.
static FAILSAFE_PUB_SUB_CHANNEL: PubSubChannel<
    CriticalSectionRawMutex,
    FailsafeMessage,
    FAILSAFE_PUB_SUB_CAPACITY,
    MAX_FAILSAFE_SUBSCRIBER_COUNT,
    FAILSAFE_PUBLISHER_COUNT,
> = PubSubChannel::new();

type FailsafePublisher = Publisher<
    'static,
    CriticalSectionRawMutex,
    FailsafeMessage,
    FAILSAFE_PUB_SUB_CAPACITY,
    MAX_FAILSAFE_SUBSCRIBER_COUNT,
    FAILSAFE_PUBLISHER_COUNT,
>;

#[allow(unused)]
pub type FailsafeSubscriber = Subscriber<
    'static,
    CriticalSectionRawMutex,
    FailsafeMessage,
    FAILSAFE_PUB_SUB_CAPACITY,
    MAX_FAILSAFE_SUBSCRIBER_COUNT,
    FAILSAFE_PUBLISHER_COUNT,
>;

pub fn failsafe_subscriber() -> Result<FailsafeSubscriber, TaskInitError> {
    FAILSAFE_PUB_SUB_CHANNEL.subscriber().map_err(|_| TaskInitError::FailsafeSubscriberFailed)
}

const FAILSAFE_WATCH_COUNT: usize = 1;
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
    failsafe_handler: FailsafeHandler,
    rx_status_message_receiver: RxStatusMessageReceiver,
    failsafe_controls_message_sender: FailsafeMessageSender,

    rx_status_message: RxStatusMessage,

    last_rx_timestamp_us: u64,
    rx_signal_received: bool,
}

pub fn init(config: &FailsafeConfig) -> Result<&'static mut FailsafeContext, TaskInitError> {
    let ctx = FailsafeContext {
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
        let failsafe_state = ctx.failsafe_handler.update(timenow_us, rx_healthy, pilot_override);
        let disarm = matches!(failsafe_state, FailsafeState::Landed | FailsafeState::Disarmed);

        let failsafe_active = matches!(
            failsafe_state,
            FailsafeState::Landing | FailsafeState::Landed | FailsafeState::GpsRescue | FailsafeState::Disarmed
        );

        if failsafe_active {
            //log::warn!("FAILSAFE: state {failsafe_state:?}, healthy {rx_healthy}");
            let failsafe_controls_message = FailsafeMessage { state: failsafe_state, active: failsafe_active, disarm };

            ctx.failsafe_controls_message_sender.send(failsafe_controls_message);
        }

        if tick_count.is_multiple_of(100) {
            log::debug!("FAILSAFE: state {failsafe_state:?}, healthy {rx_healthy}");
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

#[derive(Clone, Copy, Debug, PartialEq)]
struct FailsafeOutput {
    pub state: FailsafeState,
    pub disarm: bool,
}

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
pub struct FailsafeHandler {
    state: FailsafeState,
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
            state: FailsafeState::Idle,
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

impl FailsafeHandler {
    /// Update the failsafe state machine.
    ///
    /// `rx_healthy` must indicate that a recent, valid radio frame
    /// has been received.
    ///
    /// `pilot_override` indicates that the pilot has exceeded the
    /// configured GPS Rescue stick threshold.
    ///
    /// Both inputs are supplied by the surrounding task architecture, not calculated here.
    fn update(&mut self, timenow_us: u64, rx_healthy: bool, pilot_override: bool) -> FailsafeState {
        match self.state {
            FailsafeState::Idle => {
                if !rx_healthy {
                    self.loss_started_at_us = Some(timenow_us);
                    self.recovery_started_at_us = None;
                    if self.kill_on_loss {
                        self.state = FailsafeState::Disarmed;
                    } else if self.delay_us == 0 {
                        self.activate_failsafe(timenow_us);
                    } else {
                        self.state = FailsafeState::RxLossMonitoring;
                    }
                }
            }

            FailsafeState::RxLossMonitoring => {
                if rx_healthy {
                    let recovery_started_at = *self.recovery_started_at_us.get_or_insert(timenow_us);
                    if timenow_us.saturating_sub(recovery_started_at) >= self.recovery_delay_us {
                        self.state = FailsafeState::RxLossRecovered;
                        self.loss_started_at_us = None;
                        self.recovery_started_at_us = None;
                    }
                } else {
                    self.recovery_started_at_us = None;
                    let loss_started_at = self.loss_started_at_us.unwrap_or(timenow_us);
                    if timenow_us.saturating_sub(loss_started_at) >= self.delay_us {
                        self.activate_failsafe(timenow_us);
                    }
                }
            }

            FailsafeState::RxLossRecovered => {
                if rx_healthy {
                    self.state = FailsafeState::Idle;
                } else {
                    self.loss_started_at_us = Some(timenow_us);
                    self.state = FailsafeState::RxLossMonitoring;
                }
            }

            FailsafeState::Landing => {
                let landing_started_at = self.landing_started_at_us.unwrap_or(timenow_us);
                if timenow_us.saturating_sub(landing_started_at) >= self.landing_time_us {
                    self.state = FailsafeState::Landed;
                }
            }

            FailsafeState::GpsRescue => {
                // Only permit pilot override when the radio link has also recovered.
                if rx_healthy && pilot_override {
                    self.state = FailsafeState::RxLossRecovered;
                }
            }

            FailsafeState::Landed | FailsafeState::Disarmed => {
                // Terminal states. Explicit reset/reinitialization is required.
            }
        }

        self.state
    }

    fn activate_failsafe(&mut self, now_us: u64) {
        self.loss_started_at_us = None;
        self.recovery_started_at_us = None;
        self.state = match self.procedure {
            FailsafeProcedure::DropIt => FailsafeState::Disarmed,
            FailsafeProcedure::AutoLanding => {
                self.landing_started_at_us = Some(now_us);
                FailsafeState::Landing
            }
            FailsafeProcedure::GpsRescue => FailsafeState::GpsRescue,
        };
    }

    pub fn state(&self) -> FailsafeState {
        self.state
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

        let output = handler.update(0, true, false);

        assert_eq!(output.state, FailsafeState::Idle);
        assert!(!output.disarm);
    }

    #[test]
    fn radio_loss_starts_monitoring() {
        let config = test_config(FailsafeProcedure::DropIt, FailsafeSwitchMode::Stage1);
        let mut handler = FailsafeHandler::new(&config);

        let output = handler.update(0, false, false);

        assert_eq!(output.state, FailsafeState::RxLossMonitoring);
        assert!(!output.disarm);
    }

    #[test]
    fn drop_it_disarms_after_delay() {
        let config = test_config(FailsafeProcedure::DropIt, FailsafeSwitchMode::Stage1);
        let mut handler = FailsafeHandler::new(&config);

        _ = handler.update(0, false, false);

        let output = handler.update(999_999, false, false);
        assert_eq!(output.state, FailsafeState::RxLossMonitoring);
        assert!(!output.disarm);

        let output = handler.update(1_000_000, false, false);
        assert_eq!(output.state, FailsafeState::Disarmed);
        assert!(output.disarm);
    }

    #[test]
    fn radio_recovery_requires_continuous_valid_data() {
        let config = test_config(FailsafeProcedure::DropIt, FailsafeSwitchMode::Stage1);
        let mut handler = FailsafeHandler::new(&config);

        _ = handler.update(0, false, false);

        // Radio returns, but recovery delay has not elapsed.
        let output = handler.update(500_000, true, false);
        assert_eq!(output.state, FailsafeState::RxLossMonitoring);

        // Radio disappears again. Recovery timer must reset.
        let output = handler.update(600_000, false, false);
        assert_eq!(output.state, FailsafeState::RxLossMonitoring);

        // Radio returns again.
        _ = handler.update(700_000, true, false);

        // Recovery delay is 200 ms.
        let output = handler.update(899_999, true, false);
        assert_eq!(output.state, FailsafeState::RxLossMonitoring);

        let output = handler.update(900_000, true, false);
        assert_eq!(output.state, FailsafeState::RxLossRecovered);

        let output = handler.update(900_001, true, false);
        assert_eq!(output.state, FailsafeState::Idle);
        assert!(!output.disarm);
    }

    #[test]
    fn kill_disarms_immediately() {
        let config = test_config(FailsafeProcedure::AutoLanding, FailsafeSwitchMode::Kill);
        let mut handler = FailsafeHandler::new(&config);

        let output = handler.update(0, false, false);

        assert_eq!(output.state, FailsafeState::Disarmed);
        assert!(output.disarm);
    }

    #[test]
    fn auto_landing_transitions_to_landed() {
        let config = test_config(FailsafeProcedure::AutoLanding, FailsafeSwitchMode::Stage1);
        let mut handler = FailsafeHandler::new(&config);

        _ = handler.update(0, false, false);

        let output = handler.update(1_000_000, false, false);
        assert_eq!(output.state, FailsafeState::Landing);
        assert!(!output.disarm);

        let output = handler.update(2_999_999, false, false);
        assert_eq!(output.state, FailsafeState::Landing);
        assert!(!output.disarm);

        let output = handler.update(3_000_000, false, false);
        assert_eq!(output.state, FailsafeState::Landed);
        assert!(output.disarm);
    }

    #[test]
    fn gps_rescue_requires_valid_radio_and_override() {
        let config = test_config(FailsafeProcedure::GpsRescue, FailsafeSwitchMode::Stage1);
        let mut handler = FailsafeHandler::new(&config);

        _ = handler.update(0, false, false);
        _ = handler.update(1_000_000, false, false);

        let output = handler.update(1_100_000, false, true);
        assert_eq!(output.state, FailsafeState::GpsRescue);

        let output = handler.update(1_200_000, true, false);
        assert_eq!(output.state, FailsafeState::GpsRescue);

        let output = handler.update(1_300_000, true, true);
        assert_eq!(output.state, FailsafeState::RxLossRecovered);

        let output = handler.update(1_300_001, true, false);
        assert_eq!(output.state, FailsafeState::Idle);
    }

    #[test]
    fn disarmed_state_is_terminal() {
        let config = test_config(FailsafeProcedure::DropIt, FailsafeSwitchMode::Kill);
        let mut handler = FailsafeHandler::new(&config);

        _ = handler.update(0, false, false);

        let output = handler.update(10_000_000, true, true);

        assert_eq!(output.state, FailsafeState::Disarmed);
        assert!(output.disarm);
    }
}
