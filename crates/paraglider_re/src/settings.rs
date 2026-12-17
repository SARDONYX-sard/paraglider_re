//! The live settings, shared by the game thread and the menu.

use std::{
    fs, io,
    path::Path,
    sync::{Mutex, MutexGuard, PoisonError},
};

use libskyrim::{skse_error, skse_message};
use paraglider_core::{binding::Device, config::Config, legacy_ini, texts::fill};

use crate::{input, translation};

/// Relative to the game directory, which is the working directory.
const PATH: &str = "Data/SKSE/Plugins/paraglider_re/config.json";
/// Settings of the original and the NG plugin. Only touched by the
/// import and export buttons.
const LEGACY_PATH: &str = "Data/SKSE/Plugins/Paraglider.ini";

pub struct Settings {
    pub config: Config,
    /// Changes whenever `config` does, so that users can refresh their caches.
    pub generation: u32,
}

static SETTINGS: Mutex<Option<Settings>> = Mutex::new(None);

fn lock() -> MutexGuard<'static, Option<Settings>> {
    SETTINGS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A copy of the settings when they are newer than `generation`.
pub fn newer_than(generation: u32) -> Option<(Config, u32)> {
    let guard = lock();
    let settings = guard.as_ref()?;
    (settings.generation != generation).then(|| (settings.config.clone(), settings.generation))
}

pub fn get() -> Config {
    lock()
        .as_ref()
        .map(|s| s.config.clone())
        .unwrap_or_default()
}

pub fn set(mut config: Config) {
    config.sanitize();
    let mut guard = lock();
    let generation = guard.as_ref().map_or(0, |s| s.generation).wrapping_add(1);
    *guard = Some(Settings { config, generation });
}

/// Reads the JSON file, or creates it. A broken file is reported and left untouched; the
/// current settings (or the defaults at startup) stay active.
pub fn load() {
    let config = match fs::read_to_string(PATH) {
        Ok(text) => match Config::from_json(&text) {
            Ok(config) => config,
            Err(error) => {
                skse_error!("{PATH} is invalid, keeping the current settings: {error}");
                get()
            }
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            skse_message!("{PATH} not found, creating it with the defaults");
            set(Config::default());
            save();
            return;
        }
        Err(error) => {
            skse_error!("Could not read {PATH}: {error}");
            get()
        }
    };
    set(config);
}

pub fn ini_exists() -> bool {
    Path::new(LEGACY_PATH).is_file()
}

/// Takes over `Paraglider.ini`. Returns a message for the menu.
pub fn import_ini() -> String {
    let texts = translation::get();
    let text = match fs::read(LEGACY_PATH) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(error) => {
            skse_error!("Could not read {LEGACY_PATH}: {error}");
            return fill(&texts.import_failed, &[("error", &error.to_string())]);
        }
    };
    let mut config = get();
    let report = legacy_ini::import(&mut config, &text, input::control_key);
    set(config);
    for entry in &report.invalid {
        skse_error!("{LEGACY_PATH}: ignored invalid `{entry}`");
    }
    skse_message!(
        "Imported from {LEGACY_PATH}: {}",
        report.imported.join(", ")
    );
    let mode = if get().toggle {
        &texts.glide_toggle
    } else {
        &texts.glide_held
    };
    fill(
        &texts.imported,
        &[
            ("count", &report.imported.len().to_string()),
            ("invalid", &report.invalid.len().to_string()),
            ("mode", mode),
        ],
    )
}

/// Writes the settings to `Paraglider.ini`. Returns a message for the menu.
pub fn export_ini() -> String {
    let texts = translation::get();
    let result = match fs::read_to_string(LEGACY_PATH) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        // Also when it is not UTF-8: writing it back would break its comments.
        result => result,
    };
    let result = result.and_then(|old| {
        let (text, unsupported) = legacy_ini::export(&get(), &old);
        fs::write(LEGACY_PATH, text).map(|()| unsupported)
    });
    match result {
        Ok(unsupported) if unsupported.is_empty() => texts.exported.clone(),
        Ok(unsupported) => {
            let names: Vec<_> = unsupported
                .iter()
                .map(|device| match device {
                    Device::Keyboard => texts.keyboard.as_str(),
                    Device::Gamepad => texts.gamepad.as_str(),
                })
                .collect();
            fill(&texts.exported_partly, &[("devices", &names.join(", "))])
        }
        Err(error) => {
            skse_error!("Could not write {LEGACY_PATH}: {error}");
            fill(&texts.export_failed, &[("error", &error.to_string())])
        }
    }
}

pub fn save() {
    let write = || {
        fs::create_dir_all(Path::new(PATH).parent().unwrap_or(Path::new("")))?;
        fs::write(PATH, get().to_json())
    };
    if let Err(error) = write() {
        skse_error!("Could not write {PATH}: {error}");
    }
}
