//! Exchanges settings with `Paraglider.ini` (original and NG version).

use crate::{
    binding::{Device, Gesture, Key, KeyBinding},
    config::{Config, FallState},
};

/// Result of [`import`], for the log and the menu.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Keys that were taken over.
    pub imported: Vec<String>,
    /// `key = value` pairs that could not be understood.
    pub invalid: Vec<String>,
}

/// Overwrites the settings that `text` contains and leaves the others alone.
/// `control_key` finds the key the game maps to a control like `Activate`.
pub fn import(
    config: &mut Config,
    text: &str,
    control_key: impl Fn(&str, Device) -> Option<Key>,
) -> Report {
    let mut report = Report::default();
    import_keys(config, text, control_key, &mut report);
    let mut fall_states: Vec<(String, FallState)> = Vec::new();

    for (section, key, value) in entries(text) {
        let ok = if section == "settings" {
            let Some(ok) = import_setting(config, &key, value) else {
                continue; // `iRegisterDelay` and other keys without a counterpart
            };
            ok
        } else if section.starts_with("fallstate") {
            let index = fall_states.iter().position(|(name, _)| *name == section);
            let index = index.unwrap_or_else(|| {
                let state = FallState {
                    animation_variable: String::new(),
                    fall_speed: config.fall_speed,
                    gale_speed: config.gale_speed,
                };
                fall_states.push((section.clone(), state));
                fall_states.len() - 1
            });
            let state = &mut fall_states[index].1;
            match key.as_str() {
                "sanimationvariable" => {
                    value.clone_into(&mut state.animation_variable);
                    true
                }
                "ffallspeed" => set(&mut state.fall_speed, float(value)),
                "fgalespeed" => set(&mut state.gale_speed, float(value)),
                _ => continue,
            }
        } else {
            continue;
        };
        if ok {
            report.imported.push(key);
        } else {
            report.invalid.push(format!("{key} = {value}"));
        }
    }

    fall_states.retain(|(_, state)| !state.animation_variable.is_empty());
    if !fall_states.is_empty() {
        config.fall_states = fall_states.into_iter().map(|(_, state)| state).collect();
    }
    config.sanitize();
    report
}

/// `None` for unknown keys, otherwise whether `value` was valid.
fn import_setting(config: &mut Config, key: &str, value: &str) -> Option<bool> {
    Some(match key {
        "ffallspeed" => set(&mut config.fall_speed, float(value)),
        "fgalespeed" => set(&mut config.gale_speed, float(value)),
        "benabletoggle" => set(&mut config.toggle, boolean(value)),
        "brequirefalling" => set(&mut config.require_falling, boolean(value)),
        "sloglevel" => {
            config.debug_log = ["debug", "trace"].contains(&value.to_ascii_lowercase().as_str());
            true
        }
        "iparagliderid" => add_form(&mut config.glider_items, value),
        "inotrevalisgaleid" => add_form(&mut config.gale_effects, value),
        _ => return None,
    })
}

/// Lower-case section and key, and the value, of every line.
fn entries(text: &str) -> impl Iterator<Item = (String, String, &str)> {
    let mut section = String::new();
    text.trim_start_matches('\u{feff}')
        .lines()
        .filter_map(move |line| {
            let line = line.trim();
            if line.starts_with([';', '#']) {
                return None;
            }
            if let Some(name) = line.strip_prefix('[') {
                section = name.trim_end_matches(']').trim().to_ascii_lowercase();
                return None;
            }
            let (key, value) = line.split_once('=')?;
            Some((
                section.clone(),
                key.trim().to_ascii_lowercase(),
                value.trim(),
            ))
        })
}

fn set<T>(target: &mut T, value: Option<T>) -> bool {
    value.map(|value| *target = value).is_some()
}

fn float(value: &str) -> Option<f32> {
    value.parse().ok().filter(|value: &f32| value.is_finite())
}

