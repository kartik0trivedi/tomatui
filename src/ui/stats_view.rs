use crate::app::{App, StatsView};
use crate::db::{ChartBucket, StatsRange};
use crate::theme::Theme;
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Bar, BarChart, BarGroup, Paragraph},
    Frame,
};

pub fn render(f: &mut Frame, app: &mut App, theme: &Theme, area: Rect) {
    let outer = Layout::default()
        .direction(Direction::Vertical)
        .margin(2)
        .constraints([
            Constraint::Length(2), // [ Overview │ Insights ] pill
            Constraint::Length(3), // Space filter bar, then Range bar
            Constraint::Min(6),    // View body
        ])
        .split(area);
    render_view_pill(f, app, theme, outer[0]);

    if app.stats_view == StatsView::Insights {
        render_space_filter(f, app, theme, outer[1]);
        render_insights(f, app, theme, outer[2]);
        return;
    }

    let goals_h = goals_strip_height(app);
    let body_rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),       // Summary metrics row
            Constraint::Length(1),       // Gap
            Constraint::Length(goals_h), // Goals strip (0 when no goals)
            Constraint::Min(8),          // Range chart + project breakdown
        ])
        .split(outer[2]);
    // Keep the original row indices below: [filter, cards, gap, body].
    let rows = [outer[1], body_rows[0], body_rows[1], body_rows[3]];
    render_goals_strip(f, app, theme, body_rows[2]);
    render_space_filter(f, app, theme, rows[0]);
    render_overview(f, app, theme, &rows);
}

fn render_space_filter(f: &mut Frame, app: &mut App, theme: &Theme, area: Rect) {
    let rows = [Rect { height: 1, ..area }];
    if area.height >= 2 {
        render_range_bar(
            f,
            app,
            theme,
            Rect {
                y: area.y + 1,
                height: 1,
                ..area
            },
        );
    }

    // Space filter bar: [All]  Client  Personal  School  Work   (◀ ▶)
    app.click_targets.stats_space_pills.clear();
    let mut filter_spans = vec![Span::styled("Space: ", Style::default().fg(theme.muted))];
    let mut cursor_x = rows[0].x + 7;
    let bar_y = rows[0].y;
    let mut push_pill = |label: &str, idx: usize, active: bool| {
        let text = format!(" {} ", label);
        let w = text.chars().count() as u16;
        app.click_targets
            .stats_space_pills
            .push((Rect::new(cursor_x, bar_y, w, 1), idx));
        cursor_x = cursor_x.saturating_add(w + 1);
        let style = if active {
            Style::default()
                .fg(theme.button_fg())
                .bg(theme.primary)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.muted)
        };
        filter_spans.push(Span::styled(text, style));
        filter_spans.push(Span::raw(" "));
    };
    push_pill("All", 0, app.stats_space_idx == 0);
    for (idx, sp) in app.spaces.iter().enumerate() {
        push_pill(sp, idx + 1, app.stats_space_idx == idx + 1);
    }
    if !app.spaces.is_empty() {
        filter_spans.push(Span::styled("  ←→", Style::default().fg(theme.muted)));
    }
    f.render_widget(Paragraph::new(Line::from(filter_spans)), rows[0]);
}

/// `Range:  Today  [7 Days]  30 Days  Year  All Time   r/R` — clickable.
fn render_range_bar(f: &mut Frame, app: &mut App, theme: &Theme, area: Rect) {
    app.click_targets.stats_range_pills.clear();
    let label = "Range: ";
    let mut spans = vec![Span::styled(label, Style::default().fg(theme.muted))];
    let mut x = area.x + label.len() as u16;
    for range in crate::db::StatsRange::ALL {
        let text = format!(" {} ", range.label());
        let w = text.chars().count() as u16;
        app.click_targets
            .stats_range_pills
            .push((Rect::new(x, area.y, w, 1), range));
        x = x.saturating_add(w + 1);
        let style = if range == app.stats_range {
            Style::default()
                .fg(theme.button_fg())
                .bg(theme.primary)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.muted)
        };
        spans.push(Span::styled(text, style));
        spans.push(Span::raw(" "));
    }
    spans.push(Span::styled("  r/R", Style::default().fg(theme.muted)));
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

