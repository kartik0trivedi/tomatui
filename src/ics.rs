use crate::db::{SessionRecord, SessionStatus};
use crate::timer::PomodoroPhase;
use chrono::{DateTime, Duration, Utc};

/// Renders completed and partial work sessions as an RFC 5545 iCalendar (`.ics`) document.
/// Uses UTC timestamps (`YYYYMMDDTHHMMSSZ`), stable `UID:<session_id>@tomatui` identifiers
/// for duplicate-free updates, proper text escaping, and 75-octet CRLF line folding.
pub fn render_ics(sessions: &[SessionRecord], cal_name: &str) -> String {
    let mut lines: Vec<String> = vec![
        "BEGIN:VCALENDAR".to_string(),
        "VERSION:2.0".to_string(),
        "PRODID:-//tomatui//Focus Timer//EN".to_string(),
        "CALSCALE:GREGORIAN".to_string(),
        "METHOD:PUBLISH".to_string(),
        format!("X-WR-CALNAME:{}", escape_ics_text(cal_name)),
        "REFRESH-INTERVAL;VALUE=DURATION:PT5M".to_string(),
        "X-PUBLISHED-TTL:PT5M".to_string(),
    ];

    for s in sessions {
        if s.phase != PomodoroPhase::Work
            || !matches!(s.status, SessionStatus::Completed | SessionStatus::Partial)
        {
            continue;
        }
        let Ok(start_dt) = DateTime::parse_from_rfc3339(&s.started_at) else {
            continue;
        };
        let start_utc: DateTime<Utc> = start_dt.with_timezone(&Utc);
        let fallback_secs = i64::from(s.actual_secs.max(60));
        let end_utc: DateTime<Utc> = s
            .ended_at
            .as_deref()
            .and_then(|e| DateTime::parse_from_rfc3339(e).ok())
            .map(|dt| dt.with_timezone(&Utc))
            .filter(|&e| e > start_utc)
            .unwrap_or_else(|| start_utc + Duration::seconds(fallback_secs));

        let summary = build_summary(s);
        let description = build_description(s);

        lines.push("BEGIN:VEVENT".to_string());
        lines.push(format!("UID:{}@tomatui", s.id));
        lines.push(format!("DTSTAMP:{}", format_ics_utc(end_utc)));
        lines.push(format!("DTSTART:{}", format_ics_utc(start_utc)));
        lines.push(format!("DTEND:{}", format_ics_utc(end_utc)));
        lines.push(format!("SUMMARY:{}", escape_ics_text(&summary)));
        lines.push(format!("DESCRIPTION:{}", escape_ics_text(&description)));

        let mut cats: Vec<String> = Vec::new();
        if let Some(ref sp) = s.space {
            if !sp.trim().is_empty() {
                cats.push(escape_ics_text(sp.trim()));
            }
        }
        if let Some(ref proj) = s.project_name {
            if !proj.trim().is_empty() {
                cats.push(escape_ics_text(proj.trim()));
            }
        }
        if !cats.is_empty() {
            lines.push(format!("CATEGORIES:{}", cats.join(",")));
        }

        lines.push("STATUS:CONFIRMED".to_string());
        lines.push("TRANSP:OPAQUE".to_string());
        lines.push("END:VEVENT".to_string());
    }

    lines.push("END:VCALENDAR".to_string());

    let mut out = String::with_capacity(lines.len() * 48);
    for line in lines {
        fold_ics_line(&line, &mut out);
        out.push_str("\r\n");
    }
    out
}

/// Deterministic quoted ETag (FNV-1a 64-bit) so calendar apps receive `304 Not Modified`
/// whenever the underlying sessions have not changed.
pub fn etag_for(body: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in body.as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("\"{:016x}\"", hash)
}

fn format_ics_utc(dt: DateTime<Utc>) -> String {
    dt.format("%Y%m%dT%H%M%SZ").to_string()
}

