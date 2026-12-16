#![cfg(feature = "blackbox")]

use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, channel::Channel, pubsub::WaitResult};

use blackbox_logger::{
    Blackbox, BlackboxDateTime, BlackboxMainData, BlackboxSlowData, BlackboxSysInfo, LoggerState, SliceEncoder,
};

use crate::{
    config::GlobalConfig,
    tasks::{
        GyroPidMessage, SetpointMessage,
        errors::TaskInitError,
        gyro_pid::{GyroPidReceiver, SetpointReceiver, gyro_pid_receiver, setpoint_receiver},
    },
};

#[cfg(feature = "barometer")]
use crate::tasks::barometer::{BarometerSubscriber, barometer_subscriber};

#[cfg(feature = "battery")]
use crate::tasks::battery::{BatterySubscriber, battery_subscriber};

#[cfg(feature = "debug")]
use crate::tasks::GLOBAL_DEBUG;

#[cfg(feature = "gps")]
use {
    crate::{
        gps::GpsSolution,
        tasks::{
            GpsMessage,
            gps::{GpsSubscriber, gps_subscriber},
        },
    },
    blackbox_logger::BlackboxGpsData,
};

static BLACKBOX_ENCODER_CTX: static_cell::StaticCell<BlackboxEncoderContext> = static_cell::StaticCell::new();

#[rustfmt::skip]
pub struct BlackboxEncoderContext {
    gyro_pid_receiver: GyroPidReceiver,
    setpoint_receiver: SetpointReceiver,
    #[cfg(feature = "barometer")] barometer_subscriber: BarometerSubscriber,
    #[cfg(feature = "battery")] battery_subscriber: BatterySubscriber,
    #[cfg(feature = "gps")] gps_subscriber: GpsSubscriber,
    blackbox: Blackbox,
    main_data: BlackboxMainData,
    buffer: [u8; BlackboxEncoderContext::BUFFER_CAPACITY],
    overflow_counter: u32,
}

impl BlackboxEncoderContext {
    // Set the buffer capacity for the largest possible blackbox buffer returned by Blackbox `update`.
    const BUFFER_CAPACITY: usize = Blackbox::MAX_UPDATE_SIZE;
    const ACC_1G: u16 = 4096;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BlackboxWriteMessage {
    Data(BlackboxWriteBlock),
    Flush,
}

// This task typically runs on a denominator of the gyro_sample_rate, with the denominator set to give blackbox task rate of approximately 1000 Hz.
// So if the gyro_sample_rate is 8000, then the denominator would typically be 8, to give a sample rate of 1000 Hz.
const BLACKBOX_WRITE_QUEUE_COUNT: usize = 256;
pub static BLACKBOX_WRITE_QUEUE: Channel<CriticalSectionRawMutex, BlackboxWriteMessage, BLACKBOX_WRITE_QUEUE_COUNT> =
    Channel::new();

pub fn init(
    config: &GlobalConfig,
    gyro_sample_rate_hz: u32,
) -> Result<&'static mut BlackboxEncoderContext, TaskInitError> {
    // Temporary changes to blackbox config for debugging.
    use blackbox_logger::FieldSelect;
    let mut blackbox_config = config.blackbox;
    blackbox_config.fields_disabled_mask = FieldSelect::PID_STERM_ROLL
        | FieldSelect::PID_STERM_PITCH
        | FieldSelect::PID_STERM_YAW
        | FieldSelect::PID_KTERM
        //| FieldSelect::PID
        | FieldSelect::RSSI
        //| FieldSelect::SETPOINT
        //| FieldSelect::GYRO_UNFILTERED
        //| FieldSelect::MOTOR_RPM
        | FieldSelect::BATTERY_VOLTAGE
        | FieldSelect::BATTERY_CURRENT
        | FieldSelect::BAROMETER
        | FieldSelect::RANGEFINDER
        | FieldSelect::ATTITUDE
        //| FieldSelect::ACCELEROMETER
        //| FieldSelect::GYRO
        //| FieldSelect::RC_COMMANDS
        //| FieldSelect::MOTOR
        | FieldSelect::MAGNETOMETER;
    //config.huffman_compress = true;

