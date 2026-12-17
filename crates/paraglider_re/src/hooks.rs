//! Per-frame hook. A vtable slot needs no code patching and no call-site
//! offset, so it works on every runtime supported by libskyrim.

use core::sync::atomic::{AtomicUsize, Ordering};

use libskyrim::{
    re::{Actor, PlayerCharacter},
    relocation, skse_message,
};

use crate::game;

type Update = extern "C" fn(*mut PlayerCharacter, f32);

static ORIGINAL_UPDATE: AtomicUsize = AtomicUsize::new(0);

pub fn install() {
    let vtable = PlayerCharacter::VTABLE[0].address();
    let original =
        relocation::write_vfunc(vtable, Actor::VFUNC_UPDATE, update as *const () as usize);
    ORIGINAL_UPDATE.store(original, Ordering::Release);
    skse_message!("Installed the player update hook");
}

extern "C" fn update(player: *mut PlayerCharacter, delta: f32) {
    let original = ORIGINAL_UPDATE.load(Ordering::Acquire);
    if original != 0 {
        // SAFETY: the slot held `PlayerCharacter::Update` before it was replaced.
        unsafe { core::mem::transmute::<usize, Update>(original)(player, delta) };
    }
    if let Some(player) = unsafe { player.as_mut() } {
        game::update(player, delta);
    }
}
