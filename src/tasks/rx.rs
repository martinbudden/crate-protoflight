use embassy_sync::{
    blocking_mutex::raw::CriticalSectionRawMutex,
    pubsub::WaitResult,
    watch::{Receiver, Sender, Watch},
};

use embassy_time::{Duration, with_timeout};
use radio_controllers::{Radio, Rates, RatesConfig, RcModes, RxChannels, RxControlsPwm, RxFrame, RxLinkStatus};
use static_cell::StaticCell;

#[cfg(feature = "autopilot")]
use super::autopilot::{AutopilotReceiver, autopilot_receiver};
use crate::{
    boards::{RadioUartRx, RadioUartTx},
    config::{
        ConfigItem, ConfigPublisher, ConfigSubscriber, FastConfigPublisher, RxConfig, config_publisher,
        config_subscriber, fast_config_publisher,
    },
    flight::{RcAdjustments, RxMessage},
    tasks::{
        FailsafeMessage, FailsafeState, RxStatusMessage,
        errors::TaskInitError,
        failsafe::{FailsafeMessageReceiver, failsafe_message_receiver},
    },
};

static RX_CTX: StaticCell<RxContext> = StaticCell::new();

// Note, we use a `Watch` rather than a `Signal` since the receiver (`gyro_pid` task) uses `try_changed` to see if the value has changed.
const RX_WATCH_COUNT: usize = 5;
static RX_WATCH: Watch<CriticalSectionRawMutex, RxMessage, RX_WATCH_COUNT> = Watch::new();

type RxMessageSender = Sender<'static, CriticalSectionRawMutex, RxMessage, RX_WATCH_COUNT>;
fn rx_message_sender() -> RxMessageSender {
    RX_WATCH.sender()
}

pub type RxMessageReceiver = Receiver<'static, CriticalSectionRawMutex, RxMessage, RX_WATCH_COUNT>;
pub fn rx_message_receiver() -> Result<RxMessageReceiver, TaskInitError> {
    RX_WATCH.receiver().ok_or(TaskInitError::RxWatchCountTooLow)
}

const RX_STATUS_WATCH_COUNT: usize = 1;
static RX_STATUS_WATCH: Watch<CriticalSectionRawMutex, RxStatusMessage, RX_STATUS_WATCH_COUNT> = Watch::new();

type RxStatusMessageSender = Sender<'static, CriticalSectionRawMutex, RxStatusMessage, RX_STATUS_WATCH_COUNT>;
fn rx_status_message_sender() -> RxStatusMessageSender {
    RX_STATUS_WATCH.sender()
}

pub type RxStatusMessageReceiver = Receiver<'static, CriticalSectionRawMutex, RxStatusMessage, RX_STATUS_WATCH_COUNT>;
pub fn rx_status_message_receiver() -> Result<RxStatusMessageReceiver, TaskInitError> {
    RX_STATUS_WATCH.receiver().ok_or(TaskInitError::RxStatusWatchCountTooLow)
}

pub enum RxReadResult {
    Data(usize),
    Timeout,
    Error,
}
/// Context for the receiver task.
pub struct RxContext {
    radio: Radio,
    #[allow(unused)]
    uart_rx: RadioUartRx,
    #[allow(unused)]
    uart_tx: RadioUartTx,
    rx_message_sender: RxMessageSender,
    rx_status_message_sender: RxStatusMessageSender,
    failsafe_message_receiver: FailsafeMessageReceiver,
    config_subscriber: ConfigSubscriber,
    /// To publish in-flight adjustments.
    config_publisher: ConfigPublisher,
    /// To publish in-flight adjustments.
    fast_config_publisher: FastConfigPublisher,
    rc_modes: RcModes,
    rates: Rates,
    rc_adjustments: RcAdjustments,
    buf: [u8; Self::BUF_SIZE],

    // Timestamp of the last valid channel frame.
    _last_rx_timestamp_us: u64,
    failsafe_state: FailsafeState,
    rx_message: RxMessage,
    channels: RxChannels,
    loop_count: u32,
    #[cfg(feature = "autopilot")]
    autopilot_receiver: AutopilotReceiver,
}

impl RxContext {
    const BUF_SIZE: usize = 128;
}

