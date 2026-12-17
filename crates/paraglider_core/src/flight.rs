//! Open/glide/close state machine.
//!
//! The behavior graph decides whether the glider is really open: `StartPara`
//! is only accepted in the jump-fall states and is silently dropped anywhere
//! else. So a request is kept and repeated until the graph reports
//! `bParaGliding`, and the fall is only slowed while it does. Physics and
//! animation can therefore never disagree.

use crate::config::Config;

/// Delay between repeated requests to the behavior graph.
const RETRY_SECONDS: f32 = 0.1;
/// Refused this long: push the graph into its fall state (`JumpFall`).
const FORCE_FALL_SECONDS: f32 = 0.3;
/// Ground contact shorter than this is a bump, not a landing.
const LANDING_SECONDS: f32 = 0.1;
/// Time the landing animation gets to leave the glide state by itself.
const LANDING_GRACE_SECONDS: f32 = 0.5;
/// Give up closing after this long.
const CLOSE_TIMEOUT_SECONDS: f32 = 2.0;
/// A hitch must not skip a whole blend.
const MAX_DELTA_SECONDS: f32 = 0.1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Closed,
    /// Requested, the behavior graph has not accepted it yet.
    Opening,
    Gliding,
    /// Waiting for the behavior graph to leave the glide state.
    Closing,
}

/// What the game looks like this frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct Frame {
    pub delta: f32,
    /// The bound key went down since the last frame.
    pub pressed: bool,
    pub held: bool,
    pub airborne: bool,
    /// Dead, ragdolling, swimming, riding, ...
    pub blocked: bool,
    pub vertical_speed: f32,
    pub has_glider: bool,
    /// The behavior graph has the paraglider patch.
    pub graph_supported: bool,
    /// `bParaGliding`
    pub graph_gliding: bool,
    pub target_speed: f32,
    pub gale: bool,
}

/// What to do in the game after a [`Flight::step`].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Actions {
    pub send_start: bool,
    pub send_force_fall: bool,
    pub send_end: bool,
    /// Vertical speed to set. The fall distance must be reset together with it.
    pub vertical_speed: Option<f32>,
    /// Why a key press did nothing.
    pub refused: Option<Refusal>,
    /// Why the glider starts to close, for the log.
    pub closing: Option<CloseReason>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseReason {
    /// Pressed again in toggle mode.
    KeyPressed,
    /// Released in "glide while held" mode.
    KeyReleased,
    Landed,
    /// Dead, ragdolling, swimming, riding, ...
    Blocked,
    GliderLost,
    Disabled,
    /// Another animation, such as a jump, ended the glide state.
    AnimationLeft,
    /// The graph was gliding without a request.
    Leftover,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    NoGlider,
    NoBehavior,
}

#[derive(Debug, Clone, Copy)]
struct Blend {
    from: f32,
    target: f32,
    elapsed: f32,
    duration: f32,
}

impl Blend {
    fn advance(&mut self, delta: f32) -> f32 {
        self.elapsed += delta;
        if self.elapsed >= self.duration {
            return self.target;
        }
        self.from + (self.target - self.from) * (self.elapsed / self.duration)
    }
}

#[derive(Debug, Default)]
pub struct Flight {
    phase: Phase,
    /// Time spent asking the graph in `Opening`, or time in `Closing`.
    elapsed: f32,
    /// Time until the next request.
    retry: f32,
    ground_time: f32,
    blend: Option<Blend>,
}

impl Flight {
    pub const fn phase(&self) -> Phase {
        self.phase
    }

    fn enter(&mut self, phase: Phase, first_request_in: f32) {
        self.phase = phase;
        self.elapsed = 0.0;
        self.retry = first_request_in;
        self.blend = None;
    }

    /// Whether a request is due now.
    fn tick_retry(&mut self, delta: f32) -> bool {
        self.retry -= delta;
        let due = self.retry <= 0.0;
        if due {
            self.retry = RETRY_SECONDS;
        }
        due
    }

