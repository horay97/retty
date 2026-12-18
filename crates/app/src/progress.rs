//! A pane's progress bar, as its program reports it with OSC 9;4.

use std::time::{Duration, Instant};

/// How long a report shows without another.
pub const TIMEOUT: Duration = Duration::from_secs(15);
const FILL: Duration = Duration::from_millis(180);
const SWEEP: Duration = Duration::from_millis(1300);
const SWEEP_WIDTH: f32 = 0.3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Normal,
    Error,
    Paused,
}

/// What to draw now, in fractions of the pane's width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bar {
    pub start: f32,
    pub width: f32,
    pub look: Look,
    /// Whether it moves without another report.
    pub moving: bool,
}

#[derive(Debug, Clone, Copy)]
struct Report {
    look: Look,
    /// The last percentage reported, kept through errors and pauses.
    percent: Option<u8>,
    indeterminate: bool,
    /// The fill shown when the target last changed, and when it did.
    from: f32,
    changed: Instant,
    /// When the indeterminate sweep started.
    sweep: Instant,
    reported: Instant,
}

impl Report {
    fn target(&self) -> f32 {
        match (self.percent, self.look) {
            (Some(percent), _) => f32::from(percent) / 100.0,
            (None, Look::Paused) => 1.0,
            (None, _) => 0.0,
        }
    }

    fn fill(&self, now: Instant) -> f32 {
        let done = (now.saturating_duration_since(self.changed).as_secs_f32() / FILL.as_secs_f32()).min(1.0);
        self.from + (self.target() - self.from) * (1.0 - (1.0 - done) * (1.0 - done))
    }
}

#[derive(Debug, Default)]
pub struct Progress(Option<Report>);

impl Progress {
    /// Takes a report: `state` 0 removes the bar, 1 sets it to `percent`, 2
    /// is an error, 3 is busy without a percentage and 4 is paused.
    pub fn report(&mut self, state: u8, percent: Option<u8>, now: Instant) {
        if state == 0 {
            self.0 = None;
            return;
        }
        let previous = self.0.filter(|report| now.duration_since(report.reported) < TIMEOUT);
        let percent = if state == 3 { None } else { percent }.or(previous.and_then(|report| report.percent));
        let look = match state {
            2 => Look::Error,
            4 => Look::Paused,
            _ => Look::Normal,
        };
        let indeterminate = state == 3 || (percent.is_none() && look != Look::Paused);
        let from = previous.filter(|report| !report.indeterminate).map(|report| report.fill(now));
        let mut report = Report {
            look,
            percent,
            indeterminate,
            from: 0.0,
            changed: now,
            sweep: previous.filter(|report| report.indeterminate).map_or(now, |report| report.sweep),
            reported: now,
        };
        report.from = from.unwrap_or_else(|| report.target());
        self.0 = Some(report);
    }

    /// The bar `now`, unless none was reported or the last report is too old.
    pub fn bar(&self, now: Instant) -> Option<Bar> {
        let report = self.0.filter(|report| now.duration_since(report.reported) < TIMEOUT)?;
        if report.indeterminate {
            let cycle = now.saturating_duration_since(report.sweep).as_secs_f32() / SWEEP.as_secs_f32() % 2.0;
            let phase = if cycle < 1.0 { cycle } else { 2.0 - cycle };
            let eased = if phase < 0.5 { 2.0 * phase * phase } else { 1.0 - 2.0 * (1.0 - phase) * (1.0 - phase) };
            return Some(Bar {
                start: eased * (1.0 - SWEEP_WIDTH),
                width: SWEEP_WIDTH,
                look: report.look,
                moving: true,
            });
        }
        let width = report.fill(now);
        let moving = (report.from - report.target()).abs() > f32::EPSILON
            && now.saturating_duration_since(report.changed) < FILL;
        Some(Bar { start: 0.0, width, look: report.look, moving })
    }

    /// When the bar goes away unless reported again.
    pub fn expires(&self) -> Option<Instant> {
        self.0.map(|report| report.reported + TIMEOUT)
    }
}