/// Short duration for a bar label: `45m`, `3h05`, `142h`.
fn short_mins(m: u32) -> String {
    match m {
        0 => String::new(),
        1..=59 => format!("{}m", m),
        60..=599 => format!("{}h{:02}", m / 60, m % 60),
        _ => format!("{}h", (m + 30) / 60),
    }
}

fn render_overview(f: &mut Frame, app: &mut App, theme: &Theme, rows: &[Rect; 4]) {
    let r = &app.stats_view_report;

    let cards = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(25),
            Constraint::Percentage(25),
            Constraint::Percentage(25),
            Constraint::Percentage(25),
        ])
        .split(rows[1]);

    let metric = |label: &str, value: String, color| {
        Paragraph::new(vec![
            Line::from(Span::styled(
                label.to_string(),
                Style::default().fg(theme.muted),
            )),
            Line::from(Span::styled(
                value,
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            )),
        ])
    };

    f.render_widget(
        metric(
            "Today",
            format!("{}m ({} sessions)", r.today_focus_mins, r.today_sessions),
            theme.work,
        ),
        cards[0],
    );
    f.render_widget(
        metric(
            "Current Streak",
            format!("{} days", r.current_streak_days),
            theme.warning,
        ),
        cards[1],
    );
    f.render_widget(
        metric(
            "Best Streak",
            format!("{} days", r.best_streak_days),
            theme.success,
        ),
        cards[2],
    );
    f.render_widget(
        metric(
            r.range.label(),
            format!("{}m ({} sessions)", r.range_focus_mins, r.range_sessions),
            theme.primary,
        ),
        cards[3],
    );

    let body = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(52),
            Constraint::Length(3),
            Constraint::Percentage(48),
        ])
        .split(rows[3]);

    // Left: focus over the selected range; keep the latest bars on narrow terminals.
    let left_v = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(2), Constraint::Min(5)])
        .split(body[0]);
    const BAR_WIDTH: u16 = 6;
    const BAR_GAP: u16 = 1;
    let max_bars =
        ((left_v[1].width as usize) + (BAR_GAP as usize)) / ((BAR_WIDTH + BAR_GAP) as usize);
    let max_bars = max_bars.max(1);
    let visible_start = r.chart.len().saturating_sub(max_bars);
    let visible = &r.chart[visible_start..];
    let bars: Vec<Bar> = visible
        .iter()
        .map(|b| {
            Bar::default()
                .value(b.focus_mins as u64)
                .text_value(short_mins(b.focus_mins))
                .label(Line::from(b.label.clone()))
        })
        .collect();
    let chart = BarChart::default()
        .data(BarGroup::default().bars(&bars))
        .bar_width(BAR_WIDTH)
        .bar_gap(BAR_GAP)
        .bar_style(Style::default().fg(theme.primary))
        .value_style(Style::default().fg(theme.button_fg()).bg(theme.primary))
        .label_style(Style::default().fg(theme.muted));
    let clipped = visible.len() < r.chart.len();
    let n = visible.len();
    let title = match (r.chart_bucket, r.range) {
        (ChartBucket::Hour, _) => "Today by Hour".to_string(),
        (ChartBucket::Day, _) => format!("Last {} Days", n),
        (ChartBucket::Week, _) if clipped => format!("Last {} Weeks", n),
        (ChartBucket::Week, _) => "Last 30 Days by Week".to_string(),
        (ChartBucket::Month, StatsRange::Year) if !clipped => "Last 12 Months".to_string(),
        (ChartBucket::Month, StatsRange::All) if !clipped => "All Time by Month".to_string(),
        (ChartBucket::Month, _) => format!("Last {} Months", n),
    };
    f.render_widget(
        Paragraph::new(Span::styled(
            title,
            Style::default().fg(theme.fg).add_modifier(Modifier::BOLD),
        )),
        left_v[0],
    );
    f.render_widget(chart, left_v[1]);

    // Right: Project breakdown
    let right_v = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(2), Constraint::Min(5)])
        .split(body[2]);
    f.render_widget(
        Paragraph::new(Span::styled(
            format!("By Project ({})", r.range.label()),
            Style::default().fg(theme.fg).add_modifier(Modifier::BOLD),
        )),
        right_v[0],
    );

    if r.by_project.is_empty() {
        f.render_widget(
            Paragraph::new(Span::styled(
                "No completed sessions in this range.",
                Style::default().fg(theme.muted),
            )),
            right_v[1],
        );
    } else {
        let max_mins = r
            .by_project
            .iter()
            .map(|p| p.focus_mins)
            .max()
            .unwrap_or(1)
            .max(1);
        let bar_w = (right_v[1].width as usize).saturating_sub(26).clamp(6, 16);
        let lines: Vec<Line> = r
            .by_project
            .iter()
            .take(8)
            .map(|p| {
                let filled =
                    ((p.focus_mins as f64 / max_mins as f64) * bar_w as f64).round() as usize;
                let filled = filled.clamp(1, bar_w);
                let label = if app.stats_space_idx == 0 {
                    match p.space.as_deref().filter(|s| !s.is_empty()) {
                        Some(sp) => format!("{} · {}", sp, p.project),
                        None => p.project.clone(),
                    }
                } else {
                    p.project.clone()
                };
                Line::from(vec![
                    Span::styled(
                        format!("{:<18} ", trunc(&label, 18)),
                        Style::default().fg(theme.fg),
                    ),
                    Span::styled("━".repeat(filled), Style::default().fg(theme.primary)),
                    Span::styled(
                        "━".repeat(bar_w - filled),
                        Style::default().fg(theme.border),
                    ),
                    Span::styled(
                        format!("  {}m", p.focus_mins),
                        Style::default().fg(theme.muted),
                    ),
                ])
            })
            .collect();
        f.render_widget(Paragraph::new(lines), right_v[1]);
    }
}