pub fn init(
    uart_rx: Option<RadioUartRx>,
    uart_tx: Option<RadioUartTx>,
    rx_config: RxConfig,
    rates: RatesConfig,
) -> Result<&'static mut RxContext, TaskInitError> {
    let radio = Radio::new(rx_config.serial_rx_provider);
    #[cfg(feature = "host")]
    let (uart_rx, uart_tx) = {
        _ = uart_rx;
        _ = uart_tx;
        ((), ())
    };
    #[cfg(not(feature = "host"))]
    let Some(uart_rx) = uart_rx else {
        log::error!("RX: UART RX not provided");
        return Err(TaskInitError::RxInitFailed);
    };
    #[cfg(not(feature = "host"))]
    let Some(uart_tx) = uart_tx else {
        log::error!("RX: UART TX not provided");
        return Err(TaskInitError::RxInitFailed);
    };

    let ctx = RxContext {
        radio,
        uart_rx,
        uart_tx,
        rx_message_sender: rx_message_sender(),
        rx_status_message_sender: rx_status_message_sender(),
        failsafe_message_receiver: failsafe_message_receiver()?,
        config_subscriber: config_subscriber()?,
        config_publisher: config_publisher()?,
        fast_config_publisher: fast_config_publisher()?,
        rates: Rates::new(rates),
        rc_modes: RcModes::new().with_mac_arm(),
        rc_adjustments: RcAdjustments::new(),
        buf: [0u8; RxContext::BUF_SIZE],
        _last_rx_timestamp_us: 0,
        failsafe_state: FailsafeState::Idle,
        rx_message: RxMessage::new(),
        channels: RxChannels::new(),
        loop_count: 0,
        #[cfg(feature = "autopilot")]
        autopilot_receiver: autopilot_receiver()?,
    };

    Ok(RX_CTX.init(ctx))
}

/// The rx task waits (with a timeout) for a packet from the radio and when one arrives it:
/// 1. Checks for any in-flight adjustments of rates.
/// 2. Updates the control modes using the AUX channel values.
/// 3. Creates a `FlightControl` message from the values in the radio packet.
/// 4. Checks if a `FlightControl` message has arrived from the Autopilot, and processes it.
/// 5. Sends the `FlightControl` message to the `gyro_pid` task.
/// If the timeout expires, then failsafe handling is invoked.
#[embassy_executor::task]
pub async fn run(ctx: &'static mut RxContext) {
    log::info!("              RX: task started");

    loop {
        let mut rx_message_updated = false;

        match ctx.read_packet_with_timeout().await {
            RxReadResult::Data(n) => {
                for &byte in &ctx.buf[..n] {
                    if let Some(rx_frame) = ctx.radio.on_byte_received(byte)
                        && let RxFrame::ChannelsLinkStatus { channels, link_status } = rx_frame
                    {
                        rx_message_updated = true;
                        ctx.channels = channels;
                        //log::info!("RX: channels: {:?}", &channels[..5]);

                        if link_status == RxLinkStatus::Failsafe {
                            ctx.channels.set_channels_to_failsafe_values();
                        }
                        ctx.rc_modes.update_activated_modes(&ctx.channels);

                        let rx_controls_pwm = RxControlsPwm::from(ctx.channels);
                        ctx.rx_message = RxMessage::new_from(
                            rx_controls_pwm,
                            link_status,
                            ctx.failsafe_state,
                            &ctx.rates,
                            &ctx.rc_modes,
                            ctx.loop_count,
                        );
                        //ctx.rx_message.log_rc_controls();

                        // Publish radio status for the failsafe task.
                        ctx.rx_status_message_sender.send(RxStatusMessage {
                            signal_received: true,
                            last_rx_timestamp_us: embassy_time::Instant::now().as_micros(),
                            rc_modes: ctx.rx_message.rc_modes,
                            rx_controls_pwm: ctx.rx_message.rc_controls.rx_controls_pwm,
                            link_status: ctx.rx_message.rc_controls.link_status,
                            rssi: ctx.rx_message.rc_controls.rssi,
                        });
                    }
                }
            }

            RxReadResult::Timeout => {
                // No packet arrived during this interval.
                // Failsafe processing happens below.
            }

            RxReadResult::Error => {
                log::warn!("RX: UART read error");
                // Avoid repeatedly polling a failed UART.
                embassy_time::Timer::after(embassy_time::Duration::from_millis(10)).await;
            }
        }

        if let Some(failsafe_message) = ctx.failsafe_message_receiver.try_changed() {
            ctx.handle_failsafe_message(&failsafe_message);
            ctx.rx_message_sender.send(ctx.rx_message);
        } else if rx_message_updated {
            ctx.rx_message_sender.send(ctx.rx_message);
        }

        // Check if we have had an in-flight rates adjustment.
        if let Some(WaitResult::Message(ConfigItem::Rates(rates_config))) = ctx.config_subscriber.try_next_message() {
            ctx.rates.set(rates_config);
        }

        // Note: Ensure this .await does not introduce excessive latency to the UART parser loop
        // Check for in-flight adjustments
        ctx.rc_adjustments.process_adjustments(&ctx.config_publisher, &ctx.fast_config_publisher).await;

        ctx.loop_count = ctx.loop_count.wrapping_add(1);
        if ctx.loop_count.is_multiple_of(100) {
            log::info!("              RX:loop {0}", ctx.loop_count);
        }
    }
}

