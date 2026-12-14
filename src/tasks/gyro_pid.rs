use embassy_sync::{
    blocking_mutex::raw::CriticalSectionRawMutex,
    pubsub::WaitResult,
    watch::{Receiver, Sender, Watch},
};

use embassy_time::Instant;
use static_cell::StaticCell;

use imu_sensors::{AccSensitivity, AccUnits, GyroSensitivity, GyroUnits, Imu, ImuDevice, ImuError};
use motor_mixers::MotorMixerMessage;
use sensor_fusion::{MadgwickFilterf32, SensorFusion};
use simple_bitset::BitSet64;
#[cfg(feature = "autopilot")]
use {crate::tasks::ImuIntegralMessage, embassy_sync::signal::Signal, sensor_fusion::ImuIntegrator};

use crate::{
    boards::targets::BoardImu,
    config::{FastConfigSubscriber, fast_config_subscriber},
    flight::{FilterAccGyro, FlightController, ImuFilterBank, ImuFilterBankConfig, VehicleControl},
    tasks::{
        GyroPidMessage, RcControls, SetpointMessage,
        errors::TaskInitError,
        motor_mixer::MOTOR_MIXER_SIGNAL,
        rx::{RxMessageReceiver, rx_message_receiver},
    },
};

#[cfg(feature = "gps")]
use crate::tasks::gps::GPS_YAW_HEADING_SIGNAL;

// The gyro_pid watch has three clients: the blackbox, the autopilot, and the OSD.
const GYRO_PID_WATCH_COUNT: usize = 3;
// Watch<Mutex, DataType, MaxReceivers>
static GYRO_PID_WATCH: Watch<CriticalSectionRawMutex, GyroPidMessage, GYRO_PID_WATCH_COUNT> = Watch::new();

// Type aliases make the function signatures much easier to read.
type GyroPidSender = Sender<'static, CriticalSectionRawMutex, GyroPidMessage, GYRO_PID_WATCH_COUNT>;
pub fn gyro_pid_sender() -> GyroPidSender {
    GYRO_PID_WATCH.sender()
}

pub type GyroPidReceiver = Receiver<'static, CriticalSectionRawMutex, GyroPidMessage, GYRO_PID_WATCH_COUNT>;
#[allow(unused)]
pub fn gyro_pid_receiver() -> Result<GyroPidReceiver, TaskInitError> {
    GYRO_PID_WATCH.receiver().ok_or(TaskInitError::GyroPidWatchCountTooLow)
}

// --- IMU_INTEGRAL_SIGNAL ---
// Triggers Autopilot, used by Autopilot Kalman filter
// no watch count, since a signal can only have one watcher.
#[cfg(feature = "autopilot")]
pub static IMU_INTEGRAL_SIGNAL: Signal<CriticalSectionRawMutex, ImuIntegralMessage> = Signal::new();

const SETPOINT_WATCH_COUNT: usize = 3;
static SETPOINT_WATCH: Watch<CriticalSectionRawMutex, SetpointMessage, SETPOINT_WATCH_COUNT> = Watch::new();

type SetpointSender = Sender<'static, CriticalSectionRawMutex, SetpointMessage, SETPOINT_WATCH_COUNT>;
pub fn setpoint_sender() -> SetpointSender {
    SETPOINT_WATCH.sender()
}

#[allow(unused)]
pub type SetpointReceiver = Receiver<'static, CriticalSectionRawMutex, SetpointMessage, SETPOINT_WATCH_COUNT>;
#[allow(unused)]
pub fn setpoint_receiver() -> Result<SetpointReceiver, TaskInitError> {
    SETPOINT_WATCH.receiver().ok_or(TaskInitError::SetpointWatchCountTooLow)
}

static GYRO_PID_CTX: StaticCell<GyroPidContext<BoardImu>> = StaticCell::new();

