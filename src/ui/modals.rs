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
                let selected = active && app.modal_field_selected && !val.is_empty();
                let style = if selected {
                    Style::default()
                        .fg(theme.button_fg())
                        .bg(theme.primary)
                        .add_modifier(Modifier::BOLD)
                } else if active {
                    Style::default()
                        .fg(theme.fg)
                        .bg(theme.highlight)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(theme.fg).bg(theme.highlight)
                };
                let shown = if active && !selected {
                    format!("{}_", val)
                } else {
                    val.to_string()
                };
                vec![
                    Span::styled(label.to_string(), Style::default().fg(theme.muted)),
                    Span::styled(format!(" {:<4} ", shown), style),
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
                    format!(
                        " Defaults if blank: break {}m, batches 1",
                        app.config.short_break_mins
                    ),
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
        ModalState::GoalEditor(st) => render_goal_editor(f, app, st, theme, area),
        ModalState::CalendarPortEditor { buf } => {
            let popup = centered_rect(54, 8, area);
            f.render_widget(Clear, popup);
            let block = modal_block(" Calendar Feed Port (127.0.0.1) ", theme);
            let inner = block.inner(popup);
            f.render_widget(block, popup);
            let selected = app.modal_field_selected && !buf.is_empty();
            let port_style = if selected {
                Style::default()
                    .fg(theme.button_fg())
                    .bg(theme.primary)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
                    .fg(theme.fg)
                    .bg(theme.highlight)
                    .add_modifier(Modifier::BOLD)
            };
            let lines = vec![
                Line::from(vec![
                    Span::styled(" Port : ", Style::default().fg(theme.muted)),
                    Span::styled(
                        format!(" {}{} ", buf, if selected { "" } else { "_" }),
                        port_style,
                    ),
                ]),
                Line::from(Span::styled(
                    "        1024–65535 (blank resets to 17420)",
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
        ModalState::LogSession {
            focus,
            space_input,
            project_input,
            activity_input,
            duration_buf,
            when_buf,
            notes_input,
            suggestion_idx,
        } => {
            let (active_input, active_matches) = match *focus {
                0 => (space_input.as_str(), app.space_suggestions(space_input)),
                1 => (
                    project_input.as_str(),
                    app.project_suggestions(space_input, project_input),
                ),
                2 => (
                    activity_input.as_str(),
                    app.activity_suggestions(project_input, activity_input),
                ),
                _ => ("", Vec::new()),
            };
            let show_dropdown = *focus <= 2
                && !active_matches.is_empty()
                && (!active_input.trim().is_empty() || suggestion_idx.is_some());
            let extra_h = if show_dropdown {
                dropdown_row_count(active_matches.len()) as u16
            } else {
                1
            };
            let popup = centered_rect(68, 15 + extra_h, area);
            f.render_widget(Clear, popup);
            let block = modal_block(" Log Missed Session ", theme);
            let inner = block.inner(popup);
            f.render_widget(block, popup);

            let input_style = |active: bool, selected: bool| {
                if active && selected {
                    Style::default()
                        .fg(theme.button_fg())
                        .bg(theme.primary)
                        .add_modifier(Modifier::BOLD)
                } else if active {
                    Style::default()
                        .fg(theme.fg)
                        .bg(theme.highlight)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(theme.fg)
                }
            };
            let cursor_for = |active: bool, selected: bool| {
                if active && !selected {
                    "_"
                } else {
                    ""
                }
            };
            let sel_0 = *focus == 0 && app.modal_field_selected && !space_input.is_empty();
            let sel_1 = *focus == 1 && app.modal_field_selected && !project_input.is_empty();
            let sel_2 = *focus == 2 && app.modal_field_selected && !activity_input.is_empty();
            let sel_3 = *focus == 3 && app.modal_field_selected && !duration_buf.is_empty();
            let sel_4 = *focus == 4 && app.modal_field_selected && !when_buf.is_empty();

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

            let mut lines = vec![Line::from(vec![
                Span::styled(" Space    : ", Style::default().fg(theme.muted)),
                Span::styled(
                    format!(" {}{} ", space_display, cursor_for(*focus == 0, sel_0)),
                    if *focus == 0 {
                        input_style(true, sel_0)
                    } else if space_input.is_empty() {
                        Style::default().fg(theme.muted)
                    } else {
                        Style::default().fg(theme.secondary)
                    },
                ),
            ])];
            if *focus == 0 {
                if show_dropdown {
                    push_dropdown_lines(
                        &mut lines,
                        "            ",
                        &active_matches,
                        *suggestion_idx,
                        field_w,
                        theme,
                        theme.secondary,
                    );
                } else if !active_matches.is_empty() {
                    lines.push(Line::from(Span::styled(
                        format!(
                            "            type to filter or ↑↓ browse ({})",
                            active_matches.len()
                        ),
                        Style::default().fg(theme.muted),
                    )));
                }
            }

            lines.push(Line::from(vec![
                Span::styled(" Project  : ", Style::default().fg(theme.muted)),
                Span::styled(
                    format!(" {}{} ", proj_display, cursor_for(*focus == 1, sel_1)),
                    input_style(*focus == 1, sel_1),
                ),
            ]));
            if *focus == 1 {
                if show_dropdown {
                    push_dropdown_lines(
                        &mut lines,
                        "            ",
                        &active_matches,
                        *suggestion_idx,
                        field_w,
                        theme,
                        theme.primary,
                    );
                } else if !active_matches.is_empty() {
                    lines.push(Line::from(Span::styled(
                        format!(
                            "            type to filter or ↑↓ browse ({})",
                            active_matches.len()
                        ),
                        Style::default().fg(theme.muted),
                    )));
                }
            }

            lines.push(Line::from(vec![
                Span::styled(" Activity : ", Style::default().fg(theme.muted)),
                Span::styled(
                    format!(" {}{} ", act_display, cursor_for(*focus == 2, sel_2)),
                    input_style(*focus == 2, sel_2),
                ),
            ]));
            if *focus == 2 {
                if show_dropdown {
                    push_dropdown_lines(
                        &mut lines,
                        "            ",
                        &active_matches,
                        *suggestion_idx,
                        field_w,
                        theme,
                        theme.fg,
                    );
                } else if !active_matches.is_empty() {
                    lines.push(Line::from(Span::styled(
                        format!(
                            "            type to filter or ↑↓ browse ({})",
                            active_matches.len()
                        ),
                        Style::default().fg(theme.muted),
                    )));
                }
            }

            lines.push(Line::raw(""));
            lines.push(Line::from(vec![
                Span::styled(" Duration : ", Style::default().fg(theme.muted)),
                Span::styled(
                    format!(" {}{}m ", duration_buf, cursor_for(*focus == 3, sel_3)),
                    input_style(*focus == 3, sel_3),
                ),
                Span::styled("  (↑↓ ±5m)", Style::default().fg(theme.muted)),
            ]));
            lines.push(Line::from(vec![
                Span::styled(" Start    : ", Style::default().fg(theme.muted)),
                Span::styled(
                    format!(" {}{} ", when_buf, cursor_for(*focus == 4, sel_4)),
                    input_style(*focus == 4, sel_4),
                ),
                Span::styled(
                    "  (now, HH:MM, YYYY-MM-DD HH:MM)",
                    Style::default().fg(theme.muted),
                ),
            ]));
            lines.push(Line::from(vec![
                Span::styled(" Notes    : ", Style::default().fg(theme.muted)),
                Span::styled(
                    format!(" {}{} ", notes_display, if *focus == 5 { "_" } else { "" }),
                    input_style(*focus == 5, false),
                ),
            ]));
            lines.push(Line::raw(""));
            lines.push(Line::from(Span::styled(
                " Tab Next/Pick  ↑↓ Select  Enter Log  Esc Cancel",
                Style::default().fg(theme.primary),
            )));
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
            space_suggestion_idx,
        } => {
            let is_editing = edit_project_id.is_some() || edit_activity_id.is_some();
            let title = match (*is_activity, is_editing) {
                (true, true) => " Edit Activity ",
                (true, false) => " Add Activity ",
                (false, true) => " Edit Project ",
                (false, false) => " Add Project ",
            };
            let space_matches = if !*is_activity && *focus == 1 {
                app.space_suggestions(space_buf)
            } else {
                Vec::new()
            };
            let show_space_dd = !*is_activity
                && *focus == 1
                && !space_matches.is_empty()
                && (!space_buf.trim().is_empty() || space_suggestion_idx.is_some());
            let extra_h = if show_space_dd {
                dropdown_row_count(space_matches.len()) as u16
            } else {
                1
            };
            let popup = centered_rect(60, 10 + extra_h, area);
            f.render_widget(Clear, popup);
            let block = modal_block(title, theme);
            let inner = block.inner(popup);
            f.render_widget(block, popup);

            let max_w = (inner.width as usize).saturating_sub(13).max(10);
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
                let est_sel = *focus == 1 && app.modal_field_selected && !est_buf.is_empty();
                lines.push(Line::raw(""));
                lines.push(Line::from(vec![
                    Span::styled(" Est. Pomodoros: ", Style::default().fg(theme.muted)),
                    Span::styled(
                        format!(
                            " {}{} ",
                            est_buf,
                            if *focus == 1 && !est_sel { "_" } else { "" }
                        ),
                        if est_sel {
                            Style::default()
                                .fg(theme.button_fg())
                                .bg(theme.primary)
                                .add_modifier(Modifier::BOLD)
                        } else if *focus == 1 {
                            Style::default()
                                .fg(theme.fg)
                                .bg(theme.highlight)
                                .add_modifier(Modifier::BOLD)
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
                let space_sel = *focus == 1 && app.modal_field_selected && !space_buf.is_empty();
                let space_vis = if space_buf.is_empty() {
                    "(optional — e.g. Work, School)".to_string()
                } else {
                    visible_input_tail(space_buf, max_w)
                };
                lines.push(Line::raw(""));
                lines.push(Line::from(vec![
                    Span::styled(" Space : ", Style::default().fg(theme.muted)),
                    Span::styled(
                        format!(
                            " {}{} ",
                            space_vis,
                            if *focus == 1 && !space_sel { "_" } else { "" }
                        ),
                        if space_sel {
                            Style::default()
                                .fg(theme.button_fg())
                                .bg(theme.primary)
                                .add_modifier(Modifier::BOLD)
                        } else if *focus == 1 {
                            Style::default()
                                .fg(theme.fg)
                                .bg(theme.highlight)
                                .add_modifier(Modifier::BOLD)
                        } else {
                            Style::default().fg(if space_buf.is_empty() {
                                theme.muted
                            } else {
                                theme.secondary
                            })
                        },
                    ),
                ]));
                if show_space_dd {
                    push_dropdown_lines(
                        &mut lines,
                        "         ",
                        &space_matches,
                        *space_suggestion_idx,
                        max_w,
                        theme,
                        theme.secondary,
                    );
                } else if !app.spaces.is_empty() {
                    lines.push(Line::from(Span::styled(
                        format!(
                            "         type to filter or ↑↓ browse ({})",
                            app.spaces.len()
                        ),
                        Style::default().fg(theme.muted),
                    )));
                }
            }
            lines.push(Line::raw(""));
            lines.push(Line::from(Span::styled(
                " Tab Next/Pick   ↑↓ Select   Enter Save   Esc Cancel",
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
            suggestion_idx,
        } => {
            let is_history = session_id.is_some();
            let title = if is_history {
                " Edit Session "
            } else {
                " Select Space, Project & Activity "
            };
            let (active_input, active_matches) = match *focus {
                0 => (space_input.as_str(), app.space_suggestions(space_input)),
                1 => (
                    project_input.as_str(),
                    app.project_suggestions(space_input, project_input),
                ),
                2 => (
                    activity_input.as_str(),
                    app.activity_suggestions(project_input, activity_input),
                ),
                _ => ("", Vec::new()),
            };
            let show_dropdown = *focus <= 2
                && !active_matches.is_empty()
                && (!active_input.trim().is_empty() || suggestion_idx.is_some());
            let extra_h = if show_dropdown {
                dropdown_row_count(active_matches.len()) as u16
            } else {
                1
            };
            let base_h = if is_history { 14 } else { 11 };
            let popup = centered_rect(64, base_h + extra_h, area);
            f.render_widget(Clear, popup);
            let block = modal_block(title, theme);
            let inner = block.inner(popup);
            f.render_widget(block, popup);

            let input_style = |active: bool, selected: bool| {
                if active && selected {
                    Style::default()
                        .fg(theme.button_fg())
                        .bg(theme.primary)
                        .add_modifier(Modifier::BOLD)
                } else if active {
                    Style::default()
                        .fg(theme.fg)
                        .bg(theme.highlight)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(theme.fg)
                }
            };
            let cursor_for = |active: bool, selected: bool| {
                if active && !selected {
                    "_"
                } else {
                    ""
                }
            };
            let sel_0 = *focus == 0 && app.modal_field_selected && !space_input.is_empty();
            let sel_1 = *focus == 1 && app.modal_field_selected && !project_input.is_empty();
            let sel_2 = *focus == 2 && app.modal_field_selected && !activity_input.is_empty();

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

            let mut lines = vec![Line::from(vec![
                Span::styled(" Space    : ", Style::default().fg(theme.muted)),
                Span::styled(
                    format!(" {}{} ", space_display, cursor_for(*focus == 0, sel_0)),
                    if *focus == 0 {
                        input_style(true, sel_0)
                    } else if space_input.is_empty() {
                        Style::default().fg(theme.muted)
                    } else {
                        Style::default().fg(theme.secondary)
                    },
                ),
            ])];
            if *focus == 0 {
                if show_dropdown {
                    push_dropdown_lines(
                        &mut lines,
                        "            ",
                        &active_matches,
                        *suggestion_idx,
                        field_w,
                        theme,
                        theme.secondary,
                    );
                } else if !active_matches.is_empty() {
                    lines.push(Line::from(Span::styled(
                        format!(
                            "            type to filter or ↑↓ browse ({})",
                            active_matches.len()
                        ),
                        Style::default().fg(theme.muted),
                    )));
                } else {
                    lines.push(Line::from(Span::styled(
                        "            type to search or create new (optional)",
                        Style::default().fg(theme.muted),
                    )));
                }
            }

            lines.push(Line::raw(""));
            lines.push(Line::from(vec![
                Span::styled(" Project  : ", Style::default().fg(theme.muted)),
                Span::styled(
                    format!(" {}{} ", proj_display, cursor_for(*focus == 1, sel_1)),
                    input_style(*focus == 1, sel_1),
                ),
            ]));
            if *focus == 1 {
                if show_dropdown {
                    push_dropdown_lines(
                        &mut lines,
                        "            ",
                        &active_matches,
                        *suggestion_idx,
                        field_w,
                        theme,
                        theme.primary,
                    );
                } else if !active_matches.is_empty() {
                    lines.push(Line::from(Span::styled(
                        format!(
                            "            type to filter or ↑↓ browse ({})",
                            active_matches.len()
                        ),
                        Style::default().fg(theme.muted),
                    )));
                } else {
                    lines.push(Line::from(Span::styled(
                        "            type to search or create new project",
                        Style::default().fg(theme.muted),
                    )));
                }
            }

            lines.push(Line::raw(""));
            lines.push(Line::from(vec![
                Span::styled(" Activity : ", Style::default().fg(theme.muted)),
                Span::styled(
                    format!(" {}{} ", act_display, cursor_for(*focus == 2, sel_2)),
                    input_style(*focus == 2, sel_2),
                ),
            ]));
            if *focus == 2 {
                if show_dropdown {
                    push_dropdown_lines(
                        &mut lines,
                        "            ",
                        &active_matches,
                        *suggestion_idx,
                        field_w,
                        theme,
                        theme.fg,
                    );
                } else if !active_matches.is_empty() {
                    lines.push(Line::from(Span::styled(
                        format!(
                            "            type to filter or ↑↓ browse ({})",
                            active_matches.len()
                        ),
                        Style::default().fg(theme.muted),
                    )));
                } else {
                    lines.push(Line::from(Span::styled(
                        "            type to search or create new activity",
                        Style::default().fg(theme.muted),
                    )));
                }
            }

            if is_history {
                lines.push(Line::raw(""));
                lines.push(Line::from(vec![
                    Span::styled(" Status   : ", Style::default().fg(theme.muted)),
                    Span::styled(
                        format!(" ◀ {} ▶ ", status.as_str()),
                        input_style(*focus == 3, false),
                    ),
                ]));
                lines.push(Line::raw(""));
                lines.push(Line::from(vec![
                    Span::styled(" Notes    : ", Style::default().fg(theme.muted)),
                    Span::styled(
                        format!(" {}{} ", notes_display, if *focus == 4 { "_" } else { "" }),
                        input_style(*focus == 4, false),
                    ),
                ]));
            }

            lines.push(Line::raw(""));
            lines.push(Line::from(Span::styled(
                " Tab Next/Pick  ↑↓ Select  → Fill  Enter Save  Esc Cancel",
                Style::default().fg(theme.primary),
            )));
            f.render_widget(Paragraph::new(lines), inner);
        }
    }
}

fn render_help(f: &mut Frame, theme: &Theme, area: Rect) {
    let popup = centered_rect(74, 21, area);
    f.render_widget(Clear, popup);
    let block = modal_block(" Keyboard & Mouse Shortcuts ", theme);
    let inner = block.inner(popup);
    f.render_widget(block, popup);

    let lines = vec![
        Line::from(" 1-5 / T P H S G / Tab Jump to Time, Projects, History, Stats, Goals"),
        Line::from(" ,  /  Esc             Open Settings / Return from Settings"),
        Line::raw(""),
        Line::from(" Time:"),
        Line::from("   Enter / Space     Start, Pause, or Resume"),
        Line::from("   m                 Switch mode: Timer (countdown) / Track (count up)"),
        Line::from("   p                 Assign or change Space / Project / Activity"),
        Line::from("   t                 Set Plan (presets or focus, break, batches)"),
        Line::from("   + / -             Extend or trim active timer by 5 minutes"),
        Line::from("   n / s / Esc       Edit note / Skip phase / Stop (Save in Track)"),
        Line::raw(""),
        Line::from(" Projects: ←→ panes · a Add · e Edit · Space Done · d×2 Del"),
        Line::from(" History : ←→ Space · a Log · e/Enter Edit · u Unassigned · d×2 Del"),
        Line::from(" Stats   : ←→ Space [All, spaces] · r Cycle Range · i Insights"),
        Line::from(" Goals   : a Add · e/Enter Edit · Space Pause · d×2 Del"),
        Line::from(" CLI     : tomatui guide --json  |  tomatui import --json"),
        Line::raw(""),
        Line::from(Span::styled(
            " Press Esc, ?, or Enter to close",
            Style::default().fg(theme.primary),
        )),
    ];
    f.render_widget(Paragraph::new(lines), inner);
}

const MAX_DROPDOWN_ROWS: usize = 4;

fn dropdown_row_count(total: usize) -> usize {
    if total == 0 {
        1
    } else if total > MAX_DROPDOWN_ROWS {
        MAX_DROPDOWN_ROWS + 1
    } else {
        total
    }
}

fn push_dropdown_lines(
    lines: &mut Vec<Line<'static>>,
    indent: &str,
    matches: &[String],
    selected: Option<usize>,
    max_w: usize,
    theme: &Theme,
    item_color: ratatui::style::Color,
) {
    let total = matches.len();
    let visible_n = total.min(MAX_DROPDOWN_ROWS);
    let start = match selected {
        Some(idx) if idx >= visible_n => (idx + 1 - visible_n).min(total - visible_n),
        _ => 0,
    };
    let end = (start + visible_n).min(total);
    let text_w = max_w.saturating_sub(2).max(8);

    for (idx, item) in matches.iter().enumerate().take(end).skip(start) {
        let is_sel = selected == Some(idx);
        let truncated = trunc_ellipsis(item, text_w);
        if is_sel {
            lines.push(Line::from(vec![
                Span::raw(indent.to_string()),
                Span::styled(
                    format!("▸ {:<width$}", truncated, width = text_w),
                    Style::default()
                        .fg(theme.button_fg())
                        .bg(theme.primary)
                        .add_modifier(Modifier::BOLD),
                ),
            ]));
        } else {
            lines.push(Line::from(vec![
                Span::raw(indent.to_string()),
                Span::styled(format!("  {}", truncated), Style::default().fg(item_color)),
            ]));
        }
    }
    if total > visible_n {
        lines.push(Line::from(Span::styled(
            format!("{}  … +{} more (↑↓ scroll)", indent, total - visible_n),
            Style::default().fg(theme.muted),
        )));
    }
}

fn trunc_ellipsis(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else if max_chars <= 1 {
        "…".to_string()
    } else {
        let mut out: String = s.chars().take(max_chars - 1).collect();
        out.push('…');
        out
    }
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

fn render_goal_editor(
    f: &mut Frame,
    app: &App,
    st: &crate::app_goals::GoalEditorState,
    theme: &Theme,
    area: Rect,
) {
    use crate::app_goals::SCOPE_KINDS;
    use crate::goals::Metric;

    let show_name = st.scope_kind != 0;
    // 9 content lines (+1 for the Space/project picker) + 2 border rows.
    let height = if show_name { 12 } else { 11 };
    let popup = centered_rect(72, height, area);
    f.render_widget(Clear, popup);
    let title = if st.edit_id.is_some() {
        " Edit Goal "
    } else {
        " Add Goal "
    };
    let block = modal_block(title, theme);
    let inner = block.inner(popup);
    f.render_widget(block, popup);

    let label =
        |t: &'static str| Span::styled(format!(" {:<10}: ", t), Style::default().fg(theme.muted));
    // ◀ value ▶ chooser; highlighted when focused.
    let chooser = |value: String, focused: bool| {
        if focused {
            Span::styled(
                format!(" ◀ {} ▶ ", value),
                Style::default()
                    .fg(theme.fg)
                    .bg(theme.highlight)
                    .add_modifier(Modifier::BOLD),
            )
        } else {
            Span::styled(format!("   {}   ", value), Style::default().fg(theme.fg))
        }
    };

    let target_focused = st.focus == 2;
    let target_sel = target_focused && app.modal_field_selected && !st.target_buf.is_empty();
    let target_style = if target_sel {
        Style::default()
            .fg(theme.button_fg())
            .bg(theme.primary)
            .add_modifier(Modifier::BOLD)
    } else if target_focused {
        Style::default()
            .fg(theme.fg)
            .bg(theme.highlight)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(theme.fg).bg(theme.highlight)
    };
    let target_hint = match st.metric {
        Metric::FocusMins => "e.g. 90m, 4h, 2h30m",
        Metric::Pomodoros => "completed pomodoros, 1–500",
    };

    let mut lines = vec![
        Line::from(vec![
            label("Period"),
            chooser(st.period.label().to_string(), st.focus == 0),
        ]),
        Line::from(vec![
            label("Measure"),
            chooser(st.metric.label().to_string(), st.focus == 1),
        ]),
        Line::from(vec![
            label("Target"),
            Span::styled(
                format!(
                    " {}{} ",
                    st.target_buf,
                    if target_focused && !target_sel {
                        "_"
                    } else {
                        ""
                    }
                ),
                target_style,
            ),
            Span::styled(
                format!("  {}", target_hint),
                Style::default().fg(theme.muted),
            ),
        ]),
        Line::raw(""),
        Line::from(vec![
            label("Counts"),
            chooser(SCOPE_KINDS[st.scope_kind].to_string(), st.focus == 3),
        ]),
    ];
    if show_name {
        let choices = app.goal_scope_choices(st.scope_kind);
        let value = if choices.is_empty() {
            format!(
                "(no {} yet)",
                if st.scope_kind == 1 {
                    "Spaces"
                } else {
                    "projects"
                }
            )
        } else if st.scope_name.is_empty() {
            "(choose with ←→)".to_string()
        } else {
            st.scope_name.clone()
        };
        let kind = if st.scope_kind == 1 {
            "Space"
        } else {
            "Project"
        };
        lines.push(Line::from(vec![
            Span::styled(format!(" {:<10}: ", kind), Style::default().fg(theme.muted)),
            chooser(value, st.focus == 4),
        ]));
    }
    lines.push(Line::raw(""));
    match &st.error {
        Some(e) => lines.push(Line::from(Span::styled(
            format!(" {}", e),
            Style::default().fg(theme.warning),
        ))),
        None => lines.push(Line::from(Span::styled(
            " Stopped-early sessions count toward focus time; breaks never do.",
            Style::default().fg(theme.muted),
        ))),
    }
    lines.push(Line::raw(""));
    lines.push(Line::from(Span::styled(
        " ↑↓/Tab Field   ←→ Change   Enter Save   Esc Cancel",
        Style::default().fg(theme.primary),
    )));
    f.render_widget(Paragraph::new(lines), inner);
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
