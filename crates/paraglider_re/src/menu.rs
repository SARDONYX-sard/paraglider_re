//! Settings page in [SKSE Menu Framework](https://www.nexusmods.com/skyrimspecialedition/mods/120352).
//! The framework is optional; without it the JSON file is the only interface.

use core::ffi::{CStr, c_void};
use std::ffi::CString;
use std::sync::Mutex;

use libskyrim::{sdk::events::input::InputEvents, skse_error, skse_message};
use paraglider_core::{
    binding::{Device, Gesture, KeyBinding, KeyCombo},
    config::{Config, GlideCost},
    flight::Phase,
    texts::{Texts, fill},
};
use skse_menu_framework::{self as smf, Registration, sys};

use crate::{game, input::recording, settings, translation};

/// ImGui exports used below. A missing one would panic while drawing.
const REQUIRED: [&CStr; 13] = [
    c"igTextV",
    c"igSeparatorText",
    c"igSameLine",
    c"igButton",
    c"igCheckbox",
    c"igSliderFloat",
    c"igCombo_Str_arr",
    c"igSetNextItemWidth",
    c"igBeginDisabled",
    c"igEndDisabled",
    c"igIsAnyItemActive",
    c"igPushID_Int",
    c"igPopID",
];

/// Result of the last import or export.
static LEGACY_MESSAGE: Mutex<String> = Mutex::new(String::new());

static INPUT_REGISTRATION: Mutex<Option<Registration>> = Mutex::new(None);

pub fn install() {
    if !smf::is_loaded() {
        skse_message!("SKSE Menu Framework is not installed; edit the JSON file instead");
        return;
    }
    if let Some(name) = REQUIRED.into_iter().find(|name| !smf::has_export(name)) {
        skse_error!("SKSE Menu Framework has no export {name:?}; no settings page");
        return;
    }
    let texts = translation::get();
    smf::set_section(&texts.menu_section);
    smf::add_section_item(&texts.menu_settings, render);
    *INPUT_REGISTRATION.lock().unwrap_or_else(|e| e.into_inner()) = smf::add_input_event(on_input);
    skse_message!(
        "Added the settings page to SKSE Menu Framework {}",
        smf::version()
    );
}

/// Sees the keys while the menu is open. Returns whether to hide them from the
/// menu, which is wanted while keys are recorded.
unsafe extern "system" fn on_input(events: *mut c_void) -> bool {
    // SAFETY: the framework passes the engine's `InputEvent` list.
    let events = unsafe { InputEvents::from_raw(events.cast()) };
    let mut used = false;
    for button in events.buttons() {
        used |= recording::on_button(button);
    }
    used
}

// Thin safe wrappers; only called inside `render`, where ImGui has a frame.

fn text(text: &str) {
    unsafe { smf::text(text) };
}

