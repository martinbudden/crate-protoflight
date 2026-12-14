#![doc = include_str!("README.md")]

// Macros must be brought into scope before the modules that use them.

#[macro_use]
mod global_debug;

mod autopilot;
mod barometer;
mod battery;
mod blackbox_encoder;
mod blackbox_writer;
mod errors;
mod failsafe;
mod gps;
mod gps_messages;
mod gyro_pid;
mod init;
mod magnetometer;
mod messages;
mod motor_mixer;
mod msp;
mod optical_flow;
mod osd;
mod rangefinder;
mod rx;
mod rx_message;
mod usb;

pub use errors::TaskInitError;
pub use failsafe::FailsafeState;
pub use init::init;
pub use messages::{FailsafeMessage, GyroPidMessage, RxStatusMessage, SetpointMessage};
pub use rx_message::{RcControls, RxMessage};

#[cfg(feature = "autopilot")]
pub use messages::ImuIntegralMessage;

#[cfg(feature = "gps")]
pub use gps_messages::{GpsMessage, GpsYawHeadingMessage};

#[allow(unused)]
#[cfg(feature = "debug")]
pub use global_debug::{DebugMode, GLOBAL_DEBUG, GlobalDebug};
