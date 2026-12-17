//! Game-independent part of the paraglider: settings ([`config`]), key bindings
//! ([`binding`]) and the open/glide/close state machine ([`flight`]).
//! [`legacy_ini`] takes over the settings of the older plugins.

pub mod binding;
pub mod config;
pub mod flight;
pub mod legacy_ini;
pub mod texts;
