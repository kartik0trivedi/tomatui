use crate::app::{App, ModalState};
use crate::theme::Theme;
use ratatui::{
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph},
    Frame,
};

pub fn render(f: &mut Frame, app: &App, theme: &Theme, area: Rect) {
    match &app.modal {
        ModalState::None => {}
        ModalState::Help => render_help(f, theme, area),
        ModalState::PlanEditor {
            focus,
            work_buf,
            break_buf,
            batches_buf,
        } => {
            let popup = centered_rect(58, 11, area);
            f.render_widget(Clear, popup);
            let block = modal_block(" Set Plan ", theme);
            let inner = block.inner(popup);
            f.render_widget(block, popup);

            let field = |label: &str, val: &str, active: bool| {
                let style = if active {
                    Style::default()
                        .fg(theme.button_fg())
                        .bg(theme.primary)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(theme.fg).bg(theme.highlight)
                };
                vec![
                    Span::styled(label.to_string(), Style::default().fg(theme.muted)),
                    Span::styled(format!(" {:<4} ", val), style),
                    Span::raw("  "),
                ]
            };

            let mut row = vec![Span::raw(" ")];
            row.extend(field("Focus(m):", work_buf, *focus == 0));
            row.extend(field("Break(5):", break_buf, *focus == 1));
            row.extend(field("Batches(1):", batches_buf, *focus == 2));

            let lines = vec![
                Line::from(Span::styled(
                    " Quick presets:  [a] 25m×1   [b] 25m×2   [c] 50m×2",
                    Style::default().fg(theme.muted),
                )),
                Line::raw(""),
                Line::from(Span::styled(
                    " Or enter 3 numbers (Tab / ←→ to move):",
                    Style::default().fg(theme.fg),
                )),
                Line::raw(""),
                Line::from(row),
                Line::raw(""),
                Line::from(Span::styled(
                    " Defaults if blank: break 5m, batches 1",
                    Style::default().fg(theme.muted),
                )),
                Line::from(Span::styled(
                    " Enter Apply   Esc Cancel",
                    Style::default().fg(theme.primary),
                )),
            ];
            f.render_widget(Paragraph::new(lines), inner);
        }
        ModalState::NoteEditor { buf } => {
            let popup = centered_rect(54, 7, area);
            f.render_widget(Clear, popup);
            let block = modal_block(" Session Note ", theme);
            let inner = block.inner(popup);
            f.render_widget(block, popup);
            let max_w = (inner.width as usize).saturating_sub(4).max(8);
            let visible = visible_input_tail(buf, max_w);
            let lines = vec![
                Line::from(Span::styled(
                    format!(" {}_ ", visible),
                    Style::default().fg(theme.fg).bg(theme.highlight),
                )),
                Line::raw(""),
                Line::from(Span::styled(
                    " Enter Save   Esc Cancel",
                    Style::default().fg(theme.muted),
                )),
            ];
            f.render_widget(Paragraph::new(lines), inner);
        }
        ModalState::DbPathEditor { buf } => {
            let popup = centered_rect(68, 9, area);
            f.render_widget(Clear, popup);
            let block = modal_block(" Change Data Location (SQLite) ", theme);
            let inner = block.inner(popup);
            f.render_widget(block, popup);
            let max_w = (inner.width as usize).saturating_sub(4).max(8);
            let visible = visible_input_tail(buf, max_w);
            let lines = vec![
                Line::from(Span::styled(
                    " Enter file or folder path (supports ~/, blank resets default):",
                    Style::default().fg(theme.muted),
                )),
                Line::raw(""),
                Line::from(Span::styled(
                    format!(" {}_ ", visible),
                    Style::default().fg(theme.fg).bg(theme.highlight),
                )),
                Line::raw(""),
                Line::from(Span::styled(
                    " Copies existing DB if target doesn't exist yet.",
                    Style::default().fg(theme.muted),
                )),
                Line::from(Span::styled(
                    " Enter Save & Switch   Esc Cancel",
                    Style::default().fg(theme.primary),
                )),
            ];
            f.render_widget(Paragraph::new(lines), inner);
        }
        ModalState::SpaceEditor {
            original_name,
            name_buf,
        } => {
            let title = if original_name.is_some() {
                " Edit Space "
            } else {
                " Add Space "
            };
            let popup = centered_rect(54, 8, area);
            f.render_widget(Clear, popup);
            let block = modal_block(title, theme);
            let inner = block.inner(popup);
            f.render_widget(block, popup);

            let max_w = (inner.width as usize).saturating_sub(12).max(10);
            let name_vis = visible_input_tail(name_buf, max_w);
            let lines = vec![
                Line::from(vec![
                    Span::styled(" Space : ", Style::default().fg(theme.muted)),
                    Span::styled(
                        format!(" {}_ ", name_vis),
                        Style::default()
                            .fg(theme.fg)
                            .bg(theme.highlight)
                            .add_modifier(Modifier::BOLD),
                    ),
                ]),
                Line::from(Span::styled(
                    "         e.g. School, Work, Client, Personal",
                    Style::default().fg(theme.muted),
                )),
                Line::raw(""),
                Line::from(Span::styled(
                    " Enter Save   Esc Cancel",
                    Style::default().fg(theme.primary),
                )),
            ];
            f.render_widget(Paragraph::new(lines), inner);
        }
        ModalState::ItemEditor {
            edit_project_id,
            edit_activity_id,
            is_activity,
            name_buf,
            space_buf,
            est_buf,
            focus,
        } => {
            let is_editing = edit_project_id.is_some() || edit_activity_id.is_some();
            let title = match (*is_activity, is_editing) {
                (true, true) => " Edit Activity ",
                (true, false) => " Add Activity ",
                (false, true) => " Edit Project ",
                (false, false) => " Add Project ",
            };
            let popup = centered_rect(56, 10, area);
            f.render_widget(Clear, popup);
            let block = modal_block(title, theme);
            let inner = block.inner(popup);
            f.render_widget(block, popup);

            let max_w = (inner.width as usize).saturating_sub(12).max(10);
            let name_vis = visible_input_tail(name_buf, max_w);
            let mut lines = vec![Line::from(vec![
                Span::styled(" Name  : ", Style::default().fg(theme.muted)),
                Span::styled(
                    format!(" {}{} ", name_vis, if *focus == 0 { "_" } else { "" }),
                    if *focus == 0 {
                        Style::default().fg(theme.fg).bg(theme.highlight)
                    } else {
                        Style::default().fg(theme.fg)
                    },
                ),
            ])];
            if *is_activity {
                lines.push(Line::raw(""));
                lines.push(Line::from(vec![
                    Span::styled(" Est. Pomodoros: ", Style::default().fg(theme.muted)),
                    Span::styled(
                        format!(" {} ", est_buf),
                        if *focus == 1 {
                            Style::default().fg(theme.button_fg()).bg(theme.primary)
                        } else {
                            Style::default().fg(theme.fg).bg(theme.highlight)
                        },
                    ),
                ]));
                lines.push(Line::from(Span::styled(
                    "         ↑↓/←→ adjust or type number",
                    Style::default().fg(theme.muted),
                )));
            } else {
                let space_vis = if space_buf.is_empty() {
                    "(optional — e.g. Work, School)".to_string()
                } else {
                    visible_input_tail(space_buf, max_w)
                };
                lines.push(Line::raw(""));
                lines.push(Line::from(vec![
                    Span::styled(" Space : ", Style::default().fg(theme.muted)),
                    Span::styled(
                        format!(" {}{} ", space_vis, if *focus == 1 { "_" } else { "" }),
                        if *focus == 1 {
                            Style::default().fg(theme.fg).bg(theme.highlight)
                        } else {
                            Style::default().fg(if space_buf.is_empty() {
                                theme.muted
                            } else {
                                theme.secondary
                            })
                        },
                    ),
                ]));
                if !app.spaces.is_empty() {
                    lines.push(Line::from(Span::styled(
                        "         ↑↓/←→ cycle existing spaces or type new",
                        Style::default().fg(theme.muted),
                    )));
                }
            }
            lines.push(Line::raw(""));
            lines.push(Line::from(Span::styled(
                " Tab Next Field   Enter Save   Esc Cancel",
                Style::default().fg(theme.primary),
            )));
            f.render_widget(Paragraph::new(lines), inner);
        }
        ModalState::ContextPicker {
            session_id,
            focus,
            space_input,
            project_input,
            activity_input,
            status,
            notes_input,
            ..
        } => {
            let is_history = session_id.is_some();
            let title = if is_history {
                " Edit Session "
            } else {
                " Select Space, Project & Activity "
            };
            let popup = centered_rect(64, if is_history { 17 } else { 14 }, area);
            f.render_widget(Clear, popup);
            let block = modal_block(title, theme);
            let inner = block.inner(popup);
            f.render_widget(block, popup);

            let input_style = |active: bool| {
                if active {
                    Style::default()
                        .fg(theme.fg)
                        .bg(theme.highlight)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(theme.fg)
                }
            };

            let field_w = (inner.width as usize).saturating_sub(16).max(10);
            let space_display = if space_input.is_empty() {
                "(none — optional)".to_string()
            } else {
                visible_input_tail(space_input, field_w)
            };
            let proj_display = if project_input.is_empty() {
                "(unassigned)".to_string()
            } else {
                visible_input_tail(project_input, field_w)
            };
            let act_display = if activity_input.is_empty() {
                "(none)".to_string()
            } else {
                visible_input_tail(activity_input, field_w)
            };
            let notes_display = visible_input_tail(notes_input, field_w);

            let mut lines = vec![
                Line::from(vec![
                    Span::styled(" Space    : ", Style::default().fg(theme.muted)),
                    Span::styled(
                        format!(" {}{} ", space_display, if *focus == 0 { "_" } else { "" }),
                        if *focus == 0 {
                            input_style(true)
                        } else if space_input.is_empty() {
                            Style::default().fg(theme.muted)
                        } else {
                            Style::default().fg(theme.secondary)
                        },
                    ),
                ]),
                Line::from(Span::styled(
                    "            ↑↓ cycle existing or type new (optional)",
                    Style::default().fg(theme.muted),
                )),
                Line::raw(""),
                Line::from(vec![
                    Span::styled(" Project  : ", Style::default().fg(theme.muted)),
                    Span::styled(
                        format!(" {}{} ", proj_display, if *focus == 1 { "_" } else { "" }),
                        input_style(*focus == 1),
                    ),
                ]),
                Line::from(Span::styled(
                    "            ↑↓ cycle existing or type new name",
                    Style::default().fg(theme.muted),
                )),
                Line::raw(""),
                Line::from(vec![
                    Span::styled(" Activity : ", Style::default().fg(theme.muted)),
                    Span::styled(
                        format!(" {}{} ", act_display, if *focus == 2 { "_" } else { "" }),
                        input_style(*focus == 2),
                    ),
                ]),
                Line::from(Span::styled(
                    "            ↑↓ cycle existing or type new",
                    Style::default().fg(theme.muted),
                )),
            ];

            if is_history {
                lines.push(Line::raw(""));
                lines.push(Line::from(vec![
                    Span::styled(" Status   : ", Style::default().fg(theme.muted)),
                    Span::styled(
                        format!(" ◀ {} ▶ ", status.as_str()),
                        input_style(*focus == 3),
                    ),
                ]));
                lines.push(Line::raw(""));
                lines.push(Line::from(vec![
                    Span::styled(" Notes    : ", Style::default().fg(theme.muted)),
                    Span::styled(
                        format!(" {}{} ", notes_display, if *focus == 4 { "_" } else { "" }),
                        input_style(*focus == 4),
                    ),
                ]));
            }

            lines.push(Line::raw(""));
            lines.push(Line::from(Span::styled(
                " Tab Next Field   Enter Save   Esc Cancel",
                Style::default().fg(theme.primary),
            )));
            f.render_widget(Paragraph::new(lines), inner);
        }
    }
}

