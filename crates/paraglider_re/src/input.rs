//! Feeds the engine's button events to the key bindings.

use std::{
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use libskyrim::{
    re::{ButtonEvent, ControlMap, INPUT_CONTEXT_ID, INPUT_DEVICE, UI},
    sdk::{events::input, gameplay::input::top_context_is_gameplay},
    skse_error,
};
use paraglider_core::binding::{Device, Key, KeyCombo, KeyInput, RecordResult, Recorder};

use crate::settings;

#[derive(Default)]
struct State {
    keys: KeyInput,
    generation: u32,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Mutex::default);

/// Locks the state after bringing it up to date with the settings.
fn lock() -> MutexGuard<'static, State> {
    let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((config, generation)) = settings::newer_than(state.generation) {
        state.keys.configure(&config);
        state.generation = generation;
    }
    state
}

fn now() -> f64 {
    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    START.elapsed().as_secs_f64()
}

/// Whether the binding fired since the last call.
pub fn take_pressed() -> bool {
    lock().keys.take_pressed(now())
}

pub fn is_held() -> bool {
    lock().keys.is_held()
}

pub fn install() {
    let subscription = input::subscribe(|events| {
        let accept = is_gameplay() && !recording::is_active();
        let mut state = lock();
        for button in events.buttons().filter(|b| b.is_down() || b.is_up()) {
            let Some(key) = key_of(button) else { continue };
            state.keys.on_key(key, button.is_down(), accept, now());
        }
    });
    match subscription {
        // Stays installed until the game exits.
        Ok(subscription) => core::mem::forget(subscription),
        Err(_) => skse_error!("Could not subscribe to input events"),
    }
}

/// Not paused, in a menu or in a dialogue.
fn is_gameplay() -> bool {
    unsafe { UI::get_singleton().as_ref() }.is_some_and(|ui| !ui.game_is_paused())
        && top_context_is_gameplay()
}

/// The key the game maps to a control like `Activate`.
pub fn control_key(control: &str, device: Device) -> Option<Key> {
    let map = unsafe { ControlMap::get_singleton().as_ref() }?;
    let code = |device| map.get_mapped_key(control, device, INPUT_CONTEXT_ID::kGameplay);
    match device {
        Device::Keyboard => Key::from_code(code(INPUT_DEVICE::kKeyboard))
            .or_else(|| Key::from_mouse_button(code(INPUT_DEVICE::kMouse))),
        Device::Gamepad => Key::from_gamepad_mask(code(INPUT_DEVICE::kGamepad)),
    }
}

fn key_of(button: &ButtonEvent) -> Option<Key> {
    let id = button.get_id_code();
    match button.as_id_event().get_device() {
        INPUT_DEVICE::kKeyboard => Key::from_code(id),
        INPUT_DEVICE::kMouse => Key::from_mouse_button(id),
        INPUT_DEVICE::kGamepad => Key::from_gamepad_mask(id),
        _ => None,
    }
}

/// Recording of a new key combination in the settings menu.
pub mod recording {
    use super::*;

    /// The menu calls [`poll`] every frame it is shown. Without it the
    /// recording expires, so closing the menu cancels it.
    const TIMEOUT: Duration = Duration::from_millis(500);

    struct Recording {
        device: Device,
        recorder: Recorder,
        result: Option<KeyCombo>,
        expires: Instant,
    }

    static RECORDING: Mutex<Option<Recording>> = Mutex::new(None);

    pub enum Status {
        /// Not recording for this device.
        Idle,
        /// The keys seen so far.
        Waiting(KeyCombo),
        Done(KeyCombo),
    }

    fn lock() -> MutexGuard<'static, Option<Recording>> {
        let mut recording = RECORDING.lock().unwrap_or_else(PoisonError::into_inner);
        recording.take_if(|recording| recording.expires < Instant::now());
        recording
    }

    pub fn is_active() -> bool {
        lock().is_some()
    }

    pub fn cancel() {
        *lock() = None;
    }

    pub fn start(device: Device) {
        let expires = Instant::now() + TIMEOUT;
        *lock() = Some(Recording {
            device,
            recorder: Recorder::new(),
            result: None,
            expires,
        });
    }

    pub fn poll(device: Device) -> Status {
        let mut guard = lock();
        let Some(recording) = guard.as_mut().filter(|r| r.device == device) else {
            return Status::Idle;
        };
        recording.expires = Instant::now() + TIMEOUT;
        if let Some(combo) = recording.result {
            *guard = None;
            return Status::Done(combo);
        }
        Status::Waiting(recording.recorder.peak())
    }

    /// Returns whether the key was used, so that the menu must not see it.
    pub fn on_button(button: &ButtonEvent) -> bool {
        let mut guard = lock();
        let Some(recording) = guard.as_mut().filter(|r| r.result.is_none()) else {
            return false;
        };
        let Some(key) = key_of(button) else {
            return false;
        };
        let down = button.is_down();
        if key == Key::Esc && recording.device == Device::Gamepad {
            if down {
                *guard = None;
            }
            return down;
        }
        // The left mouse button has to stay usable for "Cancel".
        if Device::of(key) != recording.device || key == Key::LMouse {
            return false;
        }
        // The menu must still see the release of a key that went down before
        // the recording, or it takes the key as stuck.
        if !down && !recording.recorder.peak().contains(key) {
            return false;
        }
        if down || button.is_up() {
            match recording.recorder.on_key(key, down, 1) {
                RecordResult::Pending => {}
                RecordResult::Done(combo) => recording.result = Some(combo),
                RecordResult::Cancelled => *guard = None,
            }
        }
        true
    }
}