fn trunc(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn render_view_pill(f: &mut Frame, app: &mut App, theme: &Theme, area: Rect) {
    let over = " Overview ";
    let ins = " Insights ";
    let active = Style::default()
        .fg(theme.button_fg())
        .bg(theme.primary)
        .add_modifier(Modifier::BOLD);
    let inactive = Style::default().fg(theme.muted).bg(theme.highlight);
    let is_ins = app.stats_view == StatsView::Insights;
    let x = area.x;
    let ow = over.len() as u16;
    app.click_targets.stats_overview_btn = Rect::new(x, area.y, ow, 1);
    app.click_targets.stats_insights_btn = Rect::new(x + ow + 1, area.y, ins.len() as u16, 1);
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(over, if is_ins { inactive } else { active }),
            Span::styled("│", Style::default().fg(theme.border).bg(theme.highlight)),
            Span::styled(ins, if is_ins { active } else { inactive }),
            Span::styled(" (i)", Style::default().fg(theme.muted)),
        ])),
        area,
    );
}

const MAX_STRIP_GOALS: usize = 3;

fn goals_strip_height(app: &App) -> u16 {
    let n = app.goal_progress.iter().filter(|p| p.goal.enabled).count();
    if n == 0 {
        0
    } else {
        // heading + goals (+ "more" line) + gap
        let more = usize::from(n > MAX_STRIP_GOALS);
        (1 + n.min(MAX_STRIP_GOALS) + more + 1) as u16
    }
}