/// Context for `gyro_pid` task.
#[allow(unused)]
pub struct GyroPidContext<I: ImuDevice> {
    imu: I,
    imu_previous_measurement_timestamp: Instant,
    rx_receiver: RxMessageReceiver,
    gyro_pid_sender: GyroPidSender,
    setpoint_sender: SetpointSender,
    fast_config_subscriber: FastConfigSubscriber,
    imu_filters: ImuFilterBank,
    sensor_fusion: MadgwickFilterf32,
    flight_controller: FlightController,
    rc_controls: RcControls,
    rc_modes: BitSet64,
    pid_process_denominator: u32,
    pid_process_count: u32,
    blackbox_send_count: u32,
    blackbox_sample_denominator: u32,
    imu_data_rate_hz: u32,
    #[cfg(feature = "autopilot")]
    imu_integrator: ImuIntegrator,
}

pub fn init(
    imu: BoardImu,
    imu_filter_bank_config: ImuFilterBankConfig,
    gyro_sample_rate_hz: u32,
    pid_process_denominator: u32,
    blackbox_sample_denominator: u32,
    #[cfg(feature = "rpm_filters")] rpm_notch_filter_bank_config: motor_mixers::RpmNotchFilterBankConfig,
    #[cfg(feature = "rpm_filters")] looptime_seconds: f32,
) -> Result<&'static mut GyroPidContext<BoardImu>, TaskInitError> {
    let ctx = GyroPidContext {
        imu,
        imu_previous_measurement_timestamp: Instant::MIN,
        rx_receiver: rx_message_receiver()?,
        gyro_pid_sender: gyro_pid_sender(),
        setpoint_sender: setpoint_sender(),
        fast_config_subscriber: fast_config_subscriber()?,

        #[cfg(feature = "rpm_filters")]
        imu_filters: ImuFilterBank::with_config_and_notch(
            imu_filter_bank_config,
            rpm_notch_filter_bank_config,
            looptime_seconds,
        ),
        #[cfg(not(feature = "rpm_filters"))]
        imu_filters: ImuFilterBank::with_config(imu_filter_bank_config),

        sensor_fusion: MadgwickFilterf32::new(),
        flight_controller: FlightController::new(),
        rc_controls: RcControls::new(),
        rc_modes: BitSet64::new(),
        pid_process_count: 0,
        pid_process_denominator,
        blackbox_send_count: 0,
        blackbox_sample_denominator,
        imu_data_rate_hz: gyro_sample_rate_hz,
        #[cfg(feature = "autopilot")]
        imu_integrator: ImuIntegrator::new(),
    };

    Ok(GYRO_PID_CTX.init(ctx))
}

/// The GYRO/PID task.
/// The `gyro_pid` task calculates the motor commands, sends them immediately to the `motor_mixer` task
/// and then updates the `GyroPidMessage` and sends it, so it can be picked up the the Blackbox and the OSD.
#[embassy_executor::task]
pub async fn run(ctx: &'static mut GyroPidContext<BoardImu>) {
    // Initialize IMU to use radians/s for gyro units and m/s^2 for acc units.
    let sample_rates = ctx
        .imu
        .init(ctx.imu_data_rate_hz, GyroSensitivity::Max, GyroUnits::Rps, AccSensitivity::Max, AccUnits::Mps2)
        .await;
    let (gyro_rate_hz, _acc_rate_hz) = match sample_rates {
        Ok((gyro_rate_hz, acc_rate_hz)) => (gyro_rate_hz, acc_rate_hz),
        Err(_err) => (1000, 1000),
    };
    ctx.imu_data_rate_hz = gyro_rate_hz;
    log::info!("        GYRO_PID: task started {gyro_rate_hz} Hz");

    #[cfg(feature = "autopilot")]
    {
        // Set the acc_integrator denominator so that the Kalman filter runs at approximately 500 Hz
        // In practice the IMU runs at one of 1000, 2000, 4000, or 8000 Hz
        // except for the Bosch BMI270 which runs at one of 800, 1600, or 3200 Hz.
        let denominator = match gyro_rate_hz {
            32000.. => 64,
            16000..32000 => 32,
            8000..16000 => 16, // 8000 => 500Hz
            3200..8000 => 8,   // 3200 => 400Hz, 4000 => 500Hz
            1600..3200 => 4,   // 1600 => 400Hz, 2000 => 500Hz
            800..1600 => 2,    // 800 => 400Hz, 1000 => 500Hz
            ..800 => 1,
        };
        ctx.imu_integrator.set_denominator(denominator);
    }

    if let Err(err) = ctx.imu.read_acc_gyro().await {
        log::error!("Initial IMU read failed: {err:?}");
    }
    ctx.imu_previous_measurement_timestamp = embassy_time::Instant::now();

    let mut loop_count: u32 = 0;

    // TODO: this ticker wait should be replaced by an interrupt from the IMU.
    // I'm using a ticker like this during development to keep things simple.
    let mut ticker = embassy_time::Ticker::every(embassy_time::Duration::from_hz(u64::from(gyro_rate_hz)));
    // This is the famous GYRO/PID loop!
    loop {
        ticker.next().await;

        if let Err(err) = gyro_pid_loop_iteration(ctx).await {
            // We really shouldn't get here, so consider this sort of failsafe handling.
            log::error!("GYRO_PID iteration failed: {err:?}");
        }
        if loop_count.is_multiple_of(10_000) {
            log::info!("        GYRO_PID: loop {loop_count}");
        }
        loop_count = loop_count.wrapping_add(1);
    }
}

