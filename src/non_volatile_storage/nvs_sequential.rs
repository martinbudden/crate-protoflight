#![cfg(feature = "sequential-storage")]

use super::Nvs;
use super::nvs_keys::NvsKey as Key;

use embedded_storage_async::nor_flash::NorFlash;

use sequential_storage::{
    cache::{Cache, CacheImpl},
    map::{MapConfig, MapStorage},
};

impl Nvs {
    #[allow(unused)]
    const FLASH_SIZE_BYTES: u32 = 4 * 1024 * 1024;
}

/*
There are two layers of `Option`

fetch_item
    │
    ├── None
    │     → key doesn't exist
    │
    └── Some(...)
          │
          ├── None
          │     → record has been deleted
          │
          └── Some(ArmingConfig)
                → actual configuration
*/

//generate_config_handlers!(crate::flight, Arming, Key::ARMING_CONFIG, 256);

generate_config_handlers!(crate::config, Acc, Key::ACC_CONFIG, 256);
generate_config_handlers!(crate::config, Imu, Key::IMU_CONFIG, 256);
generate_config_handlers!(motor_mixers, Mixer, Key::MIXER_CONFIG, 256);
generate_config_handlers!(motor_mixers, Motor, Key::MOTOR_CONFIG, 256);
generate_config_handlers!(motor_mixers, MotorDevice, Key::MOTOR_DEVICE_CONFIG, 256);
generate_config_handlers!(motor_mixers, DynamicIdleController, Key::DYNAMIC_IDLE_CONTROLLER_CONFIG, 256);
generate_config_handlers!(radio_controllers, Rates, Key::RATE_PROFILE0, 256);
#[cfg(feature = "barometer")]
generate_config_handlers!(crate::barometers, Barometer, Key::BAROMETER_CONFIG, 256);
#[cfg(feature = "magnetometer")]
generate_config_handlers!(crate::magnetometers, Magnetometer, Key::MAGNETOMETER_CONFIG, 256);
#[cfg(feature = "rangefinder")]
generate_config_handlers!(crate::rangefinder_sensors, Rangefinder, Key::RANGEFINDER_CONFIG, 256);
#[cfg(feature = "battery")]
generate_config_handlers!(crate::battery_sensors, Battery, Key::BATTERY_CONFIG, 256);
#[cfg(feature = "blackbox")]
generate_config_handlers!(blackbox_logger, Blackbox, Key::BLACKBOX_CONFIG, 256);
#[cfg(feature = "osd")]
generate_config_handlers!(crate::osd, Osd, Key::OSD_CONFIG, 256);

impl Nvs {
    #[allow(unused)]
    pub async fn load_all_global_configs<F>(flash_driver: F) -> Result<(), sequential_storage::Error<F::Error>>
    where
        F: NorFlash,
    {
        use crate::config::GLOBAL_CONFIG;

        let map_config = MapConfig::new(0..Nvs::FLASH_SIZE_BYTES);
        let cache = Cache::new_uncached();
        let mut map_storage = MapStorage::new(flash_driver, map_config, cache);

        let mut config = GLOBAL_CONFIG.lock().await;

        Self::load_acc_config(&mut config.acc, &mut map_storage).await?;
        Self::load_imu_config(&mut config.imu, &mut map_storage).await?;
        Self::load_mixer_config(&mut config.mixer, &mut map_storage).await?;
        Self::load_motor_config(&mut config.motor, &mut map_storage).await?;
        Self::load_motor_device_config(&mut config.motor_device, &mut map_storage).await?;
        Self::load_dynamic_idle_controller_config(&mut config.dynamic_idle_controller, &mut map_storage).await?;
        //Self::load_rates_config(&mut config.rates, &mut map_storage).await?;
        Self::load_arming_config(&mut config.arming, &mut map_storage).await?;

        #[cfg(feature = "barometer")]
        Self::load_barometer_config(&mut config.barometer, &mut map_storage).await?;

        #[cfg(feature = "magnetometer")]
        Self::load_magnetometer_config(&mut config.magnetometer, &mut map_storage).await?;

        #[cfg(feature = "rangefinder")]
        Self::load_rangefinder_config(&mut config.rangefinder, &mut map_storage).await?;

        #[cfg(feature = "battery")]
        Self::load_battery_config(&mut config.battery, &mut map_storage).await?;

        #[cfg(feature = "blackbox")]
        Self::load_blackbox_config(&mut config.blackbox, &mut map_storage).await?;

        #[cfg(feature = "osd")]
        Self::load_osd_config(&mut config.osd, &mut map_storage).await?;

        Ok(())
    }