    let battery_profile = &config.battery_profiles[config.system.active_battery_profile as usize];
    // IEEE-754 single-precision floating-point representation of 1.0.
    let gyro_scale: u32 = 1.0_f32.to_bits();

    // Derive blackbox SysInfo from config.
    let sys_info = BlackboxSysInfo {
        features: config.features.flags(),
        gyro_scale,
        looptime_us: 1_000_000 / gyro_sample_rate_hz, // 125us = 8kHz gyro/pid loop
        gyro_sync_denom: 1,                           // this is hardcoded to 1.
        pid_process_denom: u16::from(config.pid_process.pid_process_denom),
        acc_1g: BlackboxEncoderContext::ACC_1G,
        vbat_scale: u16::from(config.voltage_sensor_adc.scale),
        vbat_min_cell_voltage: battery_profile.min_cell_voltage_v_x100,
        vbat_warning_cell_voltage: battery_profile.warning_cell_voltage_v_x100,
        vbat_max_cell_voltage: battery_profile.max_cell_voltage_v_x100,
        current_sensor_scale: config.current_sensor_adc.scale,
        current_sensor_offset: config.current_sensor_adc.offset_ma,
        date_time: BlackboxDateTime::new(),
        motor_pole_count: config.motor.motor_pole_count,
        motor_max_throttle: config.motor.max_throttle,
        motor_kv: config.motor.kv,
        // TODO: set blackbox motor outputs, currently hardcoded to Dshot values.
        motor_output_min: 48,
        motor_output_max: 2047,
    };

    // NRVO (Named Return Value Optimization) ensures blackbox is created in place and not copied.
    let mut blackbox = Blackbox::new(blackbox_config, sys_info);
    blackbox.init();

    #[rustfmt::skip]
    let ctx = BlackboxEncoderContext {
        gyro_pid_receiver: gyro_pid_receiver()?,
        setpoint_receiver: setpoint_receiver()?,
        #[cfg(feature = "barometer")] barometer_subscriber: barometer_subscriber()?,
        #[cfg(feature = "battery")] battery_subscriber: battery_subscriber()?,
        #[cfg(feature = "gps")] gps_subscriber: gps_subscriber()?,
        blackbox,
        main_data: BlackboxMainData::new(),
        buffer: [0u8; BlackboxEncoderContext::BUFFER_CAPACITY],
        overflow_counter: 0,
    };
    Ok(BLACKBOX_ENCODER_CTX.init(ctx))
}

