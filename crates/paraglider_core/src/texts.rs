//! Every text the player sees, replaceable by a JSON file.

use serde::{Deserialize, Serialize};

macro_rules! texts {
    ($($(#[$doc:meta])* $name:ident: $english:literal,)*) => {
        /// The default is English. Missing keys of a translation use it too.
        #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(default)]
        pub struct Texts {
            $($(#[$doc])* pub $name: String,)*
        }

        impl Default for Texts {
            fn default() -> Self {
                Self { $($name: $english.to_owned(),)* }
            }
        }
    };
}

texts! {
    menu_section: "Paraglider",
    menu_settings: "Settings",

    status: "Status",
    no_game: "No game loaded",
    /// `{phase}`, `{place}`, `{speed}`
    status_line: "{phase}, {place}, vertical speed {speed}",
    phase_closed: "Closed",
    phase_opening: "Opening",
    phase_gliding: "Gliding",
    phase_closing: "Closing",
    in_the_air: "in the air",
    on_the_ground: "on the ground",
    glider_found: "Glider found at the last check",
    glider_not_found: "No glider found yet (checked when the key is pressed in game)",
    not_patched: "Animations are NOT patched: run Nemesis, Pandora or D Merge",

    controls: "Controls",
    keyboard: "Keyboard / mouse",
    gamepad: "Gamepad",
    not_set: "not set",
    record: "Record",
    clear: "Clear",
    cancel: "Cancel",
    record_hint: "press the key(s), then release (Esc cancels)",
    press: "Press",
    double_tap: "Double tap",
    triple_tap: "Triple tap",
    long_press: "Long press",
    tap_window: "Max. time between taps (s)",
    long_press_time: "Long press time (s)",
    glide_mode: "Glide",
    glide_toggle: "Press to open, press again to close",
    glide_held: "Only while held",

    flight: "Flight",
    glide_speed: "Glide speed",
    gale_speed: "Gale speed",
    open_blend: "Open blend (s)",
    gale_blend: "Gale blend (s)",
    require_falling: "Open only when falling",
    min_fall_speed: "Falling starts at",
    force_fall_state: "Force the fall state when refused",
    fall_states: "Speeds by animation variable",

    other: "Other",
    language: "Language",
    enabled: "Enabled",
    auto_give_glider: "Get a glider automatically when flying without one",
    glide_cost: "Glide cost and cooldowns (Paraglider - ONE)",
    cost_unchanged: "Do not change",
    cost_on: "Always on",
    cost_off: "Always off",
    debug_log: "Debug log",
    reset: "Reset to defaults",
    reload: "Reload JSON",

    legacy: "Paraglider.ini (original / NG)",
    import: "Import",
    export: "Export",
    /// `{count}`, `{invalid}`, `{mode}`
    imported: "Imported {count} settings, {invalid} invalid. Glide: {mode}",
    /// `{error}`
    import_failed: "Could not read Paraglider.ini: {error}",
    exported: "Exported to Paraglider.ini",
    /// `{devices}`
    exported_partly: "Exported to Paraglider.ini, except the keys of: {devices} (the INI only knows a press of one key)",
    /// `{error}`
    export_failed: "Could not export to Paraglider.ini: {error}",

    /// Shown in the corner of the screen.
    notify_not_patched: "Paraglider: animations are not patched (run Nemesis, Pandora or D Merge)",
}

impl Texts {
    /// # Errors
    /// Returns the JSON error when `text` is not a valid translation.
    pub fn from_json(text: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(text.trim_start_matches('\u{feff}'))
    }
}

/// Replaces `{name}` in a text.
pub fn fill(text: &str, values: &[(&str, &str)]) -> String {
    values.iter().fold(text.to_owned(), |text, (name, value)| {
        text.replace(&format!("{{{name}}}"), value)
    })
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, fs};

    use super::*;

    const DIR: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../mod/SKSE/Plugins/paraglider_re/locales/"
    );

    fn placeholders(text: &str) -> Vec<&str> {
        let mut found: Vec<_> = text
            .split('{')
            .skip(1)
            .filter_map(|rest| rest.split_once('}').map(|(name, _)| name))
            .collect();
        found.sort_unstable();
        found
    }

    #[test]
    #[cfg_attr(miri, ignore = "reads files")]
    fn shipped_locales_are_complete() {
        let english = serde_json::to_string(&Texts::default()).unwrap();
        let english: BTreeMap<String, String> = serde_json::from_str(&english).unwrap();
        for entry in fs::read_dir(DIR).unwrap() {
            let path = entry.unwrap().path();
            let locale = fs::read_to_string(&path).unwrap();
            let locale: BTreeMap<String, String> = serde_json::from_str(&locale).unwrap();
            assert!(english.keys().eq(locale.keys()), "{path:?}");
            for (key, text) in &english {
                assert_eq!(placeholders(text), placeholders(&locale[key]), "{key}");
            }
        }
    }

    #[test]
    fn missing_keys_are_english() {
        let texts = Texts::from_json("\u{feff}{\"record\": \"記録\", \"unknown\": \"x\"}").unwrap();
        assert_eq!(texts.record, "記録");
        assert_eq!(texts.clear, "Clear");
    }

    #[test]
    fn fills_placeholders() {
        assert_eq!(fill("{b} {a} {c}", &[("a", "1"), ("b", "2")]), "2 1 {c}");
    }
}