/// Perform one iteration of the GYRO/PID loop.
#[allow(clippy::too_many_lines)]
async fn gyro_pid_loop_iteration(ctx: &mut GyroPidContext<BoardImu>) -> Result<(), ImuError> {
    // ****
    // The GYRO part of the GYRO/PID loop
    // ****

    let (acc_unfiltered_mps2, gyro_unfiltered_rps, measurement_timestamp) = ctx.imu.read_acc_gyro().await?;

    let delta_duration = measurement_timestamp.duration_since(ctx.imu_previous_measurement_timestamp);
    ctx.imu_previous_measurement_timestamp = measurement_timestamp;
    #[allow(clippy::cast_precision_loss)]
    let dt = delta_duration.as_nanos() as f32 * 1e-9;
    // Filter the acc and gyro values. This includes RPM notch filtering, if that is enabled.
    let (acc_mps2, gyro_rps) = ctx.imu_filters.update(acc_unfiltered_mps2, gyro_unfiltered_rps, dt);

    // Check if there has been a yaw heading correction from the GPS, if so, apply it.
    #[cfg(feature = "gps")]
    if let Some(message) = GPS_YAW_HEADING_SIGNAL.try_take() {
        _ = ctx.sensor_fusion.correct_yaw(message.yaw_heading_radians, message.delta_t);
    }

    // Calculate the orientation quaternion using sensor fusion.
    let orientation = ctx.sensor_fusion.fuse_acc_gyro(acc_mps2, gyro_rps, dt);

    // If the autopilot feature is enabled, then update the IMU integrator, which is in turn used by the Kalman filter.
    #[cfg(feature = "autopilot")]
    {
        ctx.imu_integrator.integrate(acc_unfiltered_mps2, orientation, dt);
        // Send the integrated_imu message on a denominator
        if ctx.imu_integrator.integration_complete() {
            // Send the integrated_imu message, this will be picked up by the autopilot task.
            // It's used by the Kalman filter to estimate position and velocity.
            let imu_integral = ctx.imu_integrator.imu_integral();
            IMU_INTEGRAL_SIGNAL.signal(ImuIntegralMessage { imu_integral });
            // Reset acc integrator for next time round the loop.
            ctx.imu_integrator.reset();

            // If the acc_bias has been updated, then set the IMU integrator to new value before the next integration batch.
            if let Some(message) = super::autopilot::KALMAN_ACC_BIAS_SIGNAL.try_take() {
                ctx.imu_integrator.set_acc_bias(message.acc_bias_ned_mps2);
            }
        }
    }

    // ****
    // The PID part of the GYRO/PID loop
    // ****

    // If there are new control values from the radio then use them, otherwise keep using the old control values.
    let mut setpoints_updated = false;
    if let Some(rx_message) = ctx.rx_receiver.try_changed() {
        setpoints_updated = true;
        ctx.rc_controls = rx_message.rc_controls;
        ctx.rc_modes = rx_message.rc_modes;
    }

    ctx.pid_process_count += 1;
    if ctx.pid_process_count >= ctx.pid_process_denominator {
        ctx.pid_process_count = 0;
        // This is where the PIDs are updated..
        // The flight controller updates its setpoints from the radio control_message
        // and then updates the PIDs using `gyro_rps` and `orientation`.
        let motor_commands =
            ctx.flight_controller.calculate_motor_commands(gyro_rps, orientation, dt, ctx.rc_controls, ctx.rc_modes);

        // Convert the motor commands calculated by the flight controller into a motor mixer message and send that message.
        // The signal will be picked up by the motor mixer task.
        // We signal every time round the GYRO/PID loop since the motor mixer also updates the RPM notch filters on this signal.
        MOTOR_MIXER_SIGNAL.signal(MotorMixerMessage::from(motor_commands));

        #[cfg(any(feature = "autopilot", feature = "blackbox", feature = "osd"))]
        {
            // Send the GyroPidMessage on a denominator (eg 1/8)
            // This will be picked up by the Autopilot, the Blackbox, and the OSD.
            ctx.blackbox_send_count += 1;
            if ctx.blackbox_send_count >= ctx.blackbox_sample_denominator {
                ctx.blackbox_send_count = 0;

                let roll_errors = ctx.flight_controller.roll.rate_pid.error();
                let pitch_errors = ctx.flight_controller.pitch.rate_pid.error();
                let yaw_errors = ctx.flight_controller.yaw_rate_pid.error();
                let pid_errors_p = [roll_errors.p, pitch_errors.p, yaw_errors.p];
                let pid_errors_i = [roll_errors.i, pitch_errors.i, yaw_errors.i];
                let pid_errors_d = [roll_errors.d, pitch_errors.d];

                let time_us = embassy_time::Instant::now().as_micros();
                let gyro_pid_message = GyroPidMessage {
                    orientation,
                    motor_commands,
                    acc_mps2,
                    gyro_rps,
                    gyro_unfiltered_rps,
                    pid_errors_p,
                    pid_errors_i,
                    pid_errors_d,
                    time_us,
                };
                // message used by autopilot for orientation in update, blackbox for recording, and OSD for display.
                ctx.gyro_pid_sender.send(gyro_pid_message);

                if setpoints_updated {
                    // Only send a setpoint_message when the setpoints have actually been updated.
                    // This is picked up by the Blackbox.
                    // TODO fill out missing SetpointMessage fields.
                    let pid_errors_s = [roll_errors.s, pitch_errors.s, yaw_errors.s];
                    let pid_errors_k = [roll_errors.k, pitch_errors.k, yaw_errors.k];
                    let setpoint_message = SetpointMessage {
                        time_us,
                        rc_modes: ctx.rc_modes,
                        setpoints: [
                            ctx.rc_controls.roll_stick_dps,
                            ctx.rc_controls.pitch_stick_dps,
                            ctx.rc_controls.yaw_stick_dps,
                            ctx.rc_controls.throttle_stick,
                        ],
                        pid_errors_s,
                        pid_errors_k,
                        rx_controls_pwm: ctx.rc_controls.rx_controls_pwm,

                        #[cfg(feature = "dshot_telemetry")]
                        motor_rpm_d2: [0i16; SetpointMessage::MAX_SUPPORTED_MOTOR_COUNT],
                        #[cfg(feature = "servos")]
                        servos: [0i16; SetpointMessage::MAX_SUPPORTED_SERVO_COUNT],

                        gps_state_flags: 0,
                        failsafe_phase: ctx.rc_controls.failsafe_state,
                        rx_signal_received: true,
                        rx_flight_channel_is_valid: true,
                    };
                    //log::info!("        GYRO_PID armed:{}",setpoint_message.rc_modes.test(radio_controllers::RcMode::ARM));
                    ctx.setpoint_sender.send(setpoint_message);
                }
            }
        }
        #[cfg(not(any(feature = "blackbox", feature = "osd")))]
        {
            // Use up unused variables.
            _ = gyro_unfiltered_rps;
            _ = setpoints_updated;
        }

        // ****
        // Check if there has been in-flight adjustment of the PID gains, if so apply them.
        // This happens infrequently.
        // ****
        //
        // try_next_message() is a simple pointer check. If there's no message, it returns None instantly,
        // so it won't mess up the 8kHz timing.
        if let Some(wait_result) = ctx.fast_config_subscriber.try_next_message()
            && let WaitResult::Message(fast_config_item) = wait_result
        {
            ctx.flight_controller.adjust_pid_gains(fast_config_item);
        }
    }

    Ok(())
}