/// Blackbox encoder and writer tasks.
/// The Blackbox encoder runs at realtime priority.
/// The Blackbox writer task runs at background priority.
/// The responsibilities are as below:
///
///```text
/// REALTIME PRIORITY                   BACKGROUND PRIORITY
///
/// Blackbox Encoder Task
///    │
///    │ produces ~40 byte frame
///    │ frames of up to 64 bytes go in single message
///    | larger frames are split into several messages
///    ▼
/// `BlackboxWriteMessage`
///    │
///    │ copy/move into Channel
///    ▼
/// ┌─────────────────────────────────────────────┐
/// │ Blackbox Write Channel:                     │
/// | 256 × `BlackboxWriteMessage`s               │
/// │ Channel contains messages of varying sizes  │
/// │ Each message is ~40 bytes, eg:              │
/// │ [40] [25] [27] [64] [12] ...                │
/// └──────────────────────────────────────────┬──┘
///                                            │
///                                            ▼
///                                     Blackbox Writer Task
///                                            │
///                                            ▼
///                                     remove messages
///                                     batch into 512-byte sectors
///                                            │
///                                            ▼
///                                     512-byte sector
///                                            │
///                                            ▼
///                                     write to
///                                     SD card or Flash
/// ```
#[embassy_executor::task]
pub async fn run(ctx: &'static mut BlackboxEncoderContext) {
    log::info!("BLACKBOX: task started");
    let mut loop_count: u32 = 0;

    // Write the Blackbox log file header by using `blackbox.update` to step through the blackbox state machine
    // until the state is `LoggerState::HeaderWritten`.
    #[cfg(feature = "debug")]
    ctx.blackbox.start_logging(u16::from(GLOBAL_DEBUG.mode()));
    #[cfg(not(feature = "debug"))]
    ctx.blackbox.start_logging(0);

    while ctx.blackbox.state() != LoggerState::HeaderWritten {
        let time_us = embassy_time::Instant::now().as_micros();
        let len = ctx.blackbox.update(&mut SliceEncoder::new(&mut ctx.buffer), time_us);
        debug_assert!(len <= ctx.buffer.len());
        let overflow = BlackboxWriteBlock::send_data_to_blackbox_writer_task(&ctx.buffer[..len]);
        if overflow {
            // if we get an overflow when writing the header then we cannot proceed, so log error and return.
            log::error!("BLACKBOX: overflow while writing header");
            return;
        }
        //log::info!("BLACKBOX:  hdr {loop_count},{len}");
        loop_count = loop_count.wrapping_add(1);
    }
    //BlackboxWriteBlock::send_flush_command().await;
    log::info!("BLACKBOX: header written {loop_count}");

    loop_count = 0;
    loop {
        // blocking
        let gyro_pid_msg = ctx.gyro_pid_receiver.changed().await;
        set_main_data_from_gyro_pid_message(&mut ctx.main_data, gyro_pid_msg);
        let time_us = gyro_pid_msg.time_us;

        // non-blocking
        // Note, setpoint_message is sent using a WATCH, so it is a "single slot" message which contains the latest setpoint.
        #[allow(clippy::cast_possible_truncation)]
        if let Some(setpoint_message) = ctx.setpoint_receiver.try_get() {
            // If we have a new `setpoint_message` then update blackbox slow data and blackbox main data using that message.
            const SETPOINT_SCALE: f32 = 1000.0;
            //log::info!("BLACKBOX: setpoint message received");

            let armed = setpoint_message.rc_modes.test(radio_controllers::RcMode::ARM);
            let mut slow_data = slow_data_from(setpoint_message);
            slow_data.set_armed(armed);
            slow_data.set_blackbox_active(armed);
            ctx.blackbox.set_slow_data(slow_data);

            let setpoints = setpoint_message.setpoints;
            //log::info!("BLACKBOX setpoints: {setpoints:?}");
            ctx.main_data.pid_s = setpoint_message.pid_errors_s.map(|x| x as i32);
            ctx.main_data.pid_k = setpoint_message.pid_errors_k.map(|x| x as i32);
            let rx_controls_pwm = setpoint_message.rx_controls_pwm;
            ctx.main_data.rc_commands =
                [rx_controls_pwm.roll, rx_controls_pwm.pitch, rx_controls_pwm.yaw, rx_controls_pwm.throttle];
            ctx.main_data.setpoints = [
                (setpoints[0] * SETPOINT_SCALE) as i16,
                (setpoints[1] * SETPOINT_SCALE) as i16,
                (setpoints[2] * SETPOINT_SCALE) as i16,
                (setpoints[3] * SETPOINT_SCALE) as i16,
            ];
            #[cfg(feature = "dshot_telemetry")]
            {
                ctx.main_data.erpm_d2 = setpoint_message.motor_rpm_d2;
            }
            #[cfg(feature = "servos")]
            {
                ctx.main_data.servos = setpoint_message.servos;
            }
            // Debug is slowly changing, so only update it when we get a setpoint message.
            #[cfg(feature = "debug")]
            {
                ctx.main_data.debug = crate::tasks::GLOBAL_DEBUG.values();
            }
        }

        #[cfg(feature = "barometer")]
        if let Some(wait_result) = ctx.barometer_subscriber.try_next_message()
            && let WaitResult::Message(barometer_message) = wait_result
        {
            ctx.main_data.barometer_altitude = barometer_message.altitude_m_i32;
        }

        #[allow(clippy::cast_possible_truncation)]
        #[cfg(feature = "battery")]
        if let Some(wait_result) = ctx.battery_subscriber.try_next_message()
            && let WaitResult::Message(battery_message) = wait_result
        {
            ctx.main_data.battery_voltage = battery_message.voltage.unfiltered_x100;
            ctx.main_data.battery_current = battery_message.current.amperage_latest_x100 as i16;
        }

        #[cfg(feature = "gps")]
        if let Some(wait_result) = ctx.gps_subscriber.try_next_message()
            && let WaitResult::Message(gps_message) = wait_result
            && let GpsMessage::Solution(gps_solution) = gps_message
        {
            let gps_data = gps_data_from(gps_solution);
            ctx.blackbox.set_gps_data(gps_data);
        }

        //log::info!("BLACKBOX: state {}", ctx.blackbox.state().discriminant());
        ctx.blackbox.set_main_data(&ctx.main_data);
        let len = ctx.blackbox.update(&mut SliceEncoder::new(&mut ctx.buffer), time_us);

        // If a blackbox frame was written to the ctx buffer, then send it to the Blackbox writer task.
        if len > 0 {
            debug_assert!(len <= ctx.buffer.len());
            //log::info!("BLACKBOX: len {len}");
            let overflow = BlackboxWriteBlock::send_data_to_blackbox_writer_task(&ctx.buffer[..len]);
            if overflow {
                // We have had an overflow, so we may have dropped P-frames,
                // so force the blackbox logger to write an I-frame (keyframe) the next time around to re-synchronize.
                ctx.blackbox.force_log_i_frame();
                ctx.overflow_counter = ctx.overflow_counter.wrapping_add(1);
            }
        }

        if loop_count.is_multiple_of(100) {
            log::info!("BLACKBOXe:loop {loop_count},{len},{0},{1}", ctx.overflow_counter, ctx.blackbox.is_active());
        }
        loop_count = loop_count.wrapping_add(1);
    }
}

