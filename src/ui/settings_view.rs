use crate::app::App;
use crate::db::Database;
use crate::theme::Theme;
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{List, ListItem, ListState, Paragraph},
    Frame,
};

pub fn render(f: &mut Frame, app: &mut App, theme: &Theme, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .margin(2)
        .constraints([Constraint::Length(2), Constraint::Min(10)])
        .split(area);

    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                "Settings",
                Style::default()
                    .fg(theme.primary)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("  ·  tomatui v{}", env!("CARGO_PKG_VERSION")),
                Style::default().fg(theme.muted),
            ),
        ])),
        chunks[0],
    );

    let cfg = &app.config;
    let db_display = Database::display_short_path(app.db.path());
    let rows = [
        ("Focus Duration", format!("{} min", cfg.work_duration_mins)),
        (
            "Short Break Duration",
            format!("{} min", cfg.short_break_mins),
        ),
        (
            "Long Break Duration",
            format!("{} min", cfg.long_break_mins),
        ),
        (
            "Long Break Interval",
            format!("Every {} sessions", cfg.long_break_interval),
        ),
        ("Auto-start Breaks", bool_str(cfg.auto_start_breaks)),
        ("Auto-start Work", bool_str(cfg.auto_start_work)),
        ("Audio Chimes", bool_str(cfg.sound_enabled)),
        ("Desktop Notifications", bool_str(cfg.desktop_notifications)),
        (
            "Transparent Background",
            bool_str(cfg.transparent_background),
        ),
        ("Color Theme", format!("◀ {} ▶", cfg.theme.name())),
        (
            "Data Location (SQLite)",
            format!("{}  (Enter/e to change)", db_display),
        ),
        (
            "Local Calendar Feed",
            if cfg.calendar_feed_enabled {
                format!(
                    "On  (127.0.0.1:{}/tomatui.ics · e: port)",
                    cfg.calendar_feed_port
                )
            } else {
                format!("Off (127.0.0.1:{} · e: port)", cfg.calendar_feed_port)
            },
        ),
        (
            "Daily Backups",
            if app.backup_settings.enabled {
                "On  (on launch · tomatui backup list)".to_string()
            } else {
                "Off".to_string()
            },
        ),
        (
            "Backups to Keep",
            format!("◀ {} ▶", app.backup_settings.keep),
        ),
        (
            "Lifecycle Hooks",
            match app.hooks_summary {
                (_, 0) => "None  (tomatui hooks add)".to_string(),
                (on, total) if on == total => format!("{} active  (tomatui hooks list)", total),
                (on, total) => format!("{} of {} active  (tomatui hooks list)", on, total),
            },
        ),
        (
            "Week Starts On",
            format!(
                "◀ {} ▶  (weekly goals)",
                crate::goals::weekday_name(cfg.week_start)
            ),
        ),
        (
            "Updates",
            match &app.update_status {
                crate::updater::UpdateStatus::Idle => {
                    format!("v{}  (Enter/click to check)", env!("CARGO_PKG_VERSION"))
                }
                crate::updater::UpdateStatus::Checking => "Checking…".to_string(),
                crate::updater::UpdateStatus::UpToDate { version } => {
                    format!("Up to date (v{})  (Enter to re-check)", version)
                }
                crate::updater::UpdateStatus::Available { latest, .. } => {
                    format!("v{} available  (Enter/click to update)", latest)
                }
                crate::updater::UpdateStatus::Updating { target } => {
                    format!("Downloading & verifying v{}…", target)
                }
                crate::updater::UpdateStatus::Updated { version } => {
                    format!("Updated to v{} — restart tomatui", version)
                }
                crate::updater::UpdateStatus::Error(msg) => {
                    format!("{}  (Enter to retry)", msg)
                }
            },
        ),
    ];
    debug_assert_eq!(rows.len(), crate::app::SETTINGS_ROWS);

    let items: Vec<ListItem> = rows
        .iter()
        .enumerate()
        .map(|(i, (label, val))| {
            let selected = i == app.settings_idx;
            let bg = if selected { theme.highlight } else { theme.bg };
            let marker = if selected { "▸ " } else { "  " };
            ListItem::new(Line::from(vec![
                Span::styled(marker, Style::default().fg(theme.primary).bg(bg)),
                Span::styled(
                    format!("{:<26}", label),
                    Style::default().fg(theme.fg).bg(bg),
                ),
                Span::styled(
                    val.as_str(),
                    Style::default()
                        .fg(if selected { theme.primary } else { theme.muted })
                        .bg(bg)
                        .add_modifier(if selected {
                            Modifier::BOLD
                        } else {
                            Modifier::empty()
                        }),
                ),
            ]))
        })
        .collect();

    app.click_targets.settings_list_area = chunks[1];
    let mut state = ListState::default().with_selected(Some(app.settings_idx));
    f.render_stateful_widget(List::new(items), chunks[1], &mut state);
}

fn bool_str(v: bool) -> String {
    if v {
        "On".to_string()
    } else {
        "Off".to_string()
    }
}
