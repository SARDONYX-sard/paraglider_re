//! Settings stored as JSON and edited live from the in-game menu.

use serde::{Deserialize, Serialize};

use crate::binding::{Key, KeyBinding};

/// Every field is optional in the JSON; missing ones take the default.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub enabled: bool,
    /// Name of a file in `locales/` without `.json`. Empty: built-in English.
    pub locale: String,
    /// Log every state change and request to `paraglider_re.log`.
    pub debug_log: bool,

    // The JSON names of these two and of `toggle` differ from version 0.1.0 on
    // purpose: its first start could store broken values, which are dropped so.
    /// Keys for keyboard and mouse.
    #[serde(rename = "keyboardBinding")]
    pub keyboard: KeyBinding,
    /// Keys for the gamepad.
    #[serde(rename = "gamepadBinding")]
    pub gamepad: KeyBinding,
    /// Longest pause between the taps of a double or triple tap.
    pub tap_window_seconds: f32,
    /// How long the keys must be held for the `hold` gesture.
    pub hold_seconds: f32,
    /// `true`: press to open, press to close. `false`: glide while held.
    #[serde(rename = "pressToToggle")]
    pub toggle: bool,

    /// Wait for the top of a jump before opening.
    pub require_falling: bool,
    /// Downward speed that counts as falling.
    pub min_fall_speed: f32,
    /// Send `JumpFall` when the behavior graph keeps refusing to open, which
    /// happens when airborne outside of the jump states.
    pub force_fall_state: bool,

    /// Vertical speed while gliding (negative = down).
    pub fall_speed: f32,
    /// Vertical speed while a gale effect is active (positive = up).
    pub gale_speed: f32,
    /// Seconds to ease from the current speed to `fall_speed`.
    pub open_blend_seconds: f32,
    /// Seconds to ease from the current speed to `gale_speed`.
    pub gale_blend_seconds: f32,
    /// Speeds used while a bool animation variable is set. The last match wins.
    pub fall_states: Vec<FallState>,

    /// Add the first available item of `glider_items` to the inventory when the
    /// key is pressed in the air without a glider.
    pub auto_give_glider: bool,
    /// Stamina / magicka cost and lift cooldowns of "Skyrim's Paraglider - ONE".
    pub glide_cost: GlideCost,
    /// Items that allow gliding, as `Plugin.esp|0xLocalFormId`.
    pub glider_items: Vec<String>,
    /// Magic effects that lift the glider, as `Plugin.esp|0xLocalFormId`.
    pub gale_effects: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GlideCost {
    /// Leave it to the add-on (Shift + equip the glider).
    #[default]
    Unchanged,
    On,
    Off,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FallState {
    pub animation_variable: String,
    pub fall_speed: f32,
    pub gale_speed: f32,
}

impl Default for Config {
    fn default() -> Self {
        let form = |id: &str| format!("Paragliding.esp|{id}");
        Self {
            enabled: true,
            locale: String::new(),
            debug_log: false,
            // The game's own keys for Activate.
            keyboard: KeyBinding::press(Key::E),
            gamepad: KeyBinding::press(Key::GamepadA),
            tap_window_seconds: 0.25,
            hold_seconds: 0.5,
            toggle: true,
            require_falling: true,
            min_fall_speed: 0.2,
            force_fall_state: true,
            fall_speed: -2.3,
            gale_speed: 15.0,
            open_blend_seconds: 0.67,
            gale_blend_seconds: 1.67,
            fall_states: vec![
                FallState {
                    animation_variable: "bIsFallingMoving".into(),
                    fall_speed: -5.1,
                    gale_speed: 15.0,
                },
                FallState {
                    animation_variable: "bAccelerateFall".into(),
                    fall_speed: -15.1,
                    gale_speed: 15.0,
                },
            ],
            auto_give_glider: false,
            glide_cost: GlideCost::Unchanged,
            // Paraglider, then the gliders "Skyrim's Paraglider - ONE" adds:
            // levitation gem, enchanted broom, sky lantern.
            glider_items: ["0x802", "0x1173C", "0x11747", "0x11749"].map(form).into(),
            gale_effects: vec![form("0x10C68")],
        }
    }
}

impl Config {
    /// # Errors
    /// Returns the JSON error when `text` is not a valid settings file.
    pub fn from_json(text: &str) -> Result<Self, serde_json::Error> {
        // Notepad and similar editors may add a BOM.
        let mut config: Self = serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
        config.sanitize();
        Ok(config)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("settings contain only JSON-safe types")
    }

    /// Keeps hand-edited values inside a range the physics can handle.
    pub fn sanitize(&mut self) {
        let speed = |v: &mut f32| *v = v.clamp(-100.0, 100.0);
        speed(&mut self.fall_speed);
        speed(&mut self.gale_speed);
        for state in &mut self.fall_states {
            speed(&mut state.fall_speed);
            speed(&mut state.gale_speed);
        }
        self.min_fall_speed = self.min_fall_speed.clamp(0.0, 20.0);
        self.tap_window_seconds = self.tap_window_seconds.clamp(0.05, 2.0);
        self.hold_seconds = self.hold_seconds.clamp(0.05, 5.0);
        self.open_blend_seconds = self.open_blend_seconds.clamp(0.0, 10.0);
        self.gale_blend_seconds = self.gale_blend_seconds.clamp(0.0, 10.0);
    }

    /// Vertical speed to reach. `is_set` reads a bool animation variable.
    pub fn target_speed(&self, gale: bool, is_set: impl Fn(&str) -> bool) -> f32 {
        let (fall, lift) = self
            .fall_states
            .iter()
            .rev()
            .find(|state| is_set(&state.animation_variable))
            .map_or((self.fall_speed, self.gale_speed), |state| {
                (state.fall_speed, state.gale_speed)
            });
        if gale { lift } else { fall }
    }
}

/// Splits `Plugin.esp|0x802` into the plugin name and the local form id.
pub fn parse_form(text: &str) -> Option<(&str, u32)> {
    let (plugin, id) = text.split_once('|')?;
    let (plugin, id) = (plugin.trim(), id.trim());
    let id = match id.strip_prefix("0x").or_else(|| id.strip_prefix("0X")) {
        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
        None => id.parse().ok()?,
    };
    (!plugin.is_empty()).then_some((plugin, id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::binding::Gesture;

    #[test]
    fn json_round_trip() {
        let config = Config {
            toggle: false,
            fall_speed: -4.0,
            ..Config::default()
        };
        assert_eq!(Config::from_json(&config.to_json()).unwrap(), config);
    }

    #[test]
    fn reads_key_bindings() {
        let config = Config::from_json(
            r#"{"keyboardBinding": {"combo": ["LShift", "E"]},
                "gamepadBinding": {"combo": {"keys": [], "taps": 2}, "gesture": "hold"}}"#,
        )
        .unwrap();
        assert_eq!(config.keyboard.combo.keys().len(), 2);
        assert_eq!(
            (config.gamepad.combo.taps(), config.gamepad.gesture),
            (2, Gesture::Hold)
        );
        assert_eq!(Config::from_json(&config.to_json()).unwrap(), config);
    }

    /// 0.1.0 imported "glide while held" unasked, which looked like the glider
    /// closing at once.
    #[test]
    fn drops_the_controls_of_0_1_0() {
        let old = r#"{"toggle": false, "activateEvent": "Activate", "importIni": false,
            "keyboard": {"combo": [], "gesture": "press"}}"#;
        assert_eq!(Config::from_json(old).unwrap(), Config::default());
    }

    #[test]
    fn missing_fields_use_defaults_and_bom_is_ignored() {
        let config = Config::from_json("\u{feff}{\"galeSpeed\": 30.0}").unwrap();
        assert_eq!(
            config,
            Config {
                gale_speed: 30.0,
                ..Config::default()
            }
        );
    }

    #[test]
    fn out_of_range_values_are_clamped() {
        let config = Config::from_json(r#"{"fallSpeed": -9999, "openBlendSeconds": -1}"#).unwrap();
        assert_eq!(
            (config.fall_speed, config.open_blend_seconds),
            (-100.0, 0.0)
        );
    }

    #[test]
    fn last_matching_fall_state_wins() {
        let config = Config::default();
        assert_eq!(config.target_speed(false, |_| false), -2.3);
        assert_eq!(
            config.target_speed(false, |v| v == "bIsFallingMoving"),
            -5.1
        );
        assert_eq!(config.target_speed(false, |_| true), -15.1);
        assert_eq!(config.target_speed(true, |_| false), 15.0);
    }

    #[test]
    fn parses_forms() {
        assert_eq!(
            parse_form("Paragliding.esp|0x802"),
            Some(("Paragliding.esp", 0x802))
        );
        assert_eq!(parse_form("a.esp | 2050"), Some(("a.esp", 2050)));
        assert_eq!(parse_form("a.esp"), None);
        assert_eq!(parse_form("|0x1"), None);
    }
}