fn cstring(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

/// ImGui identifies a widget by its label. The fixed `id` after `###` keeps
/// widgets apart even when a translation uses one text twice.
fn label(text: &str, id: &str) -> CString {
    cstring(&format!("{text}###{id}"))
}

fn section(text: &str) {
    unsafe { sys::igSeparatorText(cstring(text).as_ptr()) };
}

fn same_line() {
    unsafe { sys::igSameLine(0.0, -1.0) };
}

fn button(text: &str, id: &str) -> bool {
    let label = label(text, id);
    unsafe { sys::igButton(label.as_ptr(), sys::ImVec2 { x: 0.0, y: 0.0 }) }
}

fn checkbox(text: &str, id: &str, value: &mut bool) {
    unsafe { sys::igCheckbox(label(text, id).as_ptr(), value) };
}

fn slider(text: &str, id: &str, value: &mut f32, min: f32, max: f32) {
    let label = label(text, id);
    unsafe { sys::igSliderFloat(label.as_ptr(), value, min, max, c"%.2f".as_ptr(), 0) };
}

/// Returns the newly chosen index. `index` may be -1 for "none of them".
fn choice(text: &str, id: &str, names: &[&str], mut index: i32) -> Option<usize> {
    let label = label(text, id);
    let names: Vec<_> = names.iter().map(|name| cstring(name)).collect();
    let pointers: Vec<_> = names.iter().map(|name| name.as_ptr()).collect();
    let count = names.len() as i32;
    let changed =
        unsafe { sys::igCombo_Str_arr(label.as_ptr(), &mut index, pointers.as_ptr(), count, -1) };
    changed.then(|| usize::try_from(index).ok()).flatten()
}

/// Tap count and gesture in the order of the list.
const PRESS_TYPES: [(u8, Gesture); 4] = [
    (1, Gesture::Press),
    (2, Gesture::Press),
    (3, Gesture::Press),
    (1, Gesture::Hold),
];

/// Keys and press type of one device.
fn key_binding(texts: &Texts, device: Device, name: &str, binding: &mut KeyBinding) {
    unsafe { sys::igPushID_Int(device as i32) };
    match recording::poll(device) {
        recording::Status::Idle => {
            if binding.combo.is_empty() {
                text(&format!("{name}: {}", texts.not_set));
            } else {
                text(&format!("{name}: {}", binding.combo.chord().display()));
            }
            if button(&texts.record, "record") {
                recording::start(device);
            }
            same_line();
            if button(&texts.clear, "clear") {
                binding.combo = KeyCombo::NONE.with_taps(binding.combo.taps());
            }
        }
        recording::Status::Waiting(keys) => {
            if keys.is_empty() {
                text(&format!("{name}: {}", texts.record_hint));
            } else {
                text(&format!("{name}: {} ...", keys.display()));
            }
            if button(&texts.cancel, "cancel") {
                recording::cancel();
            }
        }
        recording::Status::Done(keys) => {
            binding.combo = keys.with_taps(binding.combo.taps());
            text(&format!("{name}: {}", keys.display()));
        }
    }
    same_line();
    unsafe { sys::igSetNextItemWidth(220.0) };
    // -1 (empty box) for a mix that only the JSON file can set.
    let current = PRESS_TYPES
        .iter()
        .position(|&press_type| press_type == (binding.combo.taps(), binding.gesture))
        .map_or(-1, |index| index as i32);
    let names = [
        texts.press.as_str(),
        &texts.double_tap,
        &texts.triple_tap,
        &texts.long_press,
    ];
    if let Some(index) = choice("", "press", &names, current) {
        let (taps, gesture) = PRESS_TYPES[index];
        binding.combo = binding.combo.with_taps(taps);
        binding.gesture = gesture;
    }
    unsafe { sys::igPopID() };
}

unsafe extern "system" fn render() {
    use core::sync::atomic::{AtomicBool, Ordering};
    static UNSAVED: AtomicBool = AtomicBool::new(false);

    let before = settings::get();
    let mut config = before.clone();

    let texts = translation::get();
    status(&texts);
    controls(&texts, &mut config);
    flight(&texts, &mut config);

    section(&texts.other);
    language(&texts, &mut config.locale);
    checkbox(&texts.enabled, "enabled", &mut config.enabled);
    checkbox(
        &texts.auto_give_glider,
        "auto_give_glider",
        &mut config.auto_give_glider,
    );
    glide_cost(&texts, &mut config.glide_cost);
    checkbox(&texts.debug_log, "debug_log", &mut config.debug_log);
    if button(&texts.reset, "reset") {
        config = Config {
            locale: config.locale,
            ..Config::default()
        };
    }
    same_line();
    if button(&texts.reload, "reload") {
        settings::load();
        translation::load(&settings::get().locale);
        return;
    }

    if config.locale != before.locale {
        translation::load(&config.locale);
    }
    if config != before {
        settings::set(config);
        UNSAVED.store(true, Ordering::Relaxed);
    }
    // Applied at once, but written only after a slider is released.
    if !unsafe { sys::igIsAnyItemActive() } && UNSAVED.swap(false, Ordering::Relaxed) {
        settings::save();
    }

    // Last, because it reads and replaces the settings itself.
    legacy(&texts);
}

/// Disabled when the loaded game does not have the add-on.
fn glide_cost(texts: &Texts, cost: &mut GlideCost) {
    const COSTS: [GlideCost; 3] = [GlideCost::Unchanged, GlideCost::On, GlideCost::Off];
    let names = [
        texts.cost_unchanged.as_str(),
        &texts.cost_on,
        &texts.cost_off,
    ];
    let missing = game::status().is_some_and(|status| !status.has_glide_cost);
    unsafe { sys::igBeginDisabled(missing) };
    let current = COSTS
        .iter()
        .position(|c| c == cost)
        .map_or(-1, |i| i as i32);
    if let Some(index) = choice(&texts.glide_cost, "glide_cost", &names, current) {
        *cost = COSTS[index];
    }
    unsafe { sys::igEndDisabled() };
}

/// English and every file in `locales/`.
fn language(texts: &Texts, locale: &mut String) {
    let locales = translation::locales();
    let mut names = vec!["English"];
    names.extend(locales.iter().map(String::as_str));
    let current = if locale.is_empty() {
        0
    } else {
        // -1 (empty box) when the file is gone.
        locales
            .iter()
            .position(|name| name == locale)
            .map_or(-1, |index| index as i32 + 1)
    };
    if let Some(index) = choice(&texts.language, "language", &names, current) {
        *locale = match index.checked_sub(1) {
            Some(index) => locales[index].clone(),
            None => String::new(),
        };
    }
}

fn status(texts: &Texts) {
    section(&texts.status);
    let Some(status) = game::status() else {
        text(&texts.no_game);
        return;
    };
    let phase = match status.phase {
        Phase::Closed => &texts.phase_closed,
        Phase::Opening => &texts.phase_opening,
        Phase::Gliding => &texts.phase_gliding,
        Phase::Closing => &texts.phase_closing,
    };
    let place = if status.airborne {
        &texts.in_the_air
    } else {
        &texts.on_the_ground
    };
    let speed = format!("{:.1}", status.vertical_speed);
    let values = [
        ("phase", phase.as_str()),
        ("place", place),
        ("speed", &speed),
    ];
    text(&fill(&texts.status_line, &values));
    text(if status.has_glider {
        &texts.glider_found
    } else {
        &texts.glider_not_found
    });
    if !status.graph_supported {
        text(&texts.not_patched);
    }
}

fn controls(texts: &Texts, config: &mut Config) {
    section(&texts.controls);
    key_binding(
        texts,
        Device::Keyboard,
        &texts.keyboard,
        &mut config.keyboard,
    );
    key_binding(texts, Device::Gamepad, &texts.gamepad, &mut config.gamepad);

    // Only the settings that matter for the chosen press types.
    let bindings = [config.keyboard, config.gamepad];
    if bindings.iter().any(|binding| binding.combo.taps() > 1) {
        slider(
            &texts.tap_window,
            "tap_window",
            &mut config.tap_window_seconds,
            0.05,
            1.0,
        );
    }
    if bindings.iter().any(|b| b.gesture == Gesture::Hold) {
        slider(
            &texts.long_press_time,
            "long_press_time",
            &mut config.hold_seconds,
            0.05,
            3.0,
        );
    }

    let modes = [texts.glide_toggle.as_str(), &texts.glide_held];
    if let Some(index) = choice(
        &texts.glide_mode,
        "glide_mode",
        &modes,
        i32::from(!config.toggle),
    ) {
        config.toggle = index == 0;
    }
}

/// Import from and export to the INI of the original / NG version.
fn legacy(texts: &Texts) {
    section(&texts.legacy);
    let mut message = LEGACY_MESSAGE.lock().unwrap_or_else(|e| e.into_inner());
    unsafe { sys::igBeginDisabled(!settings::ini_exists()) };
    let import = button(&texts.import, "import");
    unsafe { sys::igEndDisabled() };
    same_line();
    if import {
        *message = settings::import_ini();
        settings::save();
    }
    if button(&texts.export, "export") {
        *message = settings::export_ini();
    }
    if !message.is_empty() {
        text(&message);
    }
}

fn flight(texts: &Texts, config: &mut Config) {
    section(&texts.flight);
    slider(
        &texts.glide_speed,
        "glide_speed",
        &mut config.fall_speed,
        -30.0,
        0.0,
    );
    slider(
        &texts.gale_speed,
        "gale_speed",
        &mut config.gale_speed,
        0.0,
        60.0,
    );
    slider(
        &texts.open_blend,
        "open_blend",
        &mut config.open_blend_seconds,
        0.0,
        5.0,
    );
    slider(
        &texts.gale_blend,
        "gale_blend",
        &mut config.gale_blend_seconds,
        0.0,
        5.0,
    );
    checkbox(
        &texts.require_falling,
        "require_falling",
        &mut config.require_falling,
    );
    slider(
        &texts.min_fall_speed,
        "min_fall_speed",
        &mut config.min_fall_speed,
        0.0,
        10.0,
    );
    checkbox(
        &texts.force_fall_state,
        "force_fall_state",
        &mut config.force_fall_state,
    );

    section(&texts.fall_states);
    for (index, state) in config.fall_states.iter_mut().enumerate() {
        unsafe { sys::igPushID_Int(index as i32) };
        text(&state.animation_variable);
        slider(
            &texts.glide_speed,
            "glide_speed",
            &mut state.fall_speed,
            -60.0,
            0.0,
        );
        slider(
            &texts.gale_speed,
            "gale_speed",
            &mut state.gale_speed,
            0.0,
            60.0,
        );
        unsafe { sys::igPopID() };
    }
}
