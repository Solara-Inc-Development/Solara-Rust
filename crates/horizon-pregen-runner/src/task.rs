//! Runtime state machine for an active `/pregen` task.

use crate::format::{progress_message, stall_warning};
use horizon_hooks::pregen::{Action, Host, Message, Outcome, Task};
use std::time::{Duration, Instant};

/// Minimum interval between periodic progress broadcasts.
pub(crate) const REPORT_INTERVAL: Duration = Duration::from_secs(5);
/// How long progress may stall before requesting row diagnostics and requeuing lost light jobs.
pub(crate) const STALL_THRESHOLD: Duration = Duration::from_secs(30);

pub(crate) struct PregenTask {
    paused: bool,
    accumulated_run: Duration,
    last_resume: Instant,
    last_report: Instant,
    last_advance: Instant,
    owner: Option<u32>,
}

impl PregenTask {
    pub(crate) fn new(now: Instant, owner: Option<u32>) -> Self {
        Self {
            paused: false,
            accumulated_run: Duration::ZERO,
            last_resume: now,
            last_report: now,
            last_advance: now,
            owner,
        }
    }

    fn elapsed_running(&self) -> Duration {
        if self.paused {
            self.accumulated_run
        } else {
            self.accumulated_run + self.last_resume.elapsed()
        }
    }

    fn format_progress(&self, host: &dyn Host) -> String {
        progress_message(
            host.dim_id(),
            host.done(),
            host.total(),
            self.elapsed_running().as_secs_f64(),
        )
    }

    fn set_paused(&mut self, pause: bool) {
        if self.paused == pause {
            return;
        }
        self.paused = pause;
        if pause {
            self.accumulated_run += self.last_resume.elapsed();
        } else {
            self.last_resume = Instant::now();
        }
    }
}

impl Task for PregenTask {
    fn paused(&self) -> bool {
        self.paused
    }

    fn command(&mut self, action: Action, host: &mut dyn Host) -> Result<Outcome, String> {
        match action {
            Action::Start { .. } => {
                Err("Pregeneration is already running: /pregen cancel stops it".into())
            }
            Action::Pause => {
                self.set_paused(true);
                let progress = self.format_progress(host);
                host.release_band();
                host.feedback(&format!("Paused. {progress}"));
                Ok(Outcome::Keep(1))
            }
            Action::Continue => {
                self.set_paused(false);
                let progress = self.format_progress(host);
                host.feedback(&format!("Continuing. {progress}"));
                Ok(Outcome::Keep(1))
            }
            Action::Cancel => {
                host.release_band();
                let progress = self.format_progress(host);
                host.feedback(&format!("Cancelled. {progress}"));
                Ok(Outcome::Remove(host.done() as i32))
            }
            Action::Status => {
                let progress = self.format_progress(host);
                host.feedback(&progress);
                Ok(Outcome::Keep(host.done() as i32))
            }
        }
    }

    fn tick(&mut self, host: &mut dyn Host) -> bool {
        if self.paused || !host.in_task_dim() {
            return false;
        }
        if host.advance() {
            self.last_advance = Instant::now();
        }
        host.sync_band();

        if self.last_advance.elapsed() >= STALL_THRESHOLD {
            self.last_advance = Instant::now();
            let row = host.first_row();
            let stall = host.unstick_row(&row);
            host.warn(&stall_warning(row.first(), &stall));
        }

        let finished = host.finished();
        if finished || self.last_report.elapsed() >= REPORT_INTERVAL {
            self.last_report = Instant::now();
            let progress = self.format_progress(host);
            let text = if finished {
                format!("Done. {progress}")
            } else {
                progress
            };
            host.report(
                self.owner,
                Message {
                    text,
                    done: finished,
                },
            );
        }
        finished
    }
}