impl RxContext {
    fn handle_failsafe_message(&mut self, failsafe_message: &FailsafeMessage) {
        self.failsafe_state = failsafe_message.state;
        self.rx_message.rc_controls.failsafe_state = self.failsafe_state.discriminant();
        match failsafe_message.state {
            FailsafeState::Landing { .. } => {
                log::info!("RX: FS:Landing");
                self.channels.set_channels_to_failsafe_values();
                self.rc_modes.update_activated_modes(&self.channels);
            }
            FailsafeState::Landed => {
                log::info!("RX: FS:Landed");
                self.channels.set_channels_to_failsafe_values();
                self.rc_modes.update_activated_modes(&self.channels);
                // TODO: disarm the motors.
            }
            FailsafeState::GpsRescue { .. } => {
                log::info!("RX: FS:GpsRescue");
                #[cfg(feature = "autopilot")]
                let autopilot_message = self.autopilot_receiver.try_changed();
                #[cfg(not(feature = "autopilot"))]
                let autopilot_message = Option::<RxMessage>::None;
                if let Some(autopilot_message) = autopilot_message {
                    self.rx_message.rc_controls = autopilot_message.rc_controls;
                }
            }
            FailsafeState::Disarmed => {
                log::info!("RX: FS:Disarmed");
                self.channels.set_channels_to_failsafe_values();
                self.rc_modes.update_activated_modes(&self.channels);
                // TODO: disarm the motors.
            }
            _ => {
                log::info!("RX: FS:{:?}", failsafe_message.state);
            }
        }
    }
}

impl RxContext {
    /// Read data from the UART with line-idle/break detection in a target-agnostic way.
    pub async fn read_packet(&mut self) -> Result<usize, ()> {
        #[cfg(any(feature = "rp2040", feature = "rp235xa", feature = "rp235xb"))]
        {
            // embassy_rp returns a Result<usize, ReadToBreakError>
            match self.uart_rx.read_to_break(&mut self.buf).await {
                Ok(n) => Ok(n),
                Err(_) => Err(()), // Map platform errors to a simple generic error
            }
        }

        #[cfg(feature = "stm32")]
        {
            // embassy_stm32 returns a Result<usize, Error> via idle line detection
            match self.uart_rx.read_until_idle(&mut self.buf).await {
                Ok(n) => Ok(n),
                Err(_) => Err(()),
            }
        }
        #[cfg(feature = "esp32s3")]
        {
            embassy_time::Timer::after_millis(10).await;
            Err(())
        }
        #[cfg(feature = "host")]
        {
            const RX_TIMEOUT_MS: u64 = 10;
            const PACKET_SIZE: usize = 26;
            use radio_controllers::CrsfDecoder;

            // AETR
            let aux1 = if self.loop_count < 100 { 1750 } else { 1000 };
            let channels = [1500, 1500, 1000, 1500, aux1, 1890, 512, 1024, 1500, 992, 1234, 45, 2047, 0, 777, 1520];
            let crsf_packet: [u8; PACKET_SIZE] = CrsfDecoder::create_crsf_packet(channels);
            self.buf[..PACKET_SIZE].copy_from_slice(&crsf_packet);

            embassy_time::Timer::after_millis(RX_TIMEOUT_MS).await;
            Ok(PACKET_SIZE)
        }
    }
}

