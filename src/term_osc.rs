use crate::app::App;
use crate::timer::TimerStatus;
use std::io::{self, Write};

/// Tracks last emitted OSC 0 (window title) and OSC 9;4 (native Ghostty/iTerm2/WezTerm
/// tab & dock progress bar) sequences so we only write when state changes.
#[derive(Debug, Default)]
pub struct TermOsc {
    last_title: Option<String>,
    last_progress: Option<(u8, u8)>,
}

impl TermOsc {
    pub fn new() -> Self {
        Self::default()
    }

    /// Formats the OSC 0 title and OSC 9;4 `(state, pct)` pair for the current app state.
    /// OSC 9;4 states: 0 = clear, 1 = normal (running), 3 = indeterminate (Track running), 4 = paused.
    pub fn compute_state(app: &App) -> (String, (u8, u8)) {
        match app.timer.status() {
            TimerStatus::Idle => ("tomatui".to_string(), (0, 0)),
            TimerStatus::Running => {
                let clock = app.timer.format_clock_text();
                if app.timer.is_track() {
                    let title = format!("⏱ {} · {} — tomatui", clock, app.active_context_label());
                    (title, (3, 0))
                } else {
                    let pct = (app.timer.progress_ratio() * 100.0)
                        .round()
                        .clamp(0.0, 100.0) as u8;
                    let title = format!("{} · {} — tomatui", clock, app.active_context_label());
                    (title, (1, pct))
                }
            }
            TimerStatus::Paused => {
                let clock = app.timer.format_clock_text();
                let pct = if app.timer.is_track() {
                    0
                } else {
                    (app.timer.progress_ratio() * 100.0)
                        .round()
                        .clamp(0.0, 100.0) as u8
                };
                let title = format!("⏸ {} · {} — tomatui", clock, app.active_context_label());
                (title, (4, pct))
            }
        }
    }

    pub fn sync(&mut self, app: &App) {
        let (title, progress) = Self::compute_state(app);
        let mut out = io::stdout();
        let mut wrote = false;

        if self.last_title.as_deref() != Some(title.as_str()) {
            let safe_title = sanitize_osc_text(&title);
            let _ = write!(out, "\x1b]0;{}\x07", safe_title);
            self.last_title = Some(title);
            wrote = true;
        }
        if self.last_progress != Some(progress) {
            let _ = write!(out, "\x1b]9;4;{};{}\x07", progress.0, progress.1);
            self.last_progress = Some(progress);
            wrote = true;
        }
        if wrote {
            let _ = out.flush();
        }
    }

    /// Resets native progress indicator and clears custom window title (safe for Drop/panic).
    pub fn clear() {
        let mut out = io::stdout();
        let _ = write!(out, "\x1b]9;4;0;0\x07\x1b]0;\x07");
        let _ = out.flush();
    }
}

fn sanitize_osc_text(s: &str) -> String {
    s.chars().filter(|&c| !c.is_control()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sanitize_strips_control_chars() {
        assert_eq!(
            sanitize_osc_text("25:00 · Work\x07\x1b[31m"),
            "25:00 · Work[31m"
        );
    }
}