fn build_summary(s: &SessionRecord) -> String {
    match (
        s.space.as_deref().filter(|v| !v.trim().is_empty()),
        s.project_name.as_deref().filter(|v| !v.trim().is_empty()),
        s.activity_name.as_deref().filter(|v| !v.trim().is_empty()),
    ) {
        (Some(sp), Some(p), Some(a)) => format!("{} · {} — {}", sp, p, a),
        (Some(sp), Some(p), None) => format!("{} · {}", sp, p),
        (None, Some(p), Some(a)) => format!("{} — {}", p, a),
        (None, Some(p), None) => p.to_string(),
        _ => "Focus Session".to_string(),
    }
}

fn build_description(s: &SessionRecord) -> String {
    let mut desc = format!(
        "Duration: {}m (planned {}m) | Status: {}",
        s.actual_mins(),
        s.planned_mins,
        s.status.as_str()
    );
    if !s.notes.trim().is_empty() {
        desc.push_str("\nNotes: ");
        desc.push_str(s.notes.trim());
    }
    desc
}

/// Escapes RFC 5545 TEXT values (`\`, `,`, `;`, newlines).
pub fn escape_ics_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for ch in input.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            ',' => out.push_str("\\,"),
            ';' => out.push_str("\\;"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            _ => out.push(ch),
        }
    }
    out
}

/// Folds a single content line to <= 75 UTF-8 octets per RFC 5545 §3.1 using `\r\n `.
fn fold_ics_line(line: &str, out: &mut String) {
    const MAX_OCTETS: usize = 75;
    if line.len() <= MAX_OCTETS {
        out.push_str(line);
        return;
    }
    let mut current_bytes = 0usize;
    let mut limit = MAX_OCTETS;
    for ch in line.chars() {
        let ch_len = ch.len_utf8();
        if current_bytes + ch_len > limit && current_bytes > 0 {
            out.push_str("\r\n ");
            current_bytes = 0;
            limit = MAX_OCTETS - 1; // Leading space counts toward 75-octet limit
        }
        out.push(ch);
        current_bytes += ch_len;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{ActivityId, ProjectId, SessionId};

    #[test]
    fn test_render_ics_emits_valid_vevent_and_skips_breaks() {
        let work = SessionRecord {
            id: SessionId::from("abc12345-0000-0000-0000-000000000001"),
            project_id: Some(ProjectId::from("p1")),
            project_name: Some("backend-api".to_string()),
            space: Some("Work".to_string()),
            activity_id: Some(ActivityId::from("a1")),
            activity_name: Some("API schema, v2; review".to_string()),
            phase: PomodoroPhase::Work,
            status: SessionStatus::Completed,
            planned_mins: 25,
            actual_secs: 1500,
            started_at: "2026-11-30T14:00:00Z".to_string(),
            ended_at: Some("2026-11-30T14:25:00Z".to_string()),
            notes: "Line 1\nLine 2".to_string(),
            source: "tui".to_string(),
            tz_offset_mins: Some(-300),
            batch_id: None,
            batch_index: Some(1),
            batch_total: Some(1),
            pause_count: 0,
            paused_secs: 0,
            adjusted_secs: 0,
            context_switches: 0,
        };
        let rest = SessionRecord {
            id: SessionId::from("abc12345-0000-0000-0000-000000000002"),
            phase: PomodoroPhase::ShortBreak,
            ..work.clone()
        };

        let ics = render_ics(&[work, rest], "tomatui");
        let unfolded = ics.replace("\r\n ", "");
        assert!(ics.contains("BEGIN:VCALENDAR\r\n"));
        assert_eq!(ics.matches("BEGIN:VEVENT").count(), 1);
        assert!(unfolded.contains("UID:abc12345-0000-0000-0000-000000000001@tomatui\r\n"));
        assert!(unfolded.contains("DTSTART:20261130T140000Z\r\n"));
        assert!(unfolded.contains("DTEND:20261130T142500Z\r\n"));
        assert!(unfolded.contains("API schema\\, v2\\; review"));
        assert!(unfolded.contains("Line 1\\nLine 2"));
        assert!(unfolded.contains("CATEGORIES:Work,backend-api\r\n"));
        // Every folded line must be <= 75 UTF-8 bytes
        for line in ics.split("\r\n") {
            assert!(
                line.len() <= 75,
                "ICS line exceeded 75 octets ({} bytes): {}",
                line.len(),
                line
            );
        }
        // ETag is deterministic
        assert_eq!(etag_for(&ics), etag_for(&ics));
    }
}