    pub fn step(&mut self, config: &Config, frame: &Frame) -> Actions {
        let delta = frame.delta.clamp(0.0, MAX_DELTA_SECONDS);
        let mut actions = Actions::default();

        self.ground_time = if frame.airborne {
            0.0
        } else {
            self.ground_time + delta
        };
        let landed = self.ground_time >= LANDING_SECONDS;
        let interrupted = if !config.enabled {
            Some(CloseReason::Disabled)
        } else if frame.blocked {
            Some(CloseReason::Blocked)
        } else if !frame.has_glider {
            Some(CloseReason::GliderLost)
        } else if !config.toggle && !frame.held {
            Some(CloseReason::KeyReleased)
        } else {
            None
        };

        match self.phase {
            Phase::Closed | Phase::Closing => {
                let can_request =
                    frame.pressed && frame.airborne && config.enabled && !frame.blocked;
                if can_request && !frame.has_glider {
                    actions.refused = Some(Refusal::NoGlider);
                } else if can_request && !frame.graph_supported {
                    actions.refused = Some(Refusal::NoBehavior);
                } else if can_request {
                    self.enter(Phase::Opening, 0.0);
                } else if self.phase == Phase::Closed && frame.graph_gliding && frame.airborne {
                    // Never leave the character hanging in the glide pose.
                    actions.closing = Some(CloseReason::Leftover);
                    self.enter(Phase::Closing, 0.0);
                }
            }
            Phase::Opening | Phase::Gliding if landed => {
                actions.closing = Some(CloseReason::Landed);
                let grace = if self.phase == Phase::Gliding {
                    LANDING_GRACE_SECONDS
                } else {
                    0.0
                };
                self.enter(Phase::Closing, grace);
            }
            Phase::Opening | Phase::Gliding if interrupted.is_some() => {
                actions.closing = interrupted;
                self.enter(Phase::Closing, 0.0);
            }
            Phase::Opening if frame.graph_gliding => self.enter(Phase::Gliding, 0.0),
            Phase::Opening => {}
            Phase::Gliding if config.toggle && frame.pressed => {
                actions.closing = Some(CloseReason::KeyPressed);
                self.enter(Phase::Closing, 0.0);
            }
            // Jumped, attacked, staggered, ...: like in the original this closes
            // the glider, and only a new press opens it again.
            Phase::Gliding if !frame.graph_gliding => {
                actions.closing = Some(CloseReason::AnimationLeft);
                self.enter(Phase::Closed, 0.0);
            }
            Phase::Gliding => {}
        }

        match self.phase {
            Phase::Closed => {}
            Phase::Opening => {
                let falling = frame.vertical_speed <= -config.min_fall_speed;
                if frame.airborne && (falling || !config.require_falling) {
                    self.elapsed += delta;
                    if self.tick_retry(delta) {
                        actions.send_force_fall =
                            config.force_fall_state && self.elapsed >= FORCE_FALL_SECONDS;
                        actions.send_start = true;
                    }
                }
            }
            Phase::Gliding => {
                actions.vertical_speed = Some(self.glide_speed(config, frame, delta));
            }
            Phase::Closing => {
                self.elapsed += delta;
                if !frame.graph_gliding || self.elapsed > CLOSE_TIMEOUT_SECONDS {
                    self.enter(Phase::Closed, 0.0);
                } else {
                    actions.send_end = self.tick_retry(delta);
                }
            }
        }
        actions
    }

