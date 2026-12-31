//! Narrator status enum (`options.txt` id mapping) and toggle toast helper.
#![deny(unsafe_code)]

/// `NarratorStatus`, by its `options.txt` id.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Status {
    #[default]
    Off,
    All,
    Chat,
    System,
}

impl Status {
    pub const ALL: [Status; 4] = [Status::Off, Status::All, Status::Chat, Status::System];

    /// `byId`: `ByIdMap.continuous` with `OutOfBoundsStrategy.WRAP`.
    pub fn by_id(id: i32) -> Status {
        Self::ALL[id.rem_euclid(4) as usize]
    }

    pub fn id(self) -> i32 {
        self as i32
    }

    /// The status the narrator hotkey moves to (`byId(getId() + 1)`).
    pub fn next(self) -> Status {
        Self::by_id(self.id() + 1)
    }

    /// The translation key of `getName`.
    pub fn key(self) -> &'static str {
        match self {
            Status::Off => "options.narrator.off",
            Status::All => "options.narrator.all",
            Status::Chat => "options.narrator.chat",
            Status::System => "options.narrator.system",
        }
    }

    pub fn should_narrate_chat(self) -> bool {
        matches!(self, Status::All | Status::Chat)
    }

    pub fn should_narrate_system(self) -> bool {
        matches!(self, Status::All | Status::System)
    }

    pub fn should_narrate_system_or_chat(self) -> bool {
        matches!(self, Status::All | Status::System | Status::Chat)
    }
}

/// The toast `updateNarratorStatus` shows (`SystemToastId.NARRATOR_TOGGLE`):
/// translation keys of its title and of its message, if it has one.
pub fn toast(status: Status, active: bool) -> (&'static str, Option<&'static str>) {
    if !active {
        (
            "narrator.toast.disabled",
            Some("options.narrator.notavailable"),
        )
    } else if status == Status::Off {
        ("narrator.toast.disabled", None)
    } else {
        ("narrator.toast.enabled", Some(status.key()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses_wrap_through_their_ids_as_the_hotkey_cycles_them() {
        assert_eq!(Status::by_id(0), Status::Off);
        assert_eq!(Status::by_id(3), Status::System);
        assert_eq!(Status::by_id(4), Status::Off);
        assert_eq!(Status::by_id(-1), Status::System);
        assert_eq!(Status::by_id(i32::MIN), Status::Off);
        assert_eq!(Status::Off.next(), Status::All);
        assert_eq!(Status::System.next(), Status::Off);
    }

    #[test]
    fn each_status_narrates_its_own_kinds_of_message() {
        for (status, chat, system, either) in [
            (Status::Off, false, false, false),
            (Status::All, true, true, true),
            (Status::Chat, true, false, true),
            (Status::System, false, true, true),
        ] {
            assert_eq!(status.should_narrate_chat(), chat);
            assert_eq!(status.should_narrate_system(), system);
            assert_eq!(status.should_narrate_system_or_chat(), either);
        }
    }

    #[test]
    fn the_toggle_toast_names_the_status_or_why_there_is_none() {
        assert_eq!(
            toast(Status::All, false),
            (
                "narrator.toast.disabled",
                Some("options.narrator.notavailable")
            )
        );
        assert_eq!(toast(Status::Off, true), ("narrator.toast.disabled", None));
        assert_eq!(
            toast(Status::Chat, true),
            ("narrator.toast.enabled", Some("options.narrator.chat"))
        );
    }
}
