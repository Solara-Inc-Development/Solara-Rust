//! `GameNarrator` state machine and `Sink` abstraction.
#![deny(unsafe_code)]

use std::collections::VecDeque;

use crate::status::Status;

/// What `GameNarrator` hands its `Narrator`: the speech thread, or a test's recorder.
pub trait Sink: Send {
    fn say(&mut self, message: &str, interrupt: bool, volume: f32);
    fn clear(&mut self);
    /// `Narrator.active`: false for `Narrator.EMPTY`, which a platform without
    /// speech (or whose speech failed to open) gets.
    fn active(&mut self) -> bool;
}

/// How many narrated messages [`GameNarrator::recent`] keeps.
const RECENT: usize = 32;

/// `GameNarrator`, with its options read from [`Status`] and the volume the game sets.
pub struct GameNarrator {
    pub(crate) sink: Option<Box<dyn Sink>>,
    status: Status,
    volume: f32,
    /// The messages the narrator was asked to say, oldest first: the control socket and tests read them.
    recent: VecDeque<String>,
}

impl GameNarrator {
    pub const fn new() -> Self {
        Self {
            sink: None,
            status: Status::Off,
            volume: 1.0,
            recent: VecDeque::new(),
        }
    }

    pub fn with_sink(sink: Box<dyn Sink>) -> Self {
        Self {
            sink: Some(sink),
            ..Self::new()
        }
    }

    pub fn set_sink(&mut self, sink: Box<dyn Sink>) {
        self.sink = Some(sink);
    }

    pub fn set_status(&mut self, status: Status) {
        self.status = status;
    }

    pub fn status(&self) -> Status {
        self.status
    }

    /// `getFinalSoundSourceVolume(SoundSource.VOICE)`: master times voice.
    pub fn set_volume(&mut self, volume: f32) {
        self.volume = if volume.is_finite() {
            volume.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    pub fn say_chat_queued(&mut self, message: &str) {
        if self.status.should_narrate_chat() {
            self.narrate_not_interrupting(message);
        }
    }

    pub fn say_system_chat_queued(&mut self, message: &str) {
        if self.status.should_narrate_system_or_chat() {
            self.narrate_not_interrupting(message);
        }
    }

    pub fn say_system_queued(&mut self, message: &str) {
        if self.status.should_narrate_system() {
            self.narrate_not_interrupting(message);
        }
    }

    fn narrate_not_interrupting(&mut self, message: &str) {
        if !message.is_empty() {
            self.log(message);
            self.narrate(message, false);
        }
    }

    /// `saySystemNow`: what is said now cuts off whatever is being said.
    pub fn say_system_now(&mut self, message: &str) {
        if self.status.should_narrate_system() && !message.is_empty() {
            self.log(message);
            if self.is_active() {
                if let Some(sink) = &mut self.sink {
                    sink.clear();
                }
                self.narrate(message, true);
            }
        }
    }

    fn narrate(&mut self, message: &str, interrupt: bool) {
        let volume = self.volume;
        if let Some(sink) = &mut self.sink {
            sink.say(message, interrupt, volume);
        }
    }

    fn log(&mut self, message: &str) {
        if self.recent.len() == RECENT {
            self.recent.pop_front();
        }
        self.recent.push_back(message.to_owned());
    }

    /// `updateNarratorStatus`, once the option holds `status`: clears, then says `announcement`
    /// (`options.narrator` + " : " + the status's name) whatever the status, `Off` included.
    /// The toast that goes with it is the caller's ([`crate::toast`]).
    pub fn update_status(&mut self, status: Status, announcement: &str) {
        self.status = status;
        self.clear();
        self.log(announcement);
        self.narrate(announcement, true);
    }

    pub fn is_active(&mut self) -> bool {
        self.sink.as_mut().is_some_and(|sink| sink.active())
    }

    pub fn clear(&mut self) {
        if self.status != Status::Off
            && self.is_active()
            && let Some(sink) = &mut self.sink
        {
            sink.clear();
        }
    }

    pub fn recent(&self) -> Vec<String> {
        self.recent.iter().cloned().collect()
    }
}

impl Default for GameNarrator {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Debug, PartialEq)]
    enum Call {
        Say(String, bool, f32),
        Clear,
    }

