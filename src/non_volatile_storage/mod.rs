//#![allow(clippy::doc_markdown)]
#![doc = include_str!("README.md")]

// Macros must be brought into scope before the modules that use them.
#[macro_use]
mod macros;

mod nvs_flash_lsa;
mod nvs_hardware;
mod nvs_keys;
mod nvs_sequential;
mod nvs_set_config_by_key;

pub use nvs_keys::Nvs;
