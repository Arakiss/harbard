//! One state per session, said with one word and one dot in every screen
//! (HRB-14): the Lobby's cards and counts, the agent card, the sidebar, DMs
//! and Search. It is read from what serve derives from the bus (`reach`:
//! whether a turn is open and whether a message reaches the session), and
//! only falls back to the older `presence` when the bus says nothing.

use crate::i18n::t;
use crate::ui::pill_lobby::PillDot;
use gpui::{App, SharedString};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// In a turn now.
    Working,
    /// Its turn ended and it waits for its next prompt: the operator's.
    WaitingForYou,
    /// Between turns, with a watcher: a message wakes it.
    Listening,
    /// Quiet: known only by its presence, or silent long enough to be stale.
    Idle,
    /// Ended.
    Gone,
}

impl State {
    /// `reach` as serve words it (`working`, `wakeable`, `asleep`, `stale`,
    /// `ended`); `presence` (`live`, `idle`, `stale`, `ended`) when it is absent.
    pub fn of(reach: Option<&str>, presence: &str) -> State {
        match reach {
            Some("working") => State::Working,
            Some("asleep") => State::WaitingForYou,
            Some("wakeable") => State::Listening,
            Some("ended") => State::Gone,
            // Silent for a while, not ended: around, idle.
            Some("stale") => State::Idle,
            _ => match presence {
                "live" => State::Working,
                "ended" => State::Gone,
                _ => State::Idle,
            },
        }
    }

    pub fn word(self, cx: &App) -> SharedString {
        t(cx, self.key())
    }

    pub fn key(self) -> &'static str {
        match self {
            State::Working => "rooms.stateWorking",
            State::WaitingForYou => "rooms.stateWaiting",
            State::Listening => "rooms.stateListening",
            State::Idle => "rooms.stateIdle",
            State::Gone => "rooms.stateGone",
        }
    }

    /// Green working, amber waiting for you, grey otherwise, a ring gone.
    pub fn dot(self) -> PillDot {
        match self {
            State::Working => PillDot::Filled("green"),
            State::WaitingForYou => PillDot::Filled("amber"),
            State::Listening | State::Idle => PillDot::Filled("grey"),
            State::Gone => PillDot::Ring,
        }
    }

    /// The theme colour of the dot, for places that draw a bare dot.
    pub fn tone(self) -> &'static str {
        match self {
            State::Working => "green",
            State::WaitingForYou => "amber",
            State::Listening | State::Idle | State::Gone => "grey",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reach_decides_and_presence_only_fills_in() {
        // The card that read "Idle" over "Working now" (UI audit F2).
        assert_eq!(State::of(Some("working"), "idle"), State::Working);
        assert_eq!(State::of(Some("asleep"), "live"), State::WaitingForYou);
        assert_eq!(State::of(Some("wakeable"), "idle"), State::Listening);
        assert_eq!(State::of(Some("stale"), "live"), State::Idle);
        assert_eq!(State::of(Some("ended"), "live"), State::Gone);
        assert_eq!(State::of(None, "stale"), State::Idle);
        assert_eq!(State::of(None, "live"), State::Working);
        assert_eq!(State::of(None, "idle"), State::Idle);
        assert_eq!(State::of(None, "ended"), State::Gone);
    }
}