#[allow(clippy::cast_possible_truncation)]
#[inline]
pub fn set_main_data_from_gyro_pid_message(main_data: &mut BlackboxMainData, gyro_pid_msg: GyroPidMessage) {
    const TO_I16: f32 = i16::MAX as f32;
    const MOTOR_SCALE: f32 = 1000.0;
    // TODO: check Blackbox PID scale value.
    const PID_SCALE: f32 = 1000.0;

    main_data.time_us = gyro_pid_msg.time_us;
    main_data.pid_p = gyro_pid_msg.pid_errors_p.map(|x| (x * PID_SCALE) as i32);
    main_data.pid_i = gyro_pid_msg.pid_errors_i.map(|x| (x * PID_SCALE) as i32);
    // Note D-term for yaw axis is hardcoded as zero, since yaw axis does not use D-term.
    main_data.pid_d =
        [(gyro_pid_msg.pid_errors_d[0] * PID_SCALE) as i32, (gyro_pid_msg.pid_errors_d[1] * PID_SCALE) as i32, 0];

    main_data.gyro = (gyro_pid_msg.gyro_rps.to_degrees()).into();
    main_data.gyro_unfiltered = (gyro_pid_msg.gyro_unfiltered_rps.to_degrees()).into();
    main_data.acc = (gyro_pid_msg.acc_mps2.mps2_to_g() * f32::from(BlackboxEncoderContext::ACC_1G)).into();

    main_data.orientation = if gyro_pid_msg.orientation.q().w > 0.0 {
        [
            (gyro_pid_msg.orientation.q().x * TO_I16) as i16,
            (gyro_pid_msg.orientation.q().y * TO_I16) as i16,
            (gyro_pid_msg.orientation.q().z * TO_I16) as i16,
        ]
    } else {
        [
            (-gyro_pid_msg.orientation.q().x * TO_I16) as i16,
            (-gyro_pid_msg.orientation.q().y * TO_I16) as i16,
            (-gyro_pid_msg.orientation.q().z * TO_I16) as i16,
        ]
    };

    main_data.motor = [
        (gyro_pid_msg.motor_commands.x * MOTOR_SCALE) as i16,
        (gyro_pid_msg.motor_commands.y * MOTOR_SCALE) as i16,
        (gyro_pid_msg.motor_commands.z * MOTOR_SCALE) as i16,
        (gyro_pid_msg.motor_commands.t * MOTOR_SCALE) as i16,
    ];
}