fn render_goals_strip(f: &mut Frame, app: &App, theme: &Theme, area: Rect) {
    if area.height == 0 {
        return;
    }
    let enabled: Vec<_> = app
        .goal_progress
        .iter()
        .filter(|p| p.goal.enabled)
        .collect();
    let bar_w = (area.width as usize).saturating_sub(60).clamp(8, 20);
    let mut lines = vec![Line::from(Span::styled(
        "Goals",
        Style::default().fg(theme.fg).add_modifier(Modifier::BOLD),
    ))];
    for p in enabled.iter().take(MAX_STRIP_GOALS) {
        let color = if p.reached { theme.success } else { theme.work };
        lines.push(Line::from(vec![
            Span::styled(
                format!("{:<10}", p.period_label),
                Style::default().fg(theme.muted),
            ),
            Span::styled(
                crate::ui::segment_bar(p.pct, bar_w),
                Style::default().fg(color),
            ),
            Span::styled(
                format!("  {:<16}", p.fraction()),
                Style::default().fg(theme.fg),
            ),
            Span::styled(
                if p.reached {
                    "✓ ".to_string()
                } else {
                    format!("{:>3}% ", p.pct)
                },
                Style::default().fg(if p.reached {
                    theme.success
                } else {
                    theme.muted
                }),
            ),
            Span::styled(
                format!(" {}", trunc(&p.goal.describe(), 40)),
                Style::default().fg(theme.muted),
            ),
        ]));
    }
    if enabled.len() > MAX_STRIP_GOALS {
        lines.push(Line::from(Span::styled(
            format!(
                "+{} more on the Goals tab (5)",
                enabled.len() - MAX_STRIP_GOALS
            ),
            Style::default().fg(theme.muted),
        )));
    }
    f.render_widget(Paragraph::new(lines), area);
}

// --- Insights ---

const SPARK: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

fn sparkline(values: &[u32]) -> String {
    let max = values.iter().copied().max().unwrap_or(0);
    values
        .iter()
        .map(|&v| {
            if max == 0 || v == 0 {
                ' '
            } else {
                SPARK[((v as usize * 7) / max as usize).min(7)]
            }
        })
        .collect()
}

fn fmt_secs(secs: u64) -> String {
    crate::goals::format_mins((secs / 60) as u32)
}

fn needs_line<'a>(theme: &Theme, what: &str, have: u32, need: u32) -> Line<'a> {
    Line::from(Span::styled(
        format!("Needs {}+ {} in this range (have {}).", need, what, have),
        Style::default().fg(theme.muted),
    ))
}

fn heading<'a>(theme: &Theme, title: &str, value: String) -> Line<'a> {
    Line::from(vec![
        Span::styled(
            format!("{:<16}", title),
            Style::default().fg(theme.fg).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            value,
            Style::default()
                .fg(theme.primary)
                .add_modifier(Modifier::BOLD),
        ),
    ])
}

fn quality_card<'a>(app: &App, theme: &Theme, width: usize) -> Vec<Line<'a>> {
    let Some(r) = app.insights.as_ref() else {
        return vec![];
    };
    let ins = &r.focus_quality;
    let Some(q) = ins.data.as_ref() else {
        return vec![
            heading(theme, "Focus quality", String::new()),
            needs_line(theme, "work sessions", ins.have, ins.need),
        ];
    };
    let bar_w = width.saturating_sub(24).clamp(8, 20);
    vec![
        Line::from(vec![
            Span::styled(
                format!("{:<16}", "Focus quality"),
                Style::default().fg(theme.fg).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{}%  ", q.focus_ratio_pct),
                Style::default()
                    .fg(theme.primary)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                crate::ui::segment_bar(q.focus_ratio_pct, bar_w),
                Style::default().fg(theme.work),
            ),
        ]),
        Line::from(Span::styled(
            "of session time spent focused (not paused)",
            Style::default().fg(theme.muted),
        )),
        Line::from(Span::styled(
            format!(
                "{} pauses/session · {}% of countdowns completed",
                q.pauses_per_session, q.completion_rate_pct
            ),
            Style::default().fg(theme.fg),
        )),
        Line::from(Span::styled(
            format!(
                "active {} · paused {}",
                fmt_secs(q.active_secs),
                fmt_secs(q.paused_secs)
            ),
            Style::default().fg(theme.muted),
        )),
    ]
}