fn render_help(f: &mut Frame, theme: &Theme, area: Rect) {
    let popup = centered_rect(72, 18, area);
    f.render_widget(Clear, popup);
    let block = modal_block(" Keyboard & Mouse Shortcuts ", theme);
    let inner = block.inner(popup);
    f.render_widget(block, popup);

    let lines = vec![
        Line::from(" 1-4 / T P H S / Tab   Jump to Timer, Projects, History, Stats"),
        Line::from(" ,  /  Esc             Open Settings / Return from Settings"),
        Line::raw(""),
        Line::from(" Timer:"),
        Line::from("   Enter / Space     Start, Pause, or Resume"),
        Line::from("   p                 Assign or change Space / Project / Activity"),
        Line::from("   t                 Set Plan (presets or focus, break, batches)"),
        Line::from("   n / s / Esc       Edit note / Skip phase / Stop"),
        Line::raw(""),
        Line::from(" Projects: ←→ panes · a Add · e Edit · Space Done · d×2 Del"),
        Line::from(" History : ←→ Space · e/Enter Edit · u Unassigned · d×2 Del"),
        Line::from(" Stats   : ←→ Space [All, spaces] · r Cycle Range"),
        Line::from(" CLI     : tomatui guide --json  |  tomatui import --json"),
        Line::raw(""),
        Line::from(Span::styled(
            " Press Esc, ?, or Enter to close",
            Style::default().fg(theme.primary),
        )),
    ];
    f.render_widget(Paragraph::new(lines), inner);
}

