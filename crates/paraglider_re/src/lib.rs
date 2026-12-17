//! Rust rework of [Skyrim's Paraglider](https://www.nexusmods.com/skyrimspecialedition/mods/53256)
//! on top of libskyrim.
//!
//! - [`hooks`]: runs [`game`] after every `PlayerCharacter::Update`
//! - [`game`]: reads the player, steps the state machine of `paraglider_core`
//!   and applies the result
//! - [`input`]: key bindings
//! - [`settings`]: the live settings and their JSON file
//! - [`translation`]: texts in the chosen language
//! - [`menu`]: settings page in SKSE Menu Framework

mod game;
mod hooks;
mod input;
mod menu;
mod settings;
mod translation;

use libskyrim::{
    sdk::plugin::{self, LoadInterface},
    skse::{RuntimeCompatibility, StructCompatibility, VersionIndependence},
    skse_message,
    version::Version,
};

libskyrim::plugin_declaration! {
    version: Version::new(0, 1, 0, 0),
    name: "paraglider_re",
    author: "SARDONYX",
    support_email: "",
    struct_compatibility: StructCompatibility::Independent,
    runtime_compatibility: RuntimeCompatibility::from_version_independence(
        VersionIndependence::AddressLibrary,
        false,
    ),
    minimum_skse_version: Version::new(0, 0, 0, 0),
}

/// # Safety
/// Called once by the `plugin_declaration!` load stub with SKSE's interface.
#[allow(clippy::result_unit_err)] // signature fixed by the load stub
#[unsafe(no_mangle)]
pub unsafe fn skse_plugin_rust_entry(skse: &LoadInterface) -> Result<(), ()> {
    plugin::init(skse);
    skse_message!("paraglider_re v{}", env!("CARGO_PKG_VERSION"));

    settings::load();
    translation::load(&settings::get().locale);
    hooks::install();

    plugin::on_data_loaded(|_| {
        input::install();
        menu::install();
    });
    plugin::on_pre_load_game(|_| game::reset());
    Ok(())
}
