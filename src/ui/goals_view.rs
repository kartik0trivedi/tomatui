use crate::app::{App, PendingDelete};
use crate::goals::{self, GoalProgress, Period};
use crate::theme::Theme;
use crate::ui::segment_bar;
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
    Frame,
};

/// Rows per goal card: title, bar, weekly days (or blank), spacer.
pub const CARD_ROWS: u16 = 4;

pub fn render(f: &mut Frame, app: &mut App, theme: &Theme, area: Rect) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .margin(2)
        .constraints([Constraint::Length(2), Constraint::Min(4)])
        .split(area);

    let week = goals::weekday_name(app.config.week_start);
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                "Goals",
                Style::default()
                    .fg(theme.primary)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("  ·  weeks start on {} (, Settings)", week),
                Style::default().fg(theme.muted),
            ),
        ])),
        rows[0],
    );

    app.click_targets.goals_list_area = rows[1];
    if app.goals.is_empty() {
        render_empty(f, theme, rows[1]);
        return;
    }

    let capacity = (rows[1].height / CARD_ROWS).max(1) as usize;
    let first = app.selected_goal_idx.saturating_sub(capacity - 1);
    let bar_w = (rows[1].width as usize).saturating_sub(32).clamp(10, 40);
    let today = chrono::Local::now().date_naive();

    let mut lines: Vec<Line> = Vec::new();
    for (i, p) in app
        .goal_progress
        .iter()
        .enumerate()
        .skip(first)
        .take(capacity)
    {
        let selected = i == app.selected_goal_idx;
        let deleting = app.pending_delete == Some(PendingDelete::Goal(p.goal.id.clone()));
        lines.extend(goal_card(
            p,
            selected,
            deleting,
            bar_w,
            app.config.week_start,
            today,
            theme,
        ));
    }
    app.click_targets.goals_first_visible = first;
    f.render_widget(Paragraph::new(lines), rows[1]);
}

fn render_empty(f: &mut Frame, theme: &Theme, area: Rect) {
    let m = Style::default().fg(theme.muted);
    let lines = vec![
        Line::raw(""),
        Line::from(Span::styled(
            "No goals yet.",
            Style::default().fg(theme.fg).add_modifier(Modifier::BOLD),
        )),
        Line::raw(""),
        Line::from(vec![
            Span::styled("Press ", m),
            Span::styled(
                "a",
                Style::default()
                    .fg(theme.primary)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" to add one — for example:", m),
        ]),
        Line::from(Span::styled("  4h of focus every day", m)),
        Line::from(Span::styled(
            "  20 pomodoros a week for one Space or project",
            m,
        )),
        Line::raw(""),
        Line::from(Span::styled(
            "Your progress shows on the Time tab while you work.",
            m,
        )),
    ];
    f.render_widget(Paragraph::new(lines), area);
}

fn goal_card<'a>(
    p: &GoalProgress,
    selected: bool,
    deleting: bool,
    bar_w: usize,
    week_start: u8,
    today: chrono::NaiveDate,
    theme: &Theme,
) -> Vec<Line<'a>> {
    let bg = if selected { theme.highlight } else { theme.bg };
    let marker = if selected { "▸ " } else { "  " };
    let paused = !p.goal.enabled;
    let title_color = if paused { theme.muted } else { theme.fg };
    let mut title = vec![
        Span::styled(marker, Style::default().fg(theme.primary).bg(bg)),
        Span::styled(
            format!("{} · ", p.period_label),
            Style::default().fg(theme.muted).bg(bg),
        ),
        Span::styled(
            p.goal.describe(),
            Style::default()
                .fg(title_color)
                .bg(bg)
                .add_modifier(Modifier::BOLD),
        ),
    ];
    if paused {
        title.push(Span::styled(
            "  [paused]",
            Style::default().fg(theme.muted).bg(bg),
        ));
    }
    if deleting {
        title.push(Span::styled(
            "  press d again to delete",
            Style::default().fg(theme.warning).bg(bg),
        ));
    }

    let bar_color = if paused {
        theme.muted
    } else if p.reached {
        theme.success
    } else {
        theme.work
    };
    let mut progress = vec![
        Span::raw("  "),
        Span::styled(segment_bar(p.pct, bar_w), Style::default().fg(bar_color)),
        Span::styled(format!("  {}", p.fraction()), Style::default().fg(theme.fg)),
    ];
    progress.push(if p.reached {
        Span::styled(
            "  ✓ reached",
            Style::default()
                .fg(theme.success)
                .add_modifier(Modifier::BOLD),
        )
    } else {
        Span::styled(format!("  {}%", p.pct), Style::default().fg(theme.muted))
    });

    let third = if p.goal.period == Period::Weekly {
        week_days_line(p, week_start, today, theme)
    } else {
        Line::from(Span::styled(
            "  resets at midnight",
            Style::default().fg(theme.muted),
        ))
    };
    vec![
        Line::from(title),
        Line::from(progress),
        third,
        Line::raw(""),
    ]
}

/// "  Mo ● Tu ● We ○ Th · …": filled = worked that day, ○ = today with nothing
/// yet, · = a day still to come.
fn week_days_line<'a>(
    p: &GoalProgress,
    week_start: u8,
    today: chrono::NaiveDate,
    theme: &Theme,
) -> Line<'a> {
    let start = goals::period_start(Period::Weekly, today, week_start);
    let today_idx = (today - start).num_days().clamp(0, 6) as usize;
    let mut spans = vec![Span::raw("  ")];
    for (i, &v) in p.by_day.iter().enumerate().take(7) {
        let name = &goals::weekday_name((week_start + i as u8) % 7)[..2];
        let (mark, color) = if v > 0 {
            ("●", theme.work)
        } else if i < today_idx {
            ("○", theme.muted)
        } else if i == today_idx {
            ("○", theme.fg)
        } else {
            ("·", theme.muted)
        };
        let name_style = if i == today_idx {
            Style::default().fg(theme.fg).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.muted)
        };
        spans.push(Span::styled(format!("{} ", name), name_style));
        spans.push(Span::styled(
            format!("{}  ", mark),
            Style::default().fg(color),
        ));
    }
    Line::from(spans)
}
