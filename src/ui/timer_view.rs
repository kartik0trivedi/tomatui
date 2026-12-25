use crate::app::App;
use crate::theme::Theme;
use crate::timer::{PomodoroPhase, TimerStatus};
use crate::ui::digits::render_bold_duration;
use chrono::{Duration, Local};
use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
    Frame,
};

pub fn render(f: &mut Frame, app: &mut App, theme: &Theme, area: Rect) {
    if app.timer.status() == TimerStatus::Idle {
        render_opening(f, app, theme, area);
    } else {
        render_active(f, app, theme, area);
    }
}

fn render_opening(f: &mut Frame, app: &mut App, theme: &Theme, area: Rect) {
    let is_track = app.timer.is_track();
    let goal_gap = if app.primary_goal().is_some() { 3 } else { 2 };
    let digit_lines: Vec<Line> = render_bold_duration(app.timer.display_secs())
        .into_iter()
        .map(|l| Line::from(Span::styled(l, Style::default().fg(theme.fg))))
        .collect();

    let v = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(1),           // Top breathing room
            Constraint::Length(1),        // Mode pill: [ Timer │ Track ]
            Constraint::Length(1),        // Small gap
            Constraint::Length(5),        // Bold geometric numerals
            Constraint::Length(2),        // Gap
            Constraint::Length(1),        // Project row
            Constraint::Length(1),        // Small gap
            Constraint::Length(1),        // Plan / Mode row
            Constraint::Length(goal_gap), // Gap (+ primary goal line)
            Constraint::Length(1),        // Start CTA button
            Constraint::Min(1),           // Bottom breathing room
        ])
        .split(area);

    // Clickable [ Timer │ Track ] pill (m)
    let timer_lbl = " Timer ";
    let track_lbl = " Track ";
    let sep_lbl = "│";
    let hint_lbl = " (m)";
    let pill_w =
        (timer_lbl.len() + sep_lbl.chars().count() + track_lbl.len() + hint_lbl.len()) as u16;
    let pill_x = area.x + (area.width.saturating_sub(pill_w)) / 2;
    let pill_y = v[1].y;
    let timer_w = timer_lbl.len() as u16;
    let track_w = track_lbl.len() as u16;
    app.click_targets.opening_mode_timer_btn = Rect::new(pill_x, pill_y, timer_w, 1);
    app.click_targets.opening_mode_track_btn = Rect::new(pill_x + timer_w + 1, pill_y, track_w, 1);

    let active_pill = Style::default()
        .fg(theme.button_fg())
        .bg(theme.primary)
        .add_modifier(Modifier::BOLD);
    let inactive_pill = Style::default().fg(theme.muted).bg(theme.highlight);
    let mode_line = Line::from(vec![
        Span::styled(
            timer_lbl,
            if !is_track {
                active_pill
            } else {
                inactive_pill
            },
        ),
        Span::styled(
            sep_lbl,
            Style::default().fg(theme.border).bg(theme.highlight),
        ),
        Span::styled(
            track_lbl,
            if is_track { active_pill } else { inactive_pill },
        ),
        Span::styled(hint_lbl, Style::default().fg(theme.muted)),
    ]);
    f.render_widget(
        Paragraph::new(mode_line),
        Rect::new(pill_x, pill_y, pill_w, 1),
    );

    f.render_widget(
        Paragraph::new(digit_lines).alignment(Alignment::Center),
        v[3],
    );

    let row_w = 48u16.min(area.width.saturating_sub(4));
    let row_x = area.x + (area.width.saturating_sub(row_w)) / 2;

    // Project row
    let proj_rect = Rect::new(row_x, v[5].y, row_w, 1);
    app.click_targets.opening_project_row = proj_rect;
    let proj_bg = if app.opening_focus == 0 {
        theme.highlight
    } else {
        theme.bg
    };
    let ctx_label = app.active_context_label();
    let proj_line = Line::from(vec![
        Span::styled("  Focus     ", Style::default().fg(theme.muted).bg(proj_bg)),
        Span::styled(
            format!("{:<29}", truncate(&ctx_label, 29)),
            Style::default()
                .fg(theme.fg)
                .bg(proj_bg)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(" (p)  ", Style::default().fg(theme.muted).bg(proj_bg)),
    ]);
    f.render_widget(Paragraph::new(proj_line), proj_rect);

    // Plan (Timer mode) or Note (Track mode) row
    let plan_rect = Rect::new(row_x, v[7].y, row_w, 1);
    app.click_targets.opening_plan_row = plan_rect;
    let plan_bg = if app.opening_focus == 1 {
        theme.highlight
    } else {
        theme.bg
    };
    let (row_key, plan_label, shortcut_hint, val_muted) = if is_track {
        if app.active_note.is_empty() {
            ("  Note      ", "(optional)".to_string(), " (n)  ", true)
        } else {
            ("  Note      ", app.active_note.clone(), " (n)  ", false)
        }
    } else {
        ("  Plan      ", app.timer.plan.label(), " (t)  ", false)
    };
    let val_style = if val_muted {
        Style::default().fg(theme.muted).bg(plan_bg)
    } else {
        Style::default()
            .fg(theme.fg)
            .bg(plan_bg)
            .add_modifier(Modifier::BOLD)
    };
    let plan_line = Line::from(vec![
        Span::styled(row_key, Style::default().fg(theme.muted).bg(plan_bg)),
        Span::styled(format!("{:<29}", truncate(&plan_label, 29)), val_style),
        Span::styled(shortcut_hint, Style::default().fg(theme.muted).bg(plan_bg)),
    ]);
    f.render_widget(Paragraph::new(plan_line), plan_rect);

    // Primary Start CTA button (reflects whether Enter starts immediately or Space does)
    let btn_text = match (is_track, app.opening_focus == 2) {
        (true, true) => "   Enter · Start Tracking   ",
        (true, false) => "   Space · Start Tracking   ",
        (false, true) => "   Enter · Start Focus   ",
        (false, false) => "   Space · Start Focus   ",
    };
    let btn_w = btn_text.chars().count() as u16;
    let btn_x = area.x + (area.width.saturating_sub(btn_w)) / 2;
    render_goal_line(f, app, theme, Rect::new(area.x, v[8].y + 1, area.width, 1));
    let btn_rect = Rect::new(btn_x, v[9].y, btn_w, 1);
    app.click_targets.opening_start_btn = btn_rect;
    let btn_style = if app.opening_focus == 2 {
        Style::default()
            .fg(theme.button_fg())
            .bg(theme.primary)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default()
            .fg(theme.primary)
            .bg(theme.highlight)
            .add_modifier(Modifier::BOLD)
    };
    f.render_widget(Paragraph::new(Span::styled(btn_text, btn_style)), btn_rect);
}

