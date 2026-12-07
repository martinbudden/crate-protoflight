use embassy_sync::{
    blocking_mutex::raw::CriticalSectionRawMutex,
    pubsub::WaitResult,
    watch::{Receiver, Sender, Watch},
};

use radio_controllers::{Radio, Rates, RatesConfig, RcModes, RxFrame, RxLinkStatus};
use static_cell::StaticCell;

use crate::{
    boards::{RadioUartRx, RadioUartTx},
    config::{
        ConfigItem, ConfigPublisher, ConfigSubscriber, FastConfigPublisher, RxConfig, config_publisher,
        config_subscriber, fast_config_publisher,
    },
    flight::{RcAdjustments, RxMessage},
    tasks::{
        errors::TaskInitError,
        failsafe::{FailsafeSubscriber, failsafe_subscriber},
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

#[cfg(feature = "autopilot")]
use super::autopilot::{AutopilotReceiver, autopilot_receiver};

/// Context for the receiver task.
pub struct RxContext {
    radio: Radio,
    //uart_rx: Option<RadioUartRx>,
    //uart_tx: Option<RadioUartTx>,
    rx_message_sender: RxMessageSender,
    failsafe_subscriber: FailsafeSubscriber,
    config_subscriber: ConfigSubscriber,
    /// To publish in-flight adjustments.
    config_publisher: ConfigPublisher,
    /// To publish in-flight adjustments.
    fast_config_publisher: FastConfigPublisher,
    rc_modes: RcModes,
    rates: Rates,
    rc_adjustments: RcAdjustments,
    buf: [u8; Self::BUF_SIZE],

    #[cfg(feature = "autopilot")]
    autopilot_receiver: AutopilotReceiver,
}

impl RxContext {
    const BUF_SIZE: usize = 128;
}

pub fn init(
    _uart_rx: Option<RadioUartRx>,
    _uart_tx: Option<RadioUartTx>,
    rx_config: RxConfig,
    rates: RatesConfig,
) -> Result<&'static mut RxContext, TaskInitError> {
    let radio = Radio::new(rx_config.serial_rx_provider);
    let ctx = RxContext {
        radio,
        rx_message_sender: rx_message_sender(),
        failsafe_subscriber: failsafe_subscriber()?,
        config_subscriber: config_subscriber()?,
        config_publisher: config_publisher()?,
        fast_config_publisher: fast_config_publisher()?,
        rates: Rates::new(rates),
        rc_modes: RcModes::new().with_mac_arm(),
        rc_adjustments: RcAdjustments::new(),
        buf: [0u8; RxContext::BUF_SIZE],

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
    let mut frame_count: u32 = 0;

    log::info!("          RX: task started");

    loop {
        // Fetch data from UART
        // TODO: add timeout to read_packet in RX task.
        match ctx.read_packet().await {
            Ok(n) => {
                // Process the buffer byte-by-byte
                for &byte in &ctx.buf[..n] {
                    // If a frame completes, process it immediately inside the stream
                    if let Some(rx_frame) = ctx.radio.on_byte_received(byte) {
                        let rx_message = match rx_frame {
                            // Update rc_modes from the rx_frame that has just come in from the radio.
                            RxFrame::ChannelsLinkStatus { mut channels, link_status } => {
                                if link_status == RxLinkStatus::Failsafe {
                                    channels.set_channels_to_failsafe_values();
                                }
                                ctx.rc_modes.update_activated_modes(&channels);
                                Some(RxMessage::new_from(
                                    &channels,
                                    link_status,
                                    &ctx.rates,
                                    &ctx.rc_modes,
                                    frame_count,
                                ))
                            }
                            //RxFrame::LinkStatisticsTx { rssi_dbm, rssi_percent, link_quality, snr } => {},
                            //RxFrame::Battery { voltage, current } => todo!(),
                            //RxFrame::Heartbeat() => todo!(),
                            //RxFrame::Unknown { frame_type } => todo!(),
                            _ => None,
                        };

                        if let Some(WaitResult::Message(failsafe_message)) = ctx.failsafe_subscriber.try_next_message()
                        {
                            // TODO: implement failsafe handling here. For now, we just log it.
                            log::warn!("RX: Failsafe message received: {failsafe_message:?}");
                            _ = failsafe_message;
                        }

                        if let Some(WaitResult::Message(ConfigItem::Rates(rates_config))) =
                            ctx.config_subscriber.try_next_message()
                        {
                            ctx.rates.set(rates_config);
                        }

                        // Note: Ensure this .await does not introduce excessive latency to the UART parser loop
                        ctx.rc_adjustments.process_adjustments(&ctx.config_publisher, &ctx.fast_config_publisher).await;

                        // Send the rx message to the gyro_pid task.
                        #[allow(unused_mut)]
                        if let Some(mut rx_message) = rx_message {
                            #[cfg(feature = "autopilot")]
                            if let Some(autopilot_message) = ctx.autopilot_receiver.try_changed() {
                                use radio_controllers::RcMode;
                                if ctx.rc_modes.is_mode_active(RcMode::AltitudeHold) {
                                    rx_message.rc_controls.throttle_stick =
                                        autopilot_message.rc_controls.throttle_stick;
                                } else if ctx.rc_modes.is_mode_active(RcMode::PositionHold)
                                    || ctx.rc_modes.is_mode_active(RcMode::GpsRescue)
                                    || ctx.rc_modes.is_mode_active(RcMode::Autopilot)
                                {
                                    rx_message.rc_controls = autopilot_message.rc_controls;
                                }
                            }

                            ctx.rx_message_sender.send(rx_message);
                        }

                        if frame_count.is_multiple_of(10) {
                            log::info!("              RX:      frame {frame_count}");
                        }
                        frame_count = frame_count.wrapping_add(1);
                    }
                }
            }
            Err(()) => {
                log::warn!("RX: UART read error");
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
            embassy_time::Timer::after_millis(10).await;
            Ok(0) // No UART on host, so just return 0 bytes read
        }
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
