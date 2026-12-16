use super::OpticalFlowType;

#[cfg(feature = "serde")]
use ::serde::{Deserialize, Serialize};
#[cfg(feature = "postcard")]
use postcard::experimental::max_size::MaxSize;
#[cfg(feature = "sequential-storage")]
use sequential_storage::map::PostcardValue;

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "postcard", derive(MaxSize))]
pub struct OpticalFlowConfig {
    pub hardware: OpticalFlowType,
}

#[cfg(feature = "sequential-storage")]
impl PostcardValue<'_> for OpticalFlowConfig {}

impl Default for OpticalFlowConfig {
    fn default() -> Self {
        Self::new()
    }
}

#[allow(unused)]
impl OpticalFlowConfig {
    pub const fn new() -> Self {
        Self { hardware: OpticalFlowType::NoOpticalFlow }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn _is_normal<T: Sized + Send + Sync + Unpin>() {}
    fn is_full<T: Sized + Send + Sync + Unpin + Copy + Clone + Default + PartialEq>() {}
    #[cfg(feature = "serde")]
    fn is_serde<T: Serialize + for<'a> Deserialize<'a>>() {}
    #[cfg(feature = "postcard")]
    fn is_postcard<T: MaxSize>() {}
    #[cfg(feature = "sequential-storage")]
    fn is_storage<T: for<'a> PostcardValue<'a>>() {}

    #[test]
    fn normal_types() {
        is_full::<OpticalFlowConfig>();
        #[cfg(feature = "serde")]
        is_serde::<OpticalFlowConfig>();
    }
}