    #[derive(Clone, Default)]
    struct Recorder {
        calls: Arc<Mutex<Vec<Call>>>,
        inactive: bool,
    }

    impl Recorder {
        fn take(&self) -> Vec<Call> {
            std::mem::take(&mut self.calls.lock().unwrap())
        }
    }

    impl Sink for Recorder {
        fn say(&mut self, message: &str, interrupt: bool, volume: f32) {
            self.calls
                .lock()
                .unwrap()
                .push(Call::Say(message.into(), interrupt, volume));
        }

        fn clear(&mut self) {
            self.calls.lock().unwrap().push(Call::Clear);
        }

        fn active(&mut self) -> bool {
            !self.inactive
        }
    }

    fn narrator(status: Status) -> (GameNarrator, Recorder) {
        let recorder = Recorder::default();
        let mut n = GameNarrator::with_sink(Box::new(recorder.clone()));
        n.set_status(status);
        (n, recorder)
    }

    #[test]
    fn queued_messages_wait_their_turn_and_empty_ones_are_skipped() {
        let (mut n, r) = narrator(Status::Chat);
        n.set_volume(0.5);
        n.say_chat_queued("<Steve> hi");
        n.say_system_queued("not in chat mode");
        n.say_system_chat_queued("Steve joined the game");
        n.say_chat_queued("");
        assert_eq!(
            r.take(),
            vec![
                Call::Say("<Steve> hi".into(), false, 0.5),
                Call::Say("Steve joined the game".into(), false, 0.5),
            ]
        );
        assert_eq!(n.recent(), ["<Steve> hi", "Steve joined the game"]);
    }

    #[test]
    fn volume_is_clamped_and_sanitizes_non_finite_values() {
        let (mut n, r) = narrator(Status::All);
        n.set_volume(2.5);
        n.say_chat_queued("loud");
        n.set_volume(f32::NAN);
        n.say_chat_queued("nan");
        n.set_volume(-1.0);
        n.say_chat_queued("neg");
        assert_eq!(
            r.take(),
            vec![
                Call::Say("loud".into(), false, 1.0),
                Call::Say("nan".into(), false, 0.0),
                Call::Say("neg".into(), false, 0.0),
            ]
        );
    }

    #[test]
    fn saying_now_clears_and_interrupts_only_for_system_narration() {
        let (mut n, r) = narrator(Status::System);
        n.say_system_now("Options");
        assert_eq!(
            r.take(),
            vec![Call::Clear, Call::Say("Options".into(), true, 1.0)]
        );
        n.set_status(Status::Chat);
        n.say_system_now("Options");
        assert!(r.take().is_empty());
    }

    #[test]
    fn an_inactive_narrator_logs_but_says_nothing() {
        let recorder = Recorder {
            inactive: true,
            ..Default::default()
        };
        let mut n = GameNarrator::with_sink(Box::new(recorder.clone()));
        n.set_status(Status::All);
        n.say_system_now("Options");
        n.clear();
        assert!(recorder.take().is_empty());
        assert_eq!(n.recent(), ["Options"]);
        assert!(!n.is_active());
        assert!(!GameNarrator::new().is_active());
    }

    #[test]
    fn a_status_change_is_announced_even_when_turning_it_off() {
        let (mut n, r) = narrator(Status::All);
        n.update_status(Status::Off, "Narrator : OFF");
        assert_eq!(
            r.take(),
            vec![Call::Say("Narrator : OFF".into(), true, 1.0)]
        );
        n.update_status(Status::All, "Narrator : Narrates All");
        assert_eq!(
            r.take(),
            vec![
                Call::Clear,
                Call::Say("Narrator : Narrates All".into(), true, 1.0)
            ]
        );
    }

    #[test]
    fn recent_buffer_caps_at_thirty_two_oldest_first() {
        let (mut n, _) = narrator(Status::All);
        for i in 0..40 {
            n.say_chat_queued(&format!("msg-{i}"));
        }
        let recent = n.recent();
        assert_eq!(recent.len(), RECENT);
        assert_eq!(recent.first().map(String::as_str), Some("msg-8"));
        assert_eq!(recent.last().map(String::as_str), Some("msg-39"));
    }
}