#[inline]
pub fn slow_data_from(setpoint_message: SetpointMessage) -> BlackboxSlowData {
    BlackboxSlowData {
        flight_mode_flags: setpoint_message.rc_modes.bits_0_31(),
        gps_state_flags: setpoint_message.gps_state_flags,
        failsafe_phase: setpoint_message.failsafe_phase,
        rx_signal_received: setpoint_message.rx_signal_received,
        rx_flight_channel_is_valid: setpoint_message.rx_flight_channel_is_valid,
    }
}

#[cfg(feature = "gps")]
#[inline]
pub fn gps_data_from(gps: GpsSolution) -> BlackboxGpsData {
    BlackboxGpsData {
        time_of_week_ms: gps.time_of_week_ms,
        interval_ms: 0,
        longitude_degrees_x1e7: gps.longitude_degrees_x1e7,
        latitude_degrees_x1e7: gps.latitude_degrees_x1e7,
        altitude_cm: gps.altitude_cm,
        velocity_north_cmps: gps.velocity_north_cmps,
        velocity_east_cmps: gps.velocity_east_cmps,
        velocity_down_cmps: gps.velocity_down_cmps,
        speed3d_cmps: gps.speed3d_cmps,
        ground_speed_cmps: gps.ground_speed_cmps,
        ground_course_degrees_x10: gps.heading_deci_degrees,
        satellite_count: gps.satellite_count,
    }
}

/// A fixed-size message container used to send blackbox frames from this task to the `blackbox_writer` task.
/// The buffer capacity to a size larger than the maximum possible blackbox frame length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlackboxWriteBlock {
    pub frame: [u8; Self::CAPACITY],
    pub len: usize,
}

impl Default for BlackboxWriteBlock {
    fn default() -> Self {
        Self::new(0)
    }
}

impl BlackboxWriteBlock {
    pub const CAPACITY: usize = 64;

    #[inline]
    pub const fn new(len: usize) -> Self {
        Self { frame: [0u8; Self::CAPACITY], len }
    }

    #[inline]
    pub fn from_chunk(slice: &[u8]) -> Self {
        // Enforce the size boundary strictly using compile-time constants
        let copy_len = slice.len().min(Self::CAPACITY);
        let mut block = Self::new(copy_len);
        block.frame[..copy_len].copy_from_slice(&slice[..copy_len]);
        block
    }

    /// Returns true if there has been an overflow.
    #[inline]
    pub fn send_data_to_blackbox_writer_task(data: &[u8]) -> bool {
        //log::info!("BLACKBOX: sending data{:?}", data.len());
        // Split the data into chunks of size <= Self::CAPACITY.
        // Typically a frame will fit in one chunk.
        for chunk in data.chunks(Self::CAPACITY) {
            let block = Self::from_chunk(chunk);
            let message = BlackboxWriteMessage::Data(block);

            // We use non-blocking `try_send` here.
            // So if the `BLACKBOX_WRITE_QUEUE` is full the task won't stall.
            // Instead the chunk is just dropped.
            if let Err(_overflow) = BLACKBOX_WRITE_QUEUE.try_send(message) {
                log::error!("BLACKBOX: FIFO queue full! Dropped a logging chunk.");
                return true;
            }
        }
        false
    }

    #[allow(unused)]
    #[inline]
    pub async fn send_flush_command() {
        log::info!("BLACKBOX: flushing queue");
        BLACKBOX_WRITE_QUEUE.send(BlackboxWriteMessage::Flush).await;
    }
}

#[cfg(test)]
mod test_traits {
    use super::*;

    fn is_full<T: Sized + Send + Sync + Unpin + Copy + Clone + Default + PartialEq>() {}
    fn is_full_no_default<T: Sized + Send + Sync + Unpin + Copy + Clone + PartialEq>() {}

    #[test]
    fn normal_types() {
        is_full_no_default::<BlackboxWriteMessage>();
        is_full::<BlackboxWriteBlock>();
    }
}
