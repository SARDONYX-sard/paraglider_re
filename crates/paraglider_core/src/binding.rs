//! Key bindings: chords, multi-taps and holds, on top of `ech_core`.

use ech_core::detector::{ComboDetector, Fired};
pub use ech_core::{
    combo::{KeyCombo, MAX_TAPS},
    keys::Key,
    recorder::{RecordResult, Recorder},
};
use serde::{Deserialize, Serialize};

use crate::config::Config;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Gesture {
    /// Fires when the keys go down (after the last tap).
    #[default]
    Press,
    /// Fires after the keys were held for `holdSeconds`.
    Hold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct KeyBinding {
    /// Keys held together and their tap count. Without keys the device is unused.
    pub combo: KeyCombo,
    pub gesture: Gesture,
}

impl KeyBinding {
    /// A single press of one key.
    pub fn press(key: Key) -> Self {
        Self {
            combo: KeyCombo::new(&[key], 1),
            gesture: Gesture::Press,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    /// Keyboard and mouse.
    Keyboard,
    Gamepad,
}

impl Device {
    pub const fn of(key: Key) -> Self {
        if key.is_gamepad() {
            Self::Gamepad
        } else {
            Self::Keyboard
        }
    }
}

/// Turns key edges into "pressed" and "held" for [`crate::flight`].
#[derive(Debug, Default)]
pub struct KeyInput {
    bindings: [KeyBinding; 2],
    detector: ComboDetector<Gesture>,
    pressed: bool,
}

impl KeyInput {
    pub fn configure(&mut self, config: &Config) {
        self.bindings = [config.keyboard, config.gamepad];
        self.detector.tap_window = f64::from(config.tap_window_seconds);
        self.detector.hold_threshold = f64::from(config.hold_seconds);
        self.detector.clear_bindings();
        for binding in self.bindings {
            self.detector.bind(binding.combo, binding.gesture);
        }
    }

    /// `accept` is false while the game is paused or in a menu: presses are
    /// ignored then, but releases still count.
    pub fn on_key(&mut self, key: Key, down: bool, accept: bool, now: f64) {
        if down && !accept {
            return;
        }
        let fired = self.detector.on_key(key, down, now);
        self.collect(&fired);
    }

    fn collect(&mut self, fired: &[Fired<Gesture>]) {
        use ech_core::detector::Gesture as Detected;
        self.pressed |= fired.iter().any(|fired| {
            matches!(
                (fired.action, fired.gesture),
                (Gesture::Press, Detected::Press) | (Gesture::Hold, Detected::Hold)
            )
        });
    }

    /// Whether a binding fired since the last call. Call every frame.
    pub fn take_pressed(&mut self, now: f64) -> bool {
        let fired = self.detector.tick(now);
        self.collect(&fired);
        core::mem::take(&mut self.pressed)
    }

    /// Whether all keys of a binding are down.
    pub fn is_held(&self) -> bool {
        let down = self.detector.held_keys();
        self.bindings.iter().any(|binding| {
            let keys = binding.combo.keys();
            !keys.is_empty() && keys.iter().all(|key| down.contains(key))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(keys: &[Key], taps: u8, gesture: Gesture) -> KeyInput {
        let mut input = KeyInput::default();
        input.configure(&Config {
            keyboard: KeyBinding {
                combo: KeyCombo::new(keys, taps),
                gesture,
            },
            ..Config::default()
        });
        input
    }

    impl KeyInput {
        fn feed(&mut self, key: Key, down: bool, now: f64) -> bool {
            self.on_key(key, down, true, now);
            self.take_pressed(now)
        }
    }

    #[test]
    fn keyboard_and_gamepad_work_side_by_side() {
        let mut input = KeyInput::default();
        input.configure(&Config::default());
        for key in [Key::E, Key::GamepadA] {
            assert!(input.feed(key, true, 0.0));
            assert!(input.is_held());
            input.feed(key, false, 0.1);
            assert!(!input.is_held());
        }
        assert!(!input.feed(Key::Q, true, 0.2));
    }

    #[test]
    fn device_without_keys_is_unused() {
        let mut input = input(&[], 1, Gesture::Press);
        assert!(!input.feed(Key::E, true, 0.0));
        assert!(!input.is_held());
        assert!(input.feed(Key::GamepadA, true, 0.1));
    }

    #[test]
    fn double_tap_and_long_press() {
        let mut double = input(&[Key::E], 2, Gesture::Press);
        assert!(!double.feed(Key::E, true, 0.0));
        double.feed(Key::E, false, 0.05);
        assert!(double.feed(Key::E, true, 0.1));

        let mut hold = input(&[Key::E], 1, Gesture::Hold);
        assert!(!hold.feed(Key::E, true, 0.0));
        assert!(!hold.take_pressed(0.3));
        assert!(hold.take_pressed(0.5));
        assert!(!hold.take_pressed(1.0));
    }

    #[test]
    fn slow_taps_and_short_holds_do_not_fire() {
        let mut double = input(&[Key::E], 2, Gesture::Press);
        double.feed(Key::E, true, 0.0);
        double.feed(Key::E, false, 0.05);
        assert!(!double.feed(Key::E, true, 1.0));

        let mut hold = input(&[Key::E], 1, Gesture::Hold);
        hold.feed(Key::E, true, 0.0);
        hold.feed(Key::E, false, 0.2);
        assert!(!hold.take_pressed(1.0));
    }

    #[test]
    fn chord_needs_all_keys() {
        let mut input = input(&[Key::LShift, Key::Q], 1, Gesture::Press);
        assert!(!input.feed(Key::Q, true, 0.1));
        assert!(input.feed(Key::LShift, true, 0.2));
        assert!(input.is_held());
        input.feed(Key::Q, false, 0.3);
        assert!(!input.is_held());
    }

    /// `Input.TapKey` of scripts may go down and up within one frame.
    #[test]
    fn press_and_release_in_one_frame_is_kept() {
        let mut input = input(&[Key::E], 1, Gesture::Press);
        input.on_key(Key::E, true, true, 0.0);
        input.on_key(Key::E, false, true, 0.0);
        assert!(input.take_pressed(0.0));
    }

    #[test]
    fn presses_in_menus_are_ignored_but_releases_count() {
        let mut input = input(&[Key::E], 1, Gesture::Press);
        input.on_key(Key::E, true, false, 0.0);
        assert!(!input.take_pressed(0.0));
        input.on_key(Key::E, true, true, 1.0);
        input.on_key(Key::E, false, false, 1.1);
        assert!(!input.is_held());
    }
}