fn peak_card<'a>(app: &App, theme: &Theme) -> Vec<Line<'a>> {
    let Some(r) = app.insights.as_ref() else {
        return vec![];
    };
    let ins = &r.peak_hours;
    let Some(p) = ins.data.as_ref() else {
        return vec![
            heading(theme, "Peak hours", String::new()),
            needs_line(theme, "work sessions", ins.have, ins.need),
        ];
    };
    let days = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];
    let week_spark = sparkline(&p.by_weekday);
    let mut week_spans = Vec::new();
    for (d, c) in days.iter().zip(week_spark.chars()) {
        week_spans.push(Span::styled(
            format!("{} ", d),
            Style::default().fg(theme.muted),
        ));
        week_spans.push(Span::styled(
            format!("{}  ", c),
            Style::default().fg(theme.work),
        ));
    }
    vec![
        Line::from(vec![
            Span::styled(
                format!("{:<16}", "Peak hours"),
                Style::default().fg(theme.fg).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                crate::insights::hour_window_label(p.best_window_start),
                Style::default()
                    .fg(theme.primary)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("  ({}% of your focus)", p.best_window_pct),
                Style::default().fg(theme.muted),
            ),
        ]),
        Line::from(Span::styled(
            sparkline(&p.by_hour),
            Style::default().fg(theme.work),
        )),
        Line::from(Span::styled(
            "0     6     12    18   23",
            Style::default().fg(theme.muted),
        )),
        Line::from(week_spans),
        Line::from(vec![
            Span::styled("best day: ", Style::default().fg(theme.muted)),
            Span::styled(p.best_weekday.clone(), Style::default().fg(theme.fg)),
        ]),
    ]
}

fn ratio_phrase(r: f64) -> String {
    if (0.9..=1.1).contains(&r) {
        "tasks take about what you estimate".to_string()
    } else if r > 1.1 {
        format!("tasks take {:.1}× your estimate", r)
    } else {
        format!("tasks take {:.1}× your estimate (faster)", r)
    }
}

fn estimates_card<'a>(app: &App, theme: &Theme, width: usize) -> Vec<Line<'a>> {
    let Some(r) = app.insights.as_ref() else {
        return vec![];
    };
    let ins = &r.estimates;
    let Some(e) = ins.data.as_ref() else {
        return vec![
            heading(theme, "Estimates", String::new()),
            needs_line(theme, "completed tasks with estimates", ins.have, ins.need),
        ];
    };
    let mut lines = vec![heading(theme, "Estimates", ratio_phrase(e.overall_ratio))];
    let bar_w = width.saturating_sub(34).clamp(4, 16);
    let max = e
        .by_project
        .iter()
        .map(|p| p.ratio)
        .fold(1.0, f64::max)
        .min(4.0);
    for p in &e.by_project {
        let filled = ((p.ratio.min(4.0) / max) * bar_w as f64)
            .round()
            .clamp(1.0, bar_w as f64) as usize;
        let color = if p.ratio > 1.1 {
            theme.warning
        } else {
            theme.success
        };
        lines.push(Line::from(vec![
            Span::styled(
                format!("{:<14}", trunc(&p.project, 13)),
                Style::default().fg(theme.fg),
            ),
            Span::styled(
                format!("{:>4.1}×  ", p.ratio),
                Style::default().fg(theme.fg),
            ),
            Span::styled("▰".repeat(filled), Style::default().fg(color)),
            Span::styled(
                format!(
                    "  ({} task{})",
                    p.tasks,
                    if p.tasks == 1 { "" } else { "s" }
                ),
                Style::default().fg(theme.muted),
            ),
        ]));
    }
    lines
}

fn render_insights(f: &mut Frame, app: &mut App, theme: &Theme, area: Rect) {
    if app.insights.is_none() {
        app.refresh_insights();
    }
    if area.width >= 100 {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Percentage(50),
                Constraint::Length(3),
                Constraint::Percentage(50),
            ])
            .split(area);
        let mut left = quality_card(app, theme, cols[0].width as usize);
        left.push(Line::raw(""));
        left.extend(estimates_card(app, theme, cols[0].width as usize));
        let right = peak_card(app, theme);
        f.render_widget(Paragraph::new(left), cols[0]);
        f.render_widget(Paragraph::new(right), cols[2]);
    } else {
        let mut lines = quality_card(app, theme, area.width as usize);
        lines.push(Line::raw(""));
        lines.extend(peak_card(app, theme));
        lines.push(Line::raw(""));
        lines.extend(estimates_card(app, theme, area.width as usize));
        let max_scroll = (lines.len() as u16).saturating_sub(area.height);
        app.insights_scroll = app.insights_scroll.min(max_scroll);
        f.render_widget(Paragraph::new(lines).scroll((app.insights_scroll, 0)), area);
    }
}
