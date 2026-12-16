#[cfg(feature = "serde")]
use ::serde::{Deserialize, Serialize};
#[cfg(feature = "postcard")]
use postcard::experimental::max_size::MaxSize;
#[cfg(feature = "sequential-storage")]
use sequential_storage::map::PostcardValue;

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "postcard", derive(MaxSize))]
pub struct SchemaVersion {
    pub version: u8,
}

#[cfg(feature = "sequential-storage")]
impl PostcardValue<'_> for SchemaVersion {}

impl SchemaVersion {
    pub const fn new() -> Self {
        Self { version: 0 }
    }
}

impl Default for SchemaVersion {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod test_traits {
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
        is_full::<SchemaVersion>();
        #[cfg(feature = "serde")]
        is_serde::<SchemaVersion>();
        #[cfg(feature = "postcard")]
        is_postcard::<SchemaVersion>();
        #[cfg(feature = "sequential-storage")]
        is_storage::<SchemaVersion>();
    }
}