fn boolean(value: &str) -> Option<bool> {
    match value.to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

/// An override of 0 (or none) means the key of `SActivateButton`.
fn import_keys(
    config: &mut Config,
    text: &str,
    control_key: impl Fn(&str, Device) -> Option<Key>,
    report: &mut Report,
) {
    let value_of = |wanted: &str| {
        entries(text)
            .filter(|(section, key, value)| {
                section == "settings" && key == wanted && !value.is_empty()
            })
            .last()
            .map(|(_, _, value)| value)
    };
    let control = value_of("sactivatebutton");
    let mut control_found = false;
    for (name, device, binding) in [
        ("ikeyboardoverride", Device::Keyboard, &mut config.keyboard),
        ("igamepadoverride", Device::Gamepad, &mut config.gamepad),
    ] {
        if let Some(value) = value_of(name).filter(|value| *value != "0") {
            let key = value.parse().ok().and_then(Key::from_code);
            if let Some(key) = key.filter(|key| Device::of(*key) == device) {
                *binding = KeyBinding::press(key);
                report.imported.push(name.to_owned());
                continue;
            }
            report.invalid.push(format!("{name} = {value}"));
        }
        if let Some(key) = control.and_then(|control| control_key(control, device)) {
            *binding = KeyBinding::press(key);
            control_found = true;
        }
    }
    match control {
        Some(_) if control_found => report.imported.push("sactivatebutton".to_owned()),
        // Not needed when both devices have an override.
        Some(control) if value_of("ikeyboardoverride").is_none_or(|v| v == "0") => {
            report.invalid.push(format!("sactivatebutton = {control}"));
        }
        _ => {}
    }
}

/// Writes the settings into `text`, the current INI (may be empty). Comments
/// and unknown keys stay. Also returns the
/// devices whose keys the INI format cannot store.
pub fn export(config: &Config, text: &str) -> (String, Vec<Device>) {
    let mut unsupported = Vec::new();
    let mut pending = vec![
        ("fFallSpeed", format!("{:.2}", config.fall_speed)),
        ("fGaleSpeed", format!("{:.2}", config.gale_speed)),
        ("bEnableToggle", ini_bool(config.toggle).to_owned()),
        (
            "bRequireFalling",
            ini_bool(config.require_falling).to_owned(),
        ),
    ];
    for (name, device, binding) in [
        ("iKeyboardOverride", Device::Keyboard, config.keyboard),
        ("iGamepadOverride", Device::Gamepad, config.gamepad),
    ] {
        match binding.combo.keys() {
            [key] if binding.combo.taps() == 1 && binding.gesture == Gesture::Press => {
                pending.push((name, key.code().to_string()));
            }
            _ => unsupported.push(device),
        }
    }

    let mut out: Vec<String> = Vec::new();
    let mut section = String::new();
    // Where settings that are not in the file yet go.
    let mut settings_end = None;
    for line in text.trim_start_matches('\u{feff}').lines() {
        let trimmed = line.trim();
        if let Some(name) = trimmed.strip_prefix('[') {
            section = name.trim_end_matches(']').trim().to_ascii_lowercase();
        }
        if section.starts_with("fallstate") {
            continue; // written anew below
        }
        let key = trimmed.split_once('=').map(|(key, _)| key.trim());
        let index = key.filter(|_| section == "settings").and_then(|key| {
            pending
                .iter()
                .position(|(name, _)| name.eq_ignore_ascii_case(key))
        });
        out.push(match index {
            Some(index) => {
                let (name, value) = pending.remove(index);
                format!("{name}={value}")
            }
            None => line.to_owned(),
        });
        if section == "settings" && !trimmed.is_empty() {
            settings_end = Some(out.len());
        }
    }
    let at = settings_end.unwrap_or_else(|| {
        out.push("[SETTINGS]".to_owned());
        out.len()
    });
    out.splice(
        at..at,
        pending
            .into_iter()
            .map(|(name, value)| format!("{name}={value}")),
    );
    while out.last().is_some_and(|line| line.trim().is_empty()) {
        out.pop();
    }
    for (index, state) in config.fall_states.iter().enumerate() {
        out.extend([
            String::new(),
            format!("[FALLSTATE{index}]"),
            format!("SAnimationVariable={}", state.animation_variable),
            format!("fFallSpeed={:.2}", state.fall_speed),
            format!("fGaleSpeed={:.2}", state.gale_speed),
        ]);
    }
    let newline = if text.is_empty() || text.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    (out.join(newline) + newline, unsupported)
}

const fn ini_bool(value: bool) -> &'static str {
    if value { "True" } else { "False" }
}

