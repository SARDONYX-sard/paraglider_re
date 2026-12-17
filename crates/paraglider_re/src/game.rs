//! Connects the state machine to the player character.

use core::ptr;
use std::sync::{Mutex, PoisonError};

use libskyrim::{
    re::{ActorExt as _, ActorStateExt as _, IAnimationGraphManagerHolderExt as _},
    re::{
        BSContainerForEachResult, BSFixedString, EffectSetting, KNOCK_STATE_ENUM, PlayerCharacter,
        TESBoundObject, TESDataHandler, TESFaction, TESObjectMISC, hkVector4,
        hkpCharacterStateType,
    },
    sdk::ui::notifications::queue_notification,
    skse_error, skse_message, skse_warning,
};
use paraglider_core::{
    config::{Config, GlideCost, parse_form},
    flight::{Flight, Frame, Phase, Refusal},
};

use crate::{input, settings, translation};

/// Havok units per game unit.
const HAVOK_SCALE: f32 = 0.014_287_5;
/// How often the inventory is searched while the glider is in use.
const INVENTORY_SECONDS: f32 = 0.5;

/// `ParaGasOffFaction` of "Skyrim's Paraglider - ONE". Its members glide
/// without stamina / magicka cost and without lift cooldowns.
const FREE_GLIDE_FACTION: &str = "Paragliding.esp|0x1174C";
/// Cooldowns of Kyne's Wind and Tarhiel's Gale in the same add-on.
const COOLDOWN_EFFECTS: [&str; 2] = ["Paragliding.esp|0x11750", "Paragliding.esp|0x11752"];

/// Interned once; comparing and passing them is then free.
struct Names {
    start: BSFixedString,
    end: BSFixedString,
    jump_fall: BSFixedString,
    has_glider: BSFixedString,
    gliding: BSFixedString,
}

struct State {
    flight: Flight,
    names: Names,
    config: Config,
    generation: u32,
    items: Vec<*mut TESObjectMISC>,
    effects: Vec<*mut EffectSetting>,
    fall_states: Vec<(String, BSFixedString)>,
    /// Missing without the add-on.
    free_glide: Option<*mut TESFaction>,
    cooldowns: Vec<*mut EffectSetting>,
    /// The config changed or a save was loaded.
    cost_outdated: bool,
    has_glider: bool,
    inventory_age: f32,
}

// SAFETY: the pointers are game forms, which live until the game exits.
unsafe impl Send for State {}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// Shown in the settings menu.
#[derive(Debug, Clone, Copy, Default)]
pub struct Status {
    pub phase: Phase,
    pub airborne: bool,
    pub has_glider: bool,
    pub graph_supported: bool,
    pub vertical_speed: f32,
    /// The add-on with the glide cost is installed.
    pub has_glide_cost: bool,
}

static STATUS: Mutex<Option<Status>> = Mutex::new(None);