    #[allow(unused)]
    pub async fn store_all_global_configs<F>(flash_driver: F) -> Result<(), sequential_storage::Error<F::Error>>
    where
        F: NorFlash,
    {
        use crate::config::GLOBAL_CONFIG;

        let map_config = MapConfig::new(0..Nvs::FLASH_SIZE_BYTES);
        let cache = Cache::new_uncached();
        let mut map_storage = MapStorage::new(flash_driver, map_config, cache);

        let config = GLOBAL_CONFIG.lock().await;

        Self::save_acc_config(&config.acc, &mut map_storage).await?;
        Self::save_imu_config(&config.imu, &mut map_storage).await?;
        Self::save_mixer_config(&config.mixer, &mut map_storage).await?;
        Self::save_motor_config(&config.motor, &mut map_storage).await?;
        Self::save_motor_device_config(&config.motor_device, &mut map_storage).await?;
        Self::save_dynamic_idle_controller_config(&config.dynamic_idle_controller, &mut map_storage).await?;
        Self::save_arming_config(&config.arming, &mut map_storage).await?;

        //Self::save_rates_config(&config.rates, &mut map_storage).await?;
        //Self::save_battery_profile_config(&config.battery_profiles, &mut map_storage).await?;

        #[cfg(feature = "barometer")]
        Self::save_barometer_config(&config.barometer, &mut map_storage).await?;

        #[cfg(feature = "magnetometer")]
        Self::save_magnetometer_config(&config.magnetometer, &mut map_storage).await?;

        #[cfg(feature = "rangefinder")]
        Self::save_rangefinder_config(&config.rangefinder, &mut map_storage).await?;

        #[cfg(feature = "battery")]
        Self::save_battery_config(&config.battery, &mut map_storage).await?;

        #[cfg(feature = "blackbox")]
        Self::save_blackbox_config(&config.blackbox, &mut map_storage).await?;

        #[cfg(feature = "osd")]
        Self::save_osd_config(&config.osd, &mut map_storage).await?;

        Ok(())
    }
}

use crate::flight::ArmingConfig;

#[cfg(feature = "sequential-storage")]
impl Nvs {
    /// Load from NVS (Unwraps `Option`).
    #[allow(unused)]
    pub async fn load_arming_config<F, C>(
        config: &mut ArmingConfig,
        storage: &mut MapStorage<u16, F, C>,
    ) -> Result<(), sequential_storage::Error<F::Error>>
    where
        F: NorFlash,
        C: CacheImpl<u16>,
    {
        let mut buffer = [0u8; 256];
        let stored = storage.fetch_item::<Option<ArmingConfig>>(&mut buffer, &Key::ARMING_CONFIG).await?;
        match stored {
            Some(Some(loaded_data)) => {
                *config = loaded_data;
            }
            None | Some(None) => {
                *config = ArmingConfig::default();
            }
        }
        Ok(())
    }

    /// Wrap with `Some` and store to NVS.
    /*
    | Existing flash    | `config`    | Action               |
    | ----------------- | ----------- | -------------------- |
    | No record         | `default()` | Nothing              |
    | `None` marker     | `default()` | Nothing              |
    | `Some(old)`       | `default()` | Store `None`         |
    | No record         | non-default | Store `Some(config)` |
    | `None` marker     | non-default | Store `Some(config)` |
    | `Some(same)`      | non-default | Nothing              |
    | `Some(different)` | non-default | Store `Some(config)` |

    None
        → no record

    Some(None)
        → record exists, but represents deleted/default

    Some(Some(config))
        → actual stored configuration
    */
    #[allow(unused)]
    pub async fn save_arming_config<F, C>(
        config: &ArmingConfig,
        storage: &mut MapStorage<u16, F, C>,
    ) -> Result<(), sequential_storage::Error<F::Error>>
    where
        F: NorFlash,
        C: CacheImpl<u16>,
        ArmingConfig: PartialEq, // Enforces that the struct derives PartialEq
    {
        let mut buffer = [0u8; 256];
        // READ BEFORE SAVE: Check what is currently stored under this key
        let stored = storage.fetch_item::<Option<ArmingConfig>>(&mut buffer, &Key::ARMING_CONFIG).await?;
        if *config == ArmingConfig::default() {
            // Default configuration means "no stored configuration".
            // If there is an existing configuration, append a None marker to mark it deleted.
            // If there is no record, do nothing.
            if matches!(stored, Some(Some(_))) {
                let delete_marker: Option<ArmingConfig> = None;
                storage.store_item(&mut buffer, &Key::ARMING_CONFIG, &delete_marker).await?;
            }
        } else {
            // Non-default configuration:
            // only write it if it differs from the currently stored value.
            if !matches!(stored, Some(Some(stored_config)) if stored_config == *config) {
                storage.store_item(&mut buffer, &Key::ARMING_CONFIG, &Some(*config)).await?;
            }
        }
        Ok(())
    }

    /// Delete by appending a `None` marker to NVS.
    /*
    fetch
     │
     ├── None           → nothing to delete
     │
     ├── Some(None)     → already deleted
     │
     └── Some(Some(_))  → append deletion marker

     flash error → return error
    */
    #[allow(unused)]
    pub async fn delete_arming_config<F, C>(
        storage: &mut MapStorage<u16, F, C>,
    ) -> Result<(), sequential_storage::Error<F::Error>>
    where
        F: NorFlash,
        C: CacheImpl<u16>,
    {
        let mut buffer = [0u8; 256];
        // READ BEFORE DELETE: Check what is currently stored under this key
        let stored = storage.fetch_item::<Option<ArmingConfig>>(&mut buffer, &Key::ARMING_CONFIG).await?;
        // WRITE ONLY IF NOT ALREADY DELETED
        if matches!(stored, Some(Some(_))) {
            let delete_marker: Option<ArmingConfig> = None;
            storage.store_item(&mut buffer, &Key::ARMING_CONFIG, &delete_marker).await?;
        }
        Ok(())
    }
}
#[cfg(all(test, feature = "std"))]
mod tests {
    use embedded_storage_file::{NorMemoryAsync, NorMemoryInFile};

