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

/// Part of the version in `Cargo.toml`.
const fn number(text: &str) -> u16 {
    match u16::from_str_radix(text, 10) {
        Ok(number) => number,
        Err(_) => panic!("version part is not a u16"),
    }
}

libskyrim::plugin_declaration! {
    version: Version::new(
        number(env!("CARGO_PKG_VERSION_MAJOR")),
        number(env!("CARGO_PKG_VERSION_MINOR")),
        number(env!("CARGO_PKG_VERSION_PATCH")),
        0,
    ),
    name: "paraglider_re",
    author: env!("CARGO_PKG_AUTHORS"),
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