fn modal_block<'a>(title: &'a str, theme: &Theme) -> Block<'a> {
    Block::default()
        .title(Span::styled(
            title,
            Style::default()
                .fg(theme.primary)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.primary))
        .style(Style::default().bg(theme.bg).fg(theme.fg))
}

/// Shows the tail of a text input so the latest typed characters and cursor remain visible
/// while earlier characters scroll off to the left with a leading `…`.
fn visible_input_tail(text: &str, max_chars: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max_chars {
        text.to_string()
    } else if max_chars <= 1 {
        chars.last().map(|c| c.to_string()).unwrap_or_default()
    } else {
        let start = chars.len() - (max_chars - 1);
        let mut out = String::with_capacity(max_chars + 3);
        out.push('…');
        out.extend(&chars[start..]);
        out
    }
}

fn centered_rect(width: u16, height: u16, area: Rect) -> Rect {
    let w = width.min(area.width.saturating_sub(2));
    let h = height.min(area.height.saturating_sub(2));
    Rect::new(
        area.x + (area.width.saturating_sub(w)) / 2,
        area.y + (area.height.saturating_sub(h)) / 2,
        w,
        h,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_visible_input_tail_scrolls_left_when_exceeding_width() {
        assert_eq!(visible_input_tail("short", 10), "short");
        assert_eq!(visible_input_tail("0123456789", 10), "0123456789");
        assert_eq!(visible_input_tail("0123456789abc", 10), "…456789abc");
    }
}