fn render_active(f: &mut Frame, app: &mut App, theme: &Theme, area: Rect) {
    let goal_gap = if app.primary_goal().is_some() { 3 } else { 2 };
    let phase_color = match app.timer.phase {
        PomodoroPhase::Work => theme.work,
        PomodoroPhase::ShortBreak => theme.short_break,
        PomodoroPhase::LongBreak => theme.long_break,
    };

    let v = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),        // Quiet status strip
            Constraint::Min(1),           // Top breathing room
            Constraint::Length(5),        // Bold geometric numerals
            Constraint::Length(2),        // Gap
            Constraint::Length(1), // Single clean progress line + batch sequence (no redundant time remaining)
            Constraint::Length(2), // Gap
            Constraint::Length(1), // Project / Activity
            Constraint::Length(1), // Note
            Constraint::Length(goal_gap), // Gap (+ primary goal line)
            Constraint::Length(1), // Clickable Pause / Stop buttons
            Constraint::Min(1),    // Bottom breathing room
        ])
        .split(area);

    let is_track = app.timer.is_track();
    // Top quiet status strip
    let dot_color = if app.timer.status() == TimerStatus::Running {
        theme.success
    } else {
        theme.warning
    };
    let status_text = if is_track {
        if app.timer.status() == TimerStatus::Running {
            "Tracking · Count up".to_string()
        } else {
            "Paused · Track".to_string()
        }
    } else {
        let status_word = if app.timer.status() == TimerStatus::Running {
            app.timer.phase.label()
        } else {
            "Paused"
        };
        format!(
            "{} · Session {} of {}",
            status_word, app.timer.current_batch, app.timer.plan.batches
        )
    };
    let left_status = Line::from(vec![
        Span::raw("  "),
        Span::styled("● ", Style::default().fg(dot_color)),
        Span::styled(status_text, Style::default().fg(theme.muted)),
    ]);
    f.render_widget(Paragraph::new(left_status), v[0]);

    let right_time = if is_track {
        (Local::now() - Duration::seconds(i64::from(app.timer.elapsed_secs())))
            .format("Started at %H:%M  ")
            .to_string()
    } else {
        (Local::now() + Duration::seconds(i64::from(app.timer.time_remaining_secs())))
            .format("Ends at %H:%M  ")
            .to_string()
    };
    let end_w = right_time.len() as u16;
    if area.width > end_w + 4 {
        f.render_widget(
            Paragraph::new(Span::styled(right_time, Style::default().fg(theme.muted))),
            Rect::new(area.x + area.width - end_w, v[0].y, end_w, 1),
        );
    }

    // Large bold geometric numerals (switches automatically to H:MM:SS at 60+ minutes)
    let digit_lines: Vec<Line> = render_bold_duration(app.timer.display_secs())
        .into_iter()
        .map(|l| Line::from(Span::styled(l, Style::default().fg(theme.fg))))
        .collect();
    f.render_widget(
        Paragraph::new(digit_lines).alignment(Alignment::Center),
        v[2],
    );

    if is_track {
        let track_hint = Line::from(vec![
            Span::styled("Track mode", Style::default().fg(theme.secondary)),
            Span::styled("  ·  Press Esc to save", Style::default().fg(theme.muted)),
        ]);
        f.render_widget(
            Paragraph::new(track_hint).alignment(Alignment::Center),
            v[4],
        );
    } else {
        // Smooth sub-cell progress bar (8 fractional steps per character).
        // Full and empty cells both use full-cell backgrounds so filled and track heights match
        // identically in Ghostty and other terminals; the track uses a subtle tint of phase_color.
        let track_color = blend_color(phase_color, theme.button_fg(), 0.28);
        let bar_len = (area.width as usize).saturating_sub(28).clamp(24, 48);
        let sub_steps = bar_len * 8;
        let total_eighths =
            ((app.timer.progress_ratio() * sub_steps as f64).round() as usize).min(sub_steps);
        let full_cells = total_eighths / 8;
        let rem_eighths = total_eighths % 8;
        let partial_glyph = match rem_eighths {
            1 => "▏",
            2 => "▎",
            3 => "▍",
            4 => "▌",
            5 => "▋",
            6 => "▊",
            7 => "▉",
            _ => "",
        };
        let empty_cells = bar_len
            .saturating_sub(full_cells)
            .saturating_sub(if rem_eighths > 0 { 1 } else { 0 });

        let batch_seq = if app.timer.plan.batches > 1 {
            format!(
                "  {}m · {}m · {}m{}",
                app.timer.plan.work_mins,
                app.timer.plan.break_mins,
                app.timer.plan.work_mins,
                if app.timer.plan.batches > 2 {
                    format!(" (×{})", app.timer.plan.batches)
                } else {
                    String::new()
                }
            )
        } else {
            format!("  {}m", app.timer.plan.work_mins)
        };
        let mut progress_spans = Vec::new();
        if full_cells > 0 {
            progress_spans.push(Span::styled(
                " ".repeat(full_cells),
                Style::default().bg(phase_color),
            ));
        }
        if !partial_glyph.is_empty() {
            progress_spans.push(Span::styled(
                partial_glyph,
                Style::default().fg(phase_color).bg(track_color),
            ));
        }
        if empty_cells > 0 {
            progress_spans.push(Span::styled(
                " ".repeat(empty_cells),
                Style::default().bg(track_color),
            ));
        }
        progress_spans.push(Span::styled(batch_seq, Style::default().fg(theme.muted)));
        let progress_line = Line::from(progress_spans);
        f.render_widget(
            Paragraph::new(progress_line).alignment(Alignment::Center),
            v[4],
        );
    }

    // Active project / activity
    f.render_widget(
        Paragraph::new(Span::styled(
            app.active_context_label(),
            Style::default()
                .fg(theme.primary)
                .add_modifier(Modifier::BOLD),
        ))
        .alignment(Alignment::Center),
        v[6],
    );

    // Optional note
    if !app.active_note.is_empty() {
        f.render_widget(
            Paragraph::new(Span::styled(
                format!("\"{}\"", app.active_note),
                Style::default().fg(theme.muted),
            ))
            .alignment(Alignment::Center),
            v[7],
        );
    }

    // Clickable Pause / Stop buttons
    let pause_lbl = if app.timer.status() == TimerStatus::Running {
        " Space · Pause "
    } else {
        " Space · Resume "
    };
    let stop_lbl = if is_track {
        " Esc · Save "
    } else {
        " Esc · Stop "
    };
    let gap = 3u16;
    let total_w = pause_lbl.chars().count() as u16 + gap + stop_lbl.chars().count() as u16;
    let start_x = area.x + (area.width.saturating_sub(total_w)) / 2;

    render_goal_line(f, app, theme, Rect::new(area.x, v[8].y + 1, area.width, 1));
    let pause_rect = Rect::new(start_x, v[9].y, pause_lbl.chars().count() as u16, 1);
    let stop_rect = Rect::new(
        start_x + pause_rect.width + gap,
        v[9].y,
        stop_lbl.chars().count() as u16,
        1,
    );
    app.click_targets.active_pause_btn = pause_rect;
    app.click_targets.active_stop_btn = stop_rect;

    f.render_widget(
        Paragraph::new(Span::styled(
            pause_lbl,
            Style::default().fg(theme.fg).bg(theme.highlight),
        )),
        pause_rect,
    );
    f.render_widget(
        Paragraph::new(Span::styled(
            stop_lbl,
            Style::default().fg(theme.muted).bg(theme.highlight),
        )),
        stop_rect,
    );
}