    use super::*;

    /*
    No record
        │
        ├── load ──────────────► default
        │
        └── save(config A)
                  │
                  ▼
             config A
                  │
                  ├── load ─────► config A
                  │
                  ├── save(A) ──► config A       (no change)
                  │
                  └── save(default)
                             │
                             ▼
                          deleted
                             │
                             ├── load ─────► default
                             │
                             └── save(default) → deleted (no change)

                          deleted
                             │
                             └── save(config B)
                                       │
                                       ▼
                                    config B
    */
    #[test]
    fn test_arming_config_save_and_reload() {
        /*
        empty flash
            │
            ├── load ───────────────► default
            │
            ├── save test_config
            │
            ├── load ───────────────► test_config
            │
            ├── save test_config again
            │
            └── load ───────────────► test_config

        Some(test_config)
               │
               │ save(default)
               ▼
           Some(None)
               │
               │ load
               ▼
             default
        */
        futures::executor::block_on(async {
            let path = "test_arming_config.nor";

            // Start with a clean mock flash.
            let _ = std::fs::remove_file(path);

            let capacity_bytes = 1024 * 1024;

            let result = NorMemoryInFile::<4, 4, 4096>::new(path, capacity_bytes);
            assert!(result.is_ok());
            #[allow(clippy::expect_used)]
            let inner_sync_nor = result.expect("Failed to create test mock flash");
            let flash_driver = NorMemoryAsync::new(inner_sync_nor);

            #[allow(clippy::cast_possible_truncation)]
            let map_config = MapConfig::new(0..capacity_bytes as u32);
            let cache = Cache::new_uncached();

            let mut storage = MapStorage::new(flash_driver, map_config, cache);

            // Initially there should be no stored configuration,
            // so loading should produce the default.
            let default_config = ArmingConfig::default();
            let mut config = ArmingConfig::default();

            let result = Nvs::load_arming_config(&mut config, &mut storage).await;
            assert!(result.is_ok());

            assert_eq!(config, ArmingConfig::default());

            // Create a deliberately non-default configuration.
            let test_config =
                ArmingConfig { gyro_calibrate_on_first_arm: 1, auto_disarm_delay: 50, prearm_allow_rearm: 1 };
            assert_ne!(default_config, test_config);

            // Save it.
            let result = Nvs::save_arming_config(&test_config, &mut storage).await;
            assert!(result.is_ok());

            // Load it back.
            let mut loaded_config = ArmingConfig::default();

            let result = Nvs::load_arming_config(&mut loaded_config, &mut storage).await;
            assert!(result.is_ok());

            // Verify the round trip.
            assert_eq!(loaded_config, test_config);

            // Save the same configuration again.
            let result = Nvs::save_arming_config(&test_config, &mut storage).await;
            assert!(result.is_ok());

            // Load it again.
            let mut loaded_config = ArmingConfig::default();

            let result = Nvs::load_arming_config(&mut loaded_config, &mut storage).await;
            assert!(result.is_ok());

            assert_eq!(loaded_config, test_config);

            // Saving the default configuration should delete the stored configuration.
            let default_config = ArmingConfig::default();

            let result = Nvs::save_arming_config(&default_config, &mut storage).await;
            assert!(result.is_ok());

            // Loading after deletion should return the default.
            let mut loaded_config = ArmingConfig::default();

            let result = Nvs::load_arming_config(&mut loaded_config, &mut storage).await;
            assert!(result.is_ok());

            assert_eq!(loaded_config, ArmingConfig::default());

            // Saving the default configuration again should do nothing.
            let result = Nvs::save_arming_config(&default_config, &mut storage).await;
            assert!(result.is_ok());

            // It should still load as the default configuration.
            let mut loaded_config = ArmingConfig::default();

            let result = Nvs::load_arming_config(&mut loaded_config, &mut storage).await;
            assert!(result.is_ok());

            assert_eq!(loaded_config, ArmingConfig::default());

            // Saving a new non-default configuration after deletion should store it.
            let new_test_config =
                ArmingConfig { gyro_calibrate_on_first_arm: 1, auto_disarm_delay: 20, prearm_allow_rearm: 0 };

            let result = Nvs::save_arming_config(&new_test_config, &mut storage).await;
            assert!(result.is_ok());

            // Loading should now return the new configuration.
            let mut loaded_config = ArmingConfig::default();

            let result = Nvs::load_arming_config(&mut loaded_config, &mut storage).await;
            assert!(result.is_ok());

            assert_eq!(loaded_config, new_test_config);

            // Clean up the test flash file.
            drop(storage);

            let _ = std::fs::remove_file(path);
        });
    }
}
