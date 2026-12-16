/// Macro to generate boilerplate non-volatile storage `load..`, `save..`, and `delete..` functions.
#[allow(unused)]
#[cfg(feature = "sequential-storage")]
#[rustfmt::skip]
macro_rules! generate_config_handlers {
    ($location:expr, $prefix:ident, $key:expr, $buf_size:expr) => {
        paste::paste! {

// Configure the PostcardValue macro for the Option wrap variant
//impl<'a> PostcardValue<'a> for Option<[<$prefix Config>]> {}

use $location::[<$prefix Config>];

// Note: $prefix:snake is a feature of the `paste` crate.

impl Nvs {
/// Generate the `load` function.
#[allow(unused)]
pub async fn [<load_ $prefix:snake _config>]<F, C>( // convert prefix to snake case
    config: &mut [<$prefix Config>],
    storage: &mut MapStorage<u16, F, C>,
) -> Result<(), sequential_storage::Error<F::Error>>
where
    F: NorFlash,
    C: CacheImpl<u16>,
{
    let mut buffer = [0u8; $buf_size];
    let stored = storage.fetch_item::<Option<[<$prefix Config>]>>(&mut buffer, &$key).await?;
    match stored {
        Some(Some(loaded_data)) => {
            *config = loaded_data;
        }
        None | Some(None) => {
            *config = [<$prefix Config>]::default();
        }
    }
    Ok(())
}

/// Generate the `save` function.
#[allow(unused)]
pub async fn [<save_ $prefix:snake _config>]<F, C>( // convert prefix to snake case
    config: &[<$prefix Config>],
    storage: &mut MapStorage<u16, F, C>
) -> Result<(), sequential_storage::Error<F::Error>>
where
    F: NorFlash,
    C: CacheImpl<u16>,
    [<$prefix Config>]: PartialEq // Enforces that the config struct derives `PartialEq`
{
    let mut buffer = [0u8; $buf_size];
    // READ BEFORE SAVE: Check what is currently stored under this key
    let stored = storage.fetch_item::<Option<[<$prefix Config>]>>(&mut buffer, &$key).await?;
    if *config == [<$prefix Config>]::default() {
        // Default configuration means "no stored configuration".
        // If there is an existing configuration, append a None marker to mark it deleted.
        // If there is no record, do nothing.
        if matches!(stored, Some(Some(_))) {
            let delete_marker: Option<ArmingConfig> = None;
            storage.store_item(&mut buffer, &$key, &delete_marker).await?;
        }
    } else {
        // Non-default configuration:
        // only write it if it differs from the currently stored value.
        if !matches!(stored, Some(Some(stored_config)) if stored_config == *config) {
            storage.store_item(&mut buffer, &$key, &Some(*config)).await?;
        }
    }
    Ok(())
}

/// Generate the `delete` function.
#[allow(unused)]
pub async fn [<delete_ $prefix:snake _config>]<F, C>( // convert prefix to snake case
    storage: &mut MapStorage<u16, F, C>
) -> Result<(), sequential_storage::Error<F::Error>>
where
    F: NorFlash,
    C: CacheImpl<u16>
{
    let mut buffer = [0u8; $buf_size];
    // READ BEFORE DELETE: Check what is currently stored under this key
    let stored =storage.fetch_item::<Option<[<$prefix Config>]>>(&mut buffer, &$key).await?;
    // WRITE ONLY IF NOT ALREADY DELETED
    if matches!(stored, Some(Some(_))) {
        let delete_marker: Option<[<$prefix Config>]> = None;
        storage.store_item(&mut buffer, &$key, &delete_marker).await?;
    }
    Ok(())
}
}
}};}

#[allow(unused)]
#[cfg(feature = "flash-lsa")]
#[rustfmt::skip]
macro_rules! generate_config_saver {
    ($location:expr, $prefix:ident, $key:expr) => {
        paste::paste! {

// Configure the PostcardValue macro for the Option wrap variant
//impl<'a> PostcardValue<'a> for Option<[<$prefix Config>]> {}

use $location::[<$prefix Config>];

// Note: $prefix:snake is a feature of the `paste` crate.

impl Nvs {
/// Generate the `save` function.
#[allow(unused)]
    #[allow(clippy::trivially_copy_pass_by_ref)]
pub fn [<save_ $prefix:snake _config>]( // convert prefix to snake case
    config: &[<$prefix Config>],
    lsa_writer: &mut flash_lsa::LsaWriter<'_>
) -> Result<(), ConfigError>
where
    [<$prefix Config>]: PartialEq // Enforces that the config struct derives `PartialEq`
{
    if *config == [<$prefix Config>]::default() {
        // Default configuration means "no stored configuration".
        // So delete the record.
        lsa_writer.delete_record($key);
    } else {
        // Non-default configuration:
        // Write it to the Lsa.
        let mut buffer = [0u8; core::mem::size_of::<[<$prefix Config>]>() + 16];
        let serialized = postcard::to_slice(&config, &mut buffer)?;
        lsa_writer.write_record($key, serialized);
    }
    Ok(())
}
}
}};}
