//! Texts of the chosen language. English is built in, every other language is
//! a file in `locales/`, named after the language: `ja-JP.json`.

use std::{
    fs,
    path::Path,
    sync::{Arc, LazyLock, Mutex, PoisonError},
    time::{Duration, Instant},
};

use libskyrim::skse_error;
use paraglider_core::texts::Texts;

const DIR: &str = "Data/SKSE/Plugins/paraglider_re/locales";
/// How often the menu looks for new files.
const RESCAN: Duration = Duration::from_secs(2);

static TEXTS: LazyLock<Mutex<Arc<Texts>>> = LazyLock::new(Mutex::default);

pub fn get() -> Arc<Texts> {
    TEXTS.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Loads a language; an empty name is the built-in English. English is also
/// used when the file is missing or broken.
pub fn load(locale: &str) {
    let texts = if locale.is_empty() {
        Texts::default()
    } else {
        read(locale).unwrap_or_else(|error| {
            skse_error!("Could not read {DIR}/{locale}.json, using English: {error}");
            Texts::default()
        })
    };
    *TEXTS.lock().unwrap_or_else(PoisonError::into_inner) = Arc::new(texts);
}

fn read(locale: &str) -> Result<Texts, String> {
    let path = Path::new(DIR).join(format!("{locale}.json"));
    let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
    Texts::from_json(&text).map_err(|error| error.to_string())
}

/// Names of the files in `locales/`, sorted.
pub fn locales() -> Arc<Vec<String>> {
    static CACHE: Mutex<Option<(Instant, Arc<Vec<String>>)>> = Mutex::new(None);
    let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((scanned, names)) = &*cache
        && scanned.elapsed() < RESCAN
    {
        return names.clone();
    }
    let names = Arc::new(scan());
    *cache = Some((Instant::now(), names.clone()));
    names
}

fn scan() -> Vec<String> {
    let Ok(entries) = fs::read_dir(DIR) else {
        return Vec::new();
    };
    let mut names: Vec<_> = entries
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let is_json = path.extension()?.eq_ignore_ascii_case("json");
            is_json.then(|| path.file_stem()?.to_str().map(str::to_owned))?
        })
        .collect();
    names.sort_unstable();
    names
}