/// The INI ids are decimal and belong to `Paragliding.esp`. The form goes
/// first, the known ones stay valid.
fn add_form(forms: &mut Vec<String>, value: &str) -> bool {
    let Ok(id) = value.parse::<u32>() else {
        return false;
    };
    let form = format!("Paragliding.esp|{id:#X}").replace("|0X", "|0x");
    forms.retain(|known| *known != form);
    forms.insert(0, form);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Settings of the NG version 3.2, comments shortened.
    const NG: &str = "\u{feff}[SETTINGS]\r
fFallSpeed=-3.30\r
fGaleSpeed=20.00
; SActivateButton=Commented
SActivateButton=Jump
bEnableToggle=False
bRequireFalling=False
iRegisterDelay=4
iGamepadOverride=276
iKeyboardOverride=0
SLogLevel=info
iParagliderId=2051

[FALLSTATE0]
SAnimationVariable=bIsFallingMoving
fFallSpeed=-6.1
";

    fn game_keys(control: &str, device: Device) -> Option<Key> {
        match (control, device) {
            ("Jump", Device::Keyboard) => Some(Key::Space),
            ("Jump", Device::Gamepad) => Some(Key::GamepadY),
            _ => None,
        }
    }

    #[test]
    fn imports_ng_settings() {
        let mut config = Config::default();
        let report = import(&mut config, NG, game_keys);
        assert_eq!(report.invalid, Vec::<String>::new());
        assert_eq!((config.fall_speed, config.gale_speed), (-3.3, 20.0));
        assert!(!config.toggle && !config.require_falling && !config.debug_log);
        assert_eq!(config.gamepad, KeyBinding::press(Key::GamepadA));
        assert_eq!(config.keyboard, KeyBinding::press(Key::Space));
        assert_eq!(config.glider_items[0], "Paragliding.esp|0x803");
        assert_eq!(
            config.fall_states,
            [FallState {
                animation_variable: "bIsFallingMoving".into(),
                fall_speed: -6.1,
                gale_speed: 20.0,
            }]
        );
    }

    #[test]
    fn original_ini_changes_only_the_speeds() {
        let mut config = Config {
            toggle: false,
            ..Config::default()
        };
        let expected = Config {
            fall_speed: -7.5,
            gale_speed: 100.0,
            ..config.clone()
        };
        // Out of range values are clamped.
        import(
            &mut config,
            "[settings]\nfFallSpeed=-7.5\nfGaleSpeed=110.00\nfGaleSpeed2=15.00",
            game_keys,
        );
        assert_eq!(config, expected);
    }

    #[test]
    fn invalid_values_are_reported_and_skipped() {
        let mut config = Config::default();
        let report = import(
            &mut config,
            "[SETTINGS]\nfFallSpeed=fast\nbEnableToggle=\niKeyboardOverride=99999\nfGaleSpeed=NaN\nSActivateButton=Bogus",
            game_keys,
        );
        assert_eq!(report.invalid.len(), 4, "{:?}", report.invalid);
        assert_eq!(config, Config::default());
    }

    #[test]
    fn export_keeps_comments_and_imports_back() {
        let config = Config {
            fall_speed: -4.0,
            toggle: true,
            keyboard: KeyBinding::press(Key::Q),
            ..Config::default()
        };
        for old in ["", NG, "[OTHER]\nx=1"] {
            let (text, unsupported) = export(&config, old);
            assert_eq!(unsupported, Vec::<Device>::new());
            let mut back = Config {
                glider_items: config.glider_items.clone(),
                ..Config::default()
            };
            import(&mut back, &text, game_keys);
            back.glider_items.clone_from(&config.glider_items);
            assert_eq!(back, config, "{text}");
            assert_eq!(text.matches("iKeyboardOverride").count(), 1);
        }
        let text = export(&config, NG).0;
        assert!(text.contains("; SActivateButton=Commented"));
        assert!(text.contains("iRegisterDelay=4"));
    }

    #[test]
    fn export_leaves_keys_the_ini_cannot_store() {
        let config = Config {
            gamepad: KeyBinding {
                gesture: Gesture::Hold,
                ..KeyBinding::press(Key::GamepadB)
            },
            ..Config::default()
        };
        let (text, unsupported) = export(&config, NG);
        assert_eq!(unsupported, [Device::Gamepad]);
        assert!(text.contains("iGamepadOverride=276"));
    }
}
