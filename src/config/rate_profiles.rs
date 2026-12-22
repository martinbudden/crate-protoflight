use core::ops::{Index, IndexMut};

#[cfg(feature = "serde")]
use ::serde::{Deserialize, Serialize};
#[cfg(feature = "postcard")]
use postcard::experimental::max_size::MaxSize;
#[cfg(feature = "sequential-storage")]
use sequential_storage::map::PostcardValue;

use radio_controllers::RatesConfig;

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "postcard", derive(MaxSize))]
pub struct RateProfile {
    pub rates: RatesConfig,
    pub name: [u8; Self::NAME_LENGTH],
}

#[cfg(feature = "sequential-storage")]
impl PostcardValue<'_> for RateProfile {}

impl Default for RateProfile {
    fn default() -> Self {
        Self::new()
    }
}

impl RateProfile {
    pub const NAME_LENGTH: usize = 8;
    pub const fn new() -> Self {
        Self { rates: RatesConfig::new(), name: [0u8; Self::NAME_LENGTH] }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "postcard", derive(MaxSize))]
pub struct RateProfiles {
    pub profiles: [RateProfile; Self::COUNT],
}

#[cfg(feature = "sequential-storage")]
impl PostcardValue<'_> for RateProfiles {}

impl Default for RateProfiles {
    fn default() -> Self {
        Self::new()
    }
}

impl RateProfiles {
    pub const COUNT: usize = 4;
    pub const fn new() -> Self {
        Self { profiles: [RateProfile::new(); Self::COUNT] }
    }
}

impl Index<usize> for RateProfiles {
    type Output = RateProfile;
    #[inline]
    fn index(&self, index: usize) -> &RateProfile {
        &self.profiles[index]
    }
}

impl IndexMut<usize> for RateProfiles {
    #[inline]
    fn index_mut(&mut self, index: usize) -> &mut RateProfile {
        &mut self.profiles[index]
    }
}
