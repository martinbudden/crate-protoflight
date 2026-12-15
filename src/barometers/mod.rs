#![doc = include_str!("README.md")]

mod barometer;
mod barometer_message;
mod config;

pub use barometer::{Barometer, BarometerType};
#[allow(unused)]
pub use barometer_message::BarometerMessage;
#[allow(unused)]
pub use config::BarometerConfig;
