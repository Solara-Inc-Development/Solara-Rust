//! Solara-Rust `/pregen` task runner registered into `horizon-hooks` before game startup.
#![forbid(unsafe_code)]

mod format;
mod task;

use horizon_hooks::TooLate;
use horizon_hooks::pregen::{Action, Host, Runner, Task};
use std::time::Instant;

/// Global `/pregen` runner instance.
pub static RUNNER: PregenRunner = PregenRunner;

/// Stateless factory for `/pregen` background tasks.
pub struct PregenRunner;

/// Solara-Rust facade for the `/pregen` task runner.
pub mod solara_pregen {
    pub use super::{PregenRunner, RUNNER, register};
}

/// Registers [`RUNNER`] with `horizon-hooks`.
pub fn register() -> Result<(), TooLate> {
    horizon_hooks::pregen::register(&RUNNER)
}

impl Runner for PregenRunner {
    fn start(&self, action: Action, host: &mut dyn Host) -> Result<(Box<dyn Task>, i32), String> {
        let Action::Start {
            center,
            radius,
            circle,
            owner,
        } = action
        else {
            return Err("No pregeneration is running".into());
        };
        let total = host.total();
        let message = format::start_message(total, host.dim_id(), circle, radius, center);
        host.feedback(&message);
        Ok((
            Box::new(task::PregenTask::new(Instant::now(), owner)),
            total as i32,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_hooks::pregen::{Message, Outcome, StallReport};

    struct FakeHost {
        dim: &'static str,
        in_task_dim: bool,
        ready: bool,
        done: u64,
        total: u64,
        synced: usize,
        released: usize,
        feedback: Vec<String>,
        reports: Vec<(Option<u32>, Message)>,
    }

    impl FakeHost {
        fn new(dim: &'static str, in_task_dim: bool, ready: bool) -> Self {
            Self {
                dim,
                in_task_dim,
                ready,
                done: 0,
                total: 9,
                synced: 0,
                released: 0,
                feedback: Vec::new(),
                reports: Vec::new(),
            }
        }
    }

    impl Host for FakeHost {
        fn dim_id(&self) -> &str {
            self.dim
        }
        fn in_task_dim(&self) -> bool {
            self.in_task_dim
        }
        fn done(&self) -> u64 {
            self.done
        }
        fn total(&self) -> u64 {
            self.total
        }
        fn advance(&mut self) -> bool {
            if !self.finished() && self.ready {
                self.done = self.total;
                return true;
            }
            false
        }
        fn sync_band(&mut self) {
            self.synced += 1;
        }
        fn release_band(&mut self) {
            self.released += 1;
        }
        fn finished(&self) -> bool {
            self.done >= self.total
        }
        fn first_row(&self) -> Vec<(i32, i32)> {
            if self.finished() {
                Vec::new()
            } else {
                vec![(0, 0)]
            }
        }
        fn unstick_row(&mut self, _row: &[(i32, i32)]) -> StallReport {
            StallReport {
                missing: 1,
                lighting: 0,
                unlit: 0,
                waiting: 0,
                stages: "fake".into(),
            }
        }
        fn warn(&mut self, _message: &str) {}
        fn feedback(&mut self, message: &str) {
            self.feedback.push(message.into());
        }
        fn report(&mut self, owner: Option<u32>, message: Message) {
            self.reports.push((owner, message));
        }
    }

    #[test]
    fn duration_formats_seconds_minutes_and_hours() {
        assert_eq!(format::format_duration(0.0), "0s");
        assert_eq!(format::format_duration(-5.0), "0s");
        assert_eq!(format::format_duration(f64::NAN), "0s");
        assert_eq!(format::format_duration(f64::INFINITY), "0s");
        assert_eq!(format::format_duration(42.4), "42s");
        assert_eq!(format::format_duration(65.0), "1m 05s");
        assert_eq!(format::format_duration(3723.0), "1h 02m 03s");
    }

    #[test]
    fn progress_message_handles_zero_and_overshoot_totals() {
        let empty = format::progress_message("minecraft:overworld", 0, 0, 0.0);
        assert!(empty.contains("0 of 0 chunks (0.0%)"));
        assert!(empty.contains("nothing left"));

        let over = format::progress_message("minecraft:overworld", 12, 10, 2.0);
        assert!(over.contains("12 of 10 chunks"));
        assert!(over.contains("nothing left"));
    }

    #[test]
    fn start_pause_continue_cancel_and_status_behave_as_before() {
        let mut host = FakeHost::new("minecraft:the_nether", true, false);
        assert_eq!(
            RUNNER.start(Action::Status, &mut host).err().as_deref(),
            Some("No pregeneration is running")
        );
        let (mut task, total) = RUNNER
            .start(
                Action::Start {
                    center: [0, 0],
                    radius: 16,
                    circle: false,
                    owner: Some(7),
                },
                &mut host,
            )
            .unwrap();
        assert_eq!(total, 9);
        assert_eq!(
            host.feedback.last().map(String::as_str),
            Some(
                "Pregenerating 9 chunks of minecraft:the_nether: a square of radius 16 around 0 0"
            )
        );
        assert!(
            task.command(
                Action::Start {
                    center: [0, 0],
                    radius: 16,
                    circle: false,
                    owner: None,
                },
                &mut host,
            )
            .is_err()
        );
        assert_eq!(task.command(Action::Pause, &mut host), Ok(Outcome::Keep(1)));
        assert_eq!(task.command(Action::Pause, &mut host), Ok(Outcome::Keep(1)));
        assert!(task.paused());
        assert_eq!(host.released, 2);
        assert!(host.feedback.last().unwrap().starts_with("Paused. "));
        assert!(!task.tick(&mut host));
        assert_eq!(
            task.command(Action::Continue, &mut host),
            Ok(Outcome::Keep(1))
        );
        assert_eq!(
            task.command(Action::Continue, &mut host),
            Ok(Outcome::Keep(1))
        );
        assert!(!task.paused());
        assert!(host.feedback.last().unwrap().starts_with("Continuing. "));
        assert_eq!(
            task.command(Action::Status, &mut host),
            Ok(Outcome::Keep(0))
        );
        assert_eq!(
            task.command(Action::Cancel, &mut host),
            Ok(Outcome::Remove(0))
        );
        assert_eq!(host.released, 3);
        assert!(host.feedback.last().unwrap().starts_with("Cancelled. "));
    }

    #[test]
    fn tick_advances_finishes_and_reports_completion() {
        let mut host = FakeHost::new("minecraft:overworld", false, true);
        let (mut task, _) = RUNNER
            .start(
                Action::Start {
                    center: [0, 0],
                    radius: 16,
                    circle: true,
                    owner: Some(3),
                },
                &mut host,
            )
            .unwrap();
        assert!(!task.tick(&mut host));
        assert!(host.reports.is_empty());
        assert_eq!(host.synced, 0);
        host.in_task_dim = true;
        assert!(task.tick(&mut host));
        assert_eq!(host.synced, 1);
        assert_eq!(host.reports.len(), 1);
        assert_eq!(host.reports[0].0, Some(3));
        assert!(host.reports[0].1.done);
        assert!(host.reports[0].1.text.starts_with("Done. Pregenerating "));
    }

    #[test]
    fn stall_warning_uses_solara_prefix() {
        let report = StallReport {
            missing: 2,
            lighting: 1,
            unlit: 3,
            waiting: 4,
            stages: "features".into(),
        };
        let warning = format::stall_warning(Some(&(1, -2)), &report);
        assert!(warning.starts_with("Solara-Rust: pregeneration waits on row Some((1, -2))"));
        assert!(warning.contains("2 not loaded, 1 being lit"));
        assert!(warning.contains("3 unlit with no light job"));
        assert!(warning.contains("4 not post-processed; features"));
    }
}