fn blend_color(
    fg: ratatui::style::Color,
    bg: ratatui::style::Color,
    alpha: f32,
) -> ratatui::style::Color {
    if let (ratatui::style::Color::Rgb(fr, fg_c, fb), ratatui::style::Color::Rgb(br, bg_c, bb)) =
        (fg, bg)
    {
        let mix = |a: u8, b: u8| -> u8 {
            ((a as f32) * alpha + (b as f32) * (1.0 - alpha))
                .round()
                .clamp(0.0, 255.0) as u8
        };
        ratatui::style::Color::Rgb(mix(fr, br), mix(fg_c, bg_c), mix(fb, bb))
    } else {
        bg
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

/// Centered "Today  ▰▰▰▰▱▱▱▱  2h 30m / 4h  62%" line for the primary goal.
fn render_goal_line(f: &mut Frame, app: &App, theme: &Theme, rect: Rect) {
    let Some(p) = app.primary_goal() else {
        return;
    };
    let color = if p.reached { theme.success } else { theme.work };
    let bar_w = (rect.width as usize).saturating_sub(40).clamp(8, 16);
    let mut spans = vec![
        Span::styled(
            format!("{}  ", p.period_label),
            Style::default().fg(theme.muted),
        ),
        Span::styled(
            crate::ui::segment_bar(p.pct, bar_w),
            Style::default().fg(color),
        ),
        Span::styled(format!("  {}", p.fraction()), Style::default().fg(theme.fg)),
    ];
    spans.push(if p.reached {
        Span::styled(
            "  ✓",
            Style::default()
                .fg(theme.success)
                .add_modifier(Modifier::BOLD),
        )
    } else {
        Span::styled(format!("  ({}%)", p.pct), Style::default().fg(theme.muted))
    });
    f.render_widget(
        Paragraph::new(Line::from(spans)).alignment(ratatui::layout::Alignment::Center),
        rect,
    );
}