impl RxContext {
    pub async fn read_packet_with_timeout(&mut self) -> RxReadResult {
        const RX_TIMEOUT: Duration = Duration::from_millis(10);

        match with_timeout(RX_TIMEOUT, self.read_packet()).await {
            Ok(Ok(n)) => RxReadResult::Data(n),
            Ok(Err(())) => RxReadResult::Error,
            Err(_) => RxReadResult::Timeout,
        }
    }
}
impl RxContext {
    fn _select_control_source(
        rx_message: RxMessage,
        failsafe_controls_message: Option<FailsafeMessage>,
        autopilot_message: Option<RxMessage>,
        rc_modes: RcModes,
    ) -> RxMessage {
        let mut rx_message = rx_message;
        if let Some(autopilot_message) = autopilot_message {
            use radio_controllers::RcMode;
            if rc_modes.is_mode_active(RcMode::AltitudeHold) {
                rx_message.rc_controls.throttle_stick = autopilot_message.rc_controls.throttle_stick;
            } else if rc_modes.is_mode_active(RcMode::PositionHold)
                || rc_modes.is_mode_active(RcMode::GpsRescue)
                || rc_modes.is_mode_active(RcMode::Autopilot)
            {
                rx_message.rc_controls = autopilot_message.rc_controls;
            }
        }
        let Some(_failsafe_controls_message) = failsafe_controls_message else {
            return rx_message;
        };
        rx_message

        /*match failsafe_controls_message.state {
            FailsafeState::Idle | FailsafeState::RxLossRecovered => rx_message,

            FailsafeState::RxLossMonitoring
            | FailsafeState::Landing
            | FailsafeState::Landed
            | FailsafeState::GpsRescue
            | FailsafeState::Disarmed => rx_message,
        }*/
    }
}
/*// Crucial: This trait enables the partial-read streaming behavior
// that returns a usize count of whatever bytes are currently waiting.
#[cfg(feature = "rp235xa")]
use {
    embassy_time::{Duration, with_timeout},
    embedded_io_async::Read,
    radio_controllers::RxFrame,
};
#[cfg(feature = "rp235xa")]
pub type BufferedRadioUartRx = &'static mut embassy_rp::uart::BufferedUartRx;

#[allow(unused)]
#[cfg(feature = "rp235xa")]
pub async fn ibus_hybrid_dma_task(mut radio: Radio, mut uart_rx: BufferedRadioUartRx) {
    let mut read_buf = [0u8; 64]; // Fits roughly up to two bursts if processing is delayed
    let mut rx_frame = RxFrame::new();

    loop {
        // Wrap the streaming read in a timeout to catch wire disconnects or receiver power loss
        let read_result = with_timeout(Duration::from_millis(50), Read::read(&mut uart_rx, &mut read_buf)).await;

        match read_result {
            // Wakes up as soon as a burst of bytes lands in the ring buffer
            Ok(Ok(bytes_read)) if bytes_read > 0 => {
                // Stream only the newly arrived chunk into the state machine
                for &byte in &read_buf[..bytes_read] {
                    if radio.on_byte_received(byte) {
                        let rx_frame = radio.rx_frame();
                        // Check for radio-link specific loss (receiver is on, transmitter is off)
                        /*if radio.is_receiver_failsafe() {
                            defmt::warn!("Radio link lost! Applying safe fallback.");
                            //active_channels = IBusChannels::safe_fallback();
                            rx_frame = RxFrame::new();
                        } else {
                            // Frame is completely valid and healthy
                            //active_channels = IBusChannels::from_raw(raw_channels);
                            rx_frame = RxFrame::new(); // TODO: create from the raw_channels
                        }*/

                        // Ship the safe or updated channel data to your actuators
                        //process_flight_control(&active_channels);
                    }
                }
            }
            Ok(Err(_uart_err)) => {
                defmt::error!("UART Hardware error occurred. Forcing safe state.");
                //active_channels = IBusChannels::safe_fallback();
                rx_frame = RxFrame::new();
                //process_flight_control(&active_channels);
            }
            Ok(Ok(_)) => {} // Zero bytes read, stay in loop
            Err(_timeout) => {
                // Hard physical disconnect: No bytes arrived at all for 50ms
                defmt::error!("IBUS Wire Signal Lost! Activating Hard Failsafe.");
                //active_channels = IBusChannels::safe_fallback();
                rx_frame = RxFrame::new();
                //process_flight_control(&active_channels);
            }
        }
    }
}
*/
