use core::ops::{Index, IndexMut};

#[cfg(feature = "serde")]
use ::serde::{Deserialize, Serialize};
#[cfg(feature = "postcard")]
use postcard::experimental::max_size::MaxSize;
#[cfg(feature = "sequential-storage")]
use sequential_storage::map::PostcardValue;

use crate::flight::{AntiGravityConfig, CrashRecoveryConfig, TpaConfig};

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "postcard", derive(MaxSize))]
pub struct PidProfile {
    pub anti_gravity: AntiGravityConfig,
    pub crash_recovery: CrashRecoveryConfig,
    pub tpa: TpaConfig,
    pub name: [u8; Self::NAME_LENGTH],
}

#[cfg(feature = "sequential-storage")]
impl PostcardValue<'_> for PidProfile {}

impl Default for PidProfile {
    fn default() -> Self {
        Self::new()
    }
}

impl PidProfile {
    pub const NAME_LENGTH: usize = 8;
    pub const fn new() -> Self {
        Self {
            anti_gravity: AntiGravityConfig::new(),
            crash_recovery: CrashRecoveryConfig::new(),
            tpa: TpaConfig::new(),
            name: [0u8; Self::NAME_LENGTH],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "postcard", derive(MaxSize))]
pub struct PidProfiles {
    pub profiles: [PidProfile; Self::COUNT],
}

#[cfg(feature = "sequential-storage")]
impl PostcardValue<'_> for PidProfiles {}

impl Default for PidProfiles {
    fn default() -> Self {
        Self::new()
    }
}

impl PidProfiles {
    pub const COUNT: usize = 4;
    pub const fn new() -> Self {
        Self { profiles: [PidProfile::new(); Self::COUNT] }
    }
}

impl Index<usize> for PidProfiles {
    type Output = PidProfile;
    #[inline]
    fn index(&self, index: usize) -> &PidProfile {
        &self.profiles[index]
    }
}

impl IndexMut<usize> for PidProfiles {
    #[inline]
    fn index_mut(&mut self, index: usize) -> &mut PidProfile {
        &mut self.profiles[index]
    }
}