    fn glide_speed(&mut self, config: &Config, frame: &Frame, delta: f32) -> f32 {
        let target = frame.target_speed;
        let duration = if frame.gale {
            config.gale_blend_seconds
        } else {
            config.open_blend_seconds
        };
        let blend = match &mut self.blend {
            Some(blend) if blend.target == target => blend,
            blend => blend.insert(Blend {
                from: frame.vertical_speed,
                target,
                elapsed: 0.0,
                duration,
            }),
        };
        blend.advance(delta)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn falling() -> Frame {
        Frame {
            delta: DT,
            airborne: true,
            vertical_speed: -10.0,
            has_glider: true,
            graph_supported: true,
            target_speed: -2.3,
            ..Frame::default()
        }
    }

    fn pressed(frame: Frame) -> Frame {
        Frame {
            pressed: true,
            held: true,
            ..frame
        }
    }

    fn gliding() -> Frame {
        Frame {
            graph_gliding: true,
            ..falling()
        }
    }

    fn open(config: &Config) -> Flight {
        let mut flight = Flight::default();
        assert!(flight.step(config, &pressed(falling())).send_start);
        flight.step(
            config,
            &Frame {
                held: true,
                ..gliding()
            },
        );
        assert_eq!(flight.phase(), Phase::Gliding);
        flight
    }

    /// The original "slow fall without an open glider" bug.
    #[test]
    fn fall_is_not_slowed_until_graph_accepts() {
        let config = Config::default();
        let mut flight = Flight::default();
        flight.step(&config, &pressed(falling()));
        for _ in 0..120 {
            assert_eq!(flight.step(&config, &falling()).vertical_speed, None);
        }
        assert!(flight.step(&config, &gliding()).vertical_speed.is_some());
    }

    #[test]
    fn refused_request_is_repeated_and_fall_state_forced() {
        let config = Config::default();
        let mut flight = Flight::default();
        flight.step(&config, &pressed(falling()));
        let sent: Vec<_> = (0..60).map(|_| flight.step(&config, &falling())).collect();
        assert!(sent.iter().filter(|a| a.send_start).count() >= 5);
        assert!(sent.iter().any(|a| a.send_force_fall));
        assert!(!sent[..10].iter().any(|a| a.send_force_fall));
    }

    /// The original flipped a flag on every press, also on the ground, so the
    /// next press in the air closed instead of opened.
    #[test]
    fn presses_on_the_ground_do_not_count() {
        let config = Config::default();
        let mut flight = Flight::default();
        let ground = Frame {
            airborne: false,
            vertical_speed: 0.0,
            ..falling()
        };
        for _ in 0..3 {
            assert_eq!(flight.step(&config, &pressed(ground)), Actions::default());
        }
        assert!(flight.step(&config, &pressed(falling())).send_start);
    }

    #[test]
    fn mashing_the_key_does_not_cancel_opening() {
        let config = Config::default();
        let mut flight = Flight::default();
        for _ in 0..4 {
            flight.step(&config, &pressed(falling()));
            assert_eq!(flight.phase(), Phase::Opening);
        }
    }

    #[test]
    fn press_while_rising_opens_at_the_top() {
        let config = Config::default();
        let mut flight = Flight::default();
        let rising = Frame {
            vertical_speed: 5.0,
            ..falling()
        };
        assert!(!flight.step(&config, &pressed(rising)).send_start);
        assert!(!flight.step(&config, &rising).send_start);
        assert!(flight.step(&config, &falling()).send_start);
    }

    #[test]
    fn second_press_closes_and_end_is_repeated() {
        let config = Config::default();
        let mut flight = open(&config);
        let actions = flight.step(&config, &pressed(gliding()));
        assert!(actions.send_end && actions.vertical_speed.is_none());
        let ends = (0..30)
            .filter(|_| flight.step(&config, &gliding()).send_end)
            .count();
        assert!(ends >= 3);
        flight.step(&config, &falling());
        assert_eq!(flight.phase(), Phase::Closed);
    }

    /// The graph ignores `StartPara` during the mid-air unequip animation.
    #[test]
    fn can_reopen_while_closing() {
        let config = Config::default();
        let mut flight = open(&config);
        flight.step(&config, &pressed(gliding()));
        flight.step(&config, &pressed(falling()));
        assert_eq!(flight.phase(), Phase::Opening);
    }

    #[test]
    fn hold_mode_closes_on_release() {
        let config = Config {
            toggle: false,
            ..Config::default()
        };
        let mut flight = open(&config);
        assert!(
            flight
                .step(
                    &config,
                    &Frame {
                        held: true,
                        ..gliding()
                    }
                )
                .vertical_speed
                .is_some()
        );
        let released = flight.step(&config, &gliding());
        assert!(released.send_end);
        assert_eq!(released.closing, Some(CloseReason::KeyReleased));
    }

    #[test]
    fn toggle_mode_stays_open_after_release() {
        let config = Config::default();
        let mut flight = open(&config);
        for _ in 0..600 {
            assert_eq!(flight.step(&config, &gliding()).closing, None);
        }
        assert_eq!(flight.phase(), Phase::Gliding);
    }

    #[test]
    fn landing_closes_but_a_bump_does_not() {
        let config = Config::default();
        let mut flight = open(&config);
        let ground = Frame {
            airborne: false,
            ..gliding()
        };
        assert!(flight.step(&config, &ground).vertical_speed.is_some());
        flight.step(&config, &gliding());
        assert_eq!(flight.phase(), Phase::Gliding);
        for _ in 0..8 {
            // `EndPara` must not cut the landing animation.
            assert!(!flight.step(&config, &ground).send_end);
        }
        assert_eq!(flight.phase(), Phase::Closing);
    }

    #[test]
    fn interrupted_glide_reopens_only_by_key() {
        for toggle in [true, false] {
            let config = Config {
                toggle,
                ..Config::default()
            };
            let mut flight = open(&config);
            let held = Frame {
                held: true,
                ..falling()
            };
            let actions = flight.step(&config, &held);
            assert_eq!(actions.closing, Some(CloseReason::AnimationLeft));
            for _ in 0..60 {
                assert_eq!(flight.step(&config, &held), Actions::default());
            }
            assert!(flight.step(&config, &pressed(falling())).send_start);
        }
    }

    #[test]
    fn blocked_or_lost_glider_closes() {
        let config = Config::default();
        for frame in [
            Frame {
                blocked: true,
                ..gliding()
            },
            Frame {
                has_glider: false,
                ..gliding()
            },
        ] {
            assert!(open(&config).step(&config, &frame).send_end);
        }
    }

    #[test]
    fn refusals_are_reported() {
        let config = Config::default();
        let refused = |frame| Flight::default().step(&config, &pressed(frame)).refused;
        assert_eq!(
            refused(Frame {
                has_glider: false,
                ..falling()
            }),
            Some(Refusal::NoGlider)
        );
        assert_eq!(
            refused(Frame {
                graph_supported: false,
                ..falling()
            }),
            Some(Refusal::NoBehavior)
        );
    }

    #[test]
    fn blend_is_frame_rate_independent() {
        let config = Config::default();
        let speed_after = |fps: u32| {
            let mut flight = open(&config);
            let frame = Frame {
                delta: 1.0 / fps as f32,
                ..gliding()
            };
            (0..fps / 2)
                .filter_map(|_| flight.step(&config, &frame).vertical_speed)
                .last()
        };
        let (slow, fast) = (speed_after(30).unwrap(), speed_after(120).unwrap());
        assert!((slow - fast).abs() < 0.1, "{slow} {fast}");
    }

    #[test]
    fn gale_lifts_and_ends() {
        let config = Config::default();
        let mut flight = open(&config);
        let gale = Frame {
            gale: true,
            target_speed: 15.0,
            ..gliding()
        };
        let last = (0..120)
            .filter_map(|_| flight.step(&config, &gale).vertical_speed)
            .last();
        assert_eq!(last, Some(15.0));
        let first = flight.step(
            &config,
            &Frame {
                vertical_speed: 15.0,
                ..gliding()
            },
        );
        assert!(first.vertical_speed.unwrap() > 10.0);
    }
}