pub fn status() -> Option<Status> {
    *STATUS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Forgets the flight when another save is loaded.
pub fn reset() {
    if let Some(state) = STATE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_mut()
    {
        state.flight = Flight::default();
        state.cost_outdated = true;
        state.inventory_age = f32::INFINITY;
    }
    input::take_pressed();
}

pub fn update(player: &mut PlayerCharacter, delta: f32) {
    let mut guard = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let state = guard.get_or_insert_with(State::new);
    state.refresh_config();
    state.step(player, delta);
}

/// Looks up `Plugin.esp|0x802` style entries; missing ones are skipped.
fn resolve<T: libskyrim::re::FormCastable>(entries: &[String]) -> Vec<*mut T> {
    let Some(data) = (unsafe { TESDataHandler::get_singleton(false).as_ref() }) else {
        return Vec::new();
    };
    let mut forms = Vec::new();
    for entry in entries {
        let Some((plugin, id)) = parse_form(entry) else {
            skse_error!("Not a form (expected `Plugin.esp|0x802`): {entry}");
            continue;
        };
        let form = data.lookup_form_typed::<T>(id, plugin);
        if form.is_null() {
            skse_message!("{entry} is not in the load order");
        } else {
            forms.push(form);
        }
    }
    forms
}

impl State {
    fn new() -> Self {
        Self {
            flight: Flight::default(),
            names: Names {
                start: BSFixedString::from_str("StartPara"),
                end: BSFixedString::from_str("EndPara"),
                jump_fall: BSFixedString::from_str("JumpFall"),
                has_glider: BSFixedString::from_str("hasParaGlider"),
                gliding: BSFixedString::from_str("bParaGliding"),
            },
            config: Config::default(),
            generation: 0,
            items: Vec::new(),
            effects: Vec::new(),
            fall_states: Vec::new(),
            free_glide: None,
            cooldowns: Vec::new(),
            cost_outdated: true,
            has_glider: false,
            inventory_age: f32::INFINITY,
        }
    }

    fn refresh_config(&mut self) {
        let Some((config, generation)) = settings::newer_than(self.generation) else {
            return;
        };
        let first = self.generation == 0;
        if first || config.glider_items != self.config.glider_items {
            self.items = resolve(&config.glider_items);
            self.inventory_age = f32::INFINITY;
        }
        if first || config.gale_effects != self.config.gale_effects {
            self.effects = resolve(&config.gale_effects);
        }
        if first {
            self.free_glide = resolve(&[FREE_GLIDE_FACTION.to_owned()]).pop();
            self.cooldowns = resolve(&COOLDOWN_EFFECTS.map(str::to_owned));
        }
        self.cost_outdated = true;
        let intern = |name: &String| (name.clone(), BSFixedString::from_str(name));
        self.fall_states = config
            .fall_states
            .iter()
            .map(|s| intern(&s.animation_variable))
            .collect();
        self.config = config;
        self.generation = generation;
    }

    fn step(&mut self, player: &mut PlayerCharacter, delta: f32) {
        let pressed = input::take_pressed();
        let Some(controller) = (unsafe { player.get_char_controller().as_mut() }) else {
            self.flight = Flight::default(); // 3D is not loaded
            return;
        };

        let airborne = matches!(
            controller.context.current_state,
            hkpCharacterStateType::InAir | hkpCharacterStateType::Jumping
        );
        let mut velocity = hkVector4::zero();
        controller.get_linear_velocity_impl(&mut velocity);

        let mut graph_gliding = false;
        let graph_supported =
            player.get_graph_variable_bool(&self.names.gliding, &mut graph_gliding);

        self.inventory_age += delta;
        let in_use = self.flight.phase() != Phase::Closed;
        if pressed || (in_use && self.inventory_age >= INVENTORY_SECONDS) {
            self.has_glider = self.find_glider(player);
            self.inventory_age = 0.0;
            self.cost_outdated = true; // the add-on can toggle it at any time
        }

        // Before `StartPara`, so that the add-on's script already sees it.
        if core::mem::take(&mut self.cost_outdated) {
            self.apply_glide_cost(player);
        }

        let gale = in_use
            && self
                .effects
                .iter()
                .any(|&effect| player.as_magic_target().has_magic_effect(effect));
        let target_speed = self.config.target_speed(gale, |variable| {
            let name = self.fall_states.iter().find(|(name, _)| name == variable);
            let mut set = false;
            in_use
                && name.is_some_and(|(_, name)| player.get_graph_variable_bool(name, &mut set))
                && set
        });

        let frame = Frame {
            delta,
            pressed,
            held: input::is_held(),
            airborne,
            blocked: player.is_dead(false)
                || player.is_swimming()
                || player.is_on_mount()
                || player.get_knock_state() != KNOCK_STATE_ENUM::Normal,
            vertical_speed: velocity.quad.values[2],
            has_glider: self.has_glider,
            graph_supported,
            graph_gliding,
            target_speed,
            gale,
        };
        let before = self.flight.phase();
        let mut actions = self.flight.step(&self.config, &frame);
        if actions.refused == Some(Refusal::NoGlider)
            && self.config.auto_give_glider
            && graph_supported
            && self.give_glider(player)
        {
            // Same frame again, so that this key press already opens it.
            let frame = Frame {
                delta: 0.0,
                has_glider: true,
                ..frame
            };
            actions = self.flight.step(&self.config, &frame);
        }

        // Always logged, so that a glider that closes by itself can be explained.
        let after = self.flight.phase();
        if let Some(reason) = actions.closing {
            skse_message!("Closing the glider: {reason:?}");
        }
        if self.config.debug_log {
            if pressed || before != after {
                skse_message!("{before:?} -> {after:?} {frame:?}");
            }
            if actions.send_force_fall {
                skse_message!("StartPara refused, forcing the fall state");
            }
        }

        if actions.send_force_fall {
            player.notify_animation_graph(&self.names.jump_fall);
        }
        if actions.send_start {
            // The graph only accepts `StartPara` while this is 1. Scripts set
            // it when the item is picked up, but it is lost on a race change
            // and can end up 0 when gliders are swapped.
            player.set_graph_variable_int(&self.names.has_glider, 1);
            player.notify_animation_graph(&self.names.start);
        }
        if actions.send_end {
            player.notify_animation_graph(&self.names.end);
        }
        if let Some(speed) = actions.vertical_speed {
            velocity.quad.values[2] = speed;
            controller.set_linear_velocity_impl(&velocity);

            // Fall damage is measured from here, so it must follow the glider
            // down all the way and not only be reset when it closes.
            let mut position = hkVector4::zero();
            controller.get_position_impl(&mut position, false);
            controller.fall_start_height = position.quad.values[2] / HAVOK_SCALE;
            controller.fall_time = 0.0;
        }
        match actions.refused {
            Some(Refusal::NoBehavior) => {
                skse_warning!("The behavior graph has no paraglider patch");
                queue_notification(&translation::get().notify_not_patched);
            }
            Some(Refusal::NoGlider) if self.config.debug_log => {
                skse_message!("No glider in the inventory");
            }
            _ => {}
        }

        *STATUS.lock().unwrap_or_else(PoisonError::into_inner) = Some(Status {
            phase: self.flight.phase(),
            airborne,
            has_glider: self.has_glider,
            graph_supported,
            vertical_speed: frame.vertical_speed,
            has_glide_cost: self.free_glide.is_some(),
        });
    }

    /// Does what Shift + equipping the glider does in the add-on.
    fn apply_glide_cost(&self, player: &mut PlayerCharacter) {
        let Some(faction) = self.free_glide else {
            return;
        };
        let free = match self.config.glide_cost {
            GlideCost::Unchanged => return,
            GlideCost::On => false,
            GlideCost::Off => true,
        };
        if player.is_in_faction(faction) == free {
            return;
        }
        if free {
            player.add_to_faction(faction, 0);
            self.end_cooldowns(player);
        } else {
            player.remove_from_faction(faction);
        }
        skse_message!("Glide cost: {:?}", self.config.glide_cost);
    }

    /// A running cooldown would otherwise last up to 30 minutes.
    fn end_cooldowns(&self, player: &mut PlayerCharacter) {
        // Collected first, because dispelling changes the list.
        let mut running = Vec::new();
        player.as_magic_target().visit_active_effects(|effect| {
            let base = unsafe { effect.as_ref() }.map(|effect| effect.get_base_object());
            if base.is_some_and(|base| self.cooldowns.contains(&base)) {
                running.push(effect);
            }
            BSContainerForEachResult::Continue
        });
        for effect in running {
            // SAFETY: just taken from the player's list, on the game thread.
            unsafe { (*effect).dispel(true) };
        }
    }

    /// Adds the first glider of the list. Returns whether the player has it.
    fn give_glider(&mut self, player: &mut PlayerCharacter) -> bool {
        let Some(&item) = self.items.first() else {
            skse_warning!("No entry of gliderItems is in the load order, cannot add a glider");
            return false;
        };
        player.add_object_to_container(item.cast(), ptr::null_mut(), 1, ptr::null_mut());
        self.has_glider = player.get_item_count(item.cast()) > 0;
        if self.has_glider {
            skse_message!("Added a glider to the inventory");
        } else {
            skse_error!("Could not add a glider to the inventory");
        }
        self.has_glider
    }

    /// Searches the inventory, because `hasParaGlider` can wrongly be 0 (see
    /// `send_start`). When it is set it counts too, for add-ons with their own
    /// items; their scripts clear it when the item is gone.
    fn find_glider(&self, player: &mut PlayerCharacter) -> bool {
        if self
            .items
            .iter()
            .any(|&item| player.get_item_count(item.cast::<TESBoundObject>()) > 0)
        {
            return true;
        }
        let mut value = 0;
        player.get_graph_variable_int(&self.names.has_glider, &mut value) && value != 0
    }
}
