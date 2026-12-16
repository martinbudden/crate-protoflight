#![allow(unused)]

use super::optical_flow_mock::OpticalFlowMock;
#[cfg(feature = "optical_flow")]
use super::optical_flow_mt::OpticalFlowMt;

use embassy_time::Duration;
use vqm::Vector2f32;

#[cfg(feature = "serde")]
use ::serde::{Deserialize, Serialize};
#[cfg(feature = "postcard")]
use postcard::experimental::max_size::MaxSize;
#[cfg(feature = "sequential-storage")]
use sequential_storage::map::PostcardValue;

// Type of optical_flow used/detected
#[allow(missing_docs)]
#[allow(unused)]
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "postcard", derive(MaxSize))]
pub enum OpticalFlowType {
    #[default]
    Default = 0,
    NoOpticalFlow = 1,
    Mt = 2,
    Upt1 = 3,
    Mock = 4,
}

#[allow(unused)]
impl OpticalFlowType {
    /// Forgiving conversion from u8 to `OpticalFlowType`, converts invalid values to default.
    #[must_use]
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::NoOpticalFlow,
            2 => Self::Mt,
            3 => Self::Upt1,
            4 => Self::Mock,
            _ => Self::default(),
        }
    }
}

#[cfg(feature = "sequential-storage")]
impl PostcardValue<'_> for OpticalFlowType {}

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "host", derive(derive_more::Display))]
#[cfg_attr(feature = "host", display("Vel{{x:velocity.x,y:velocity.y,z:velocity.z}}"))]
pub struct OpticalFlowMessage {
    pub timestamp: Duration,
    pub velocity: Vector2f32,
    pub quality: u16,
}

impl OpticalFlowMessage {
    pub const fn new() -> Self {
        Self { timestamp: Duration::MIN, velocity: Vector2f32::new(0.0, 0.0), quality: 0 }
    }
}

impl Default for OpticalFlowMessage {
    fn default() -> Self {
        Self::new()
    }
}

/// The common interface for optical flow.
pub trait OpticalFlowDevice {
    fn message(&self) -> OpticalFlowMessage;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OpticalFlow {
    Mock(OpticalFlowMock),
    #[cfg(feature = "optical_flow")]
    Mt(OpticalFlowMt),
}

impl OpticalFlow {
    #[must_use]
    pub const fn new(optical_flow_type: OpticalFlowType) -> Option<OpticalFlow> {
        match optical_flow_type {
            #[cfg(feature = "optical_flow")]
            OpticalFlowType::Mt => Some(Self::Mt(OpticalFlowMt::new())),
            OpticalFlowType::Mock => Some(Self::Mock(OpticalFlowMock::new())),
            _ => None,
        }
    }
}
impl OpticalFlowDevice for OpticalFlow {
    fn message(&self) -> OpticalFlowMessage {
        match self {
            Self::Mock(optical_flow) => optical_flow.message(),
            #[cfg(feature = "optical_flow")]
            Self::Mt(optical_flow) => optical_flow.message(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_full<T: Sized + Send + Sync + Unpin + Copy + Clone + Default + PartialEq>() {}
    #[cfg(feature = "serde")]
    fn is_serde<T: Serialize + for<'a> Deserialize<'a>>() {}
    #[cfg(feature = "postcard")]
    fn is_postcard<T: MaxSize>() {}
    #[cfg(feature = "sequential-storage")]
    fn is_storage<T: for<'a> PostcardValue<'a>>() {}
    fn is_full_eq<T: Sized + Send + Sync + Unpin + Copy + Clone + Default + Eq + PartialEq>() {}

    #[test]
    fn normal_types() {
        is_full::<OpticalFlowMessage>();
        is_full_eq::<OpticalFlowType>();
    }
}
