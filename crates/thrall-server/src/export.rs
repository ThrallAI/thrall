//! A chat as a readable document: its stored events turned into Markdown (what was said, the
//! steps Thrall took, plans and notices), with retried or rewound turns left out, the way the
//! chat looks on screen. Pure: the caller reads the events and says how to write a time.

use std::path::{Path, PathBuf};

use thrall_protocol::{Event, NoticeLevel, Role, StepStatus};

use crate::constants::{
    EXPORT_ATTACHED, EXPORT_DATE_FORMAT, EXPORT_ERROR, EXPORT_FILE_EXT, EXPORT_MADE,
    EXPORT_MAX_TRIES, EXPORT_NAME_MAX_CHARS, EXPORT_NOTICE, EXPORT_PERSON, EXPORT_PLAN,
    EXPORT_PLAN_APPROVED, EXPORT_PLAN_TURNED_DOWN, EXPORT_STEP_UNFINISHED, EXPORT_THRALL,
    EXPORT_TIME_FORMAT, EXPORT_UNTITLED,
};

/// One piece of the document, in the order it happened.
enum Block {
    Message {
        id: String,
        role: Role,
        at: i64,
        text: String,
        files: Vec<String>,
    },
    Step {
        id: String,
        title: String,
        helper: bool,
        status: Option<StepStatus>,
        summary: String,
    },
    Plan {
        id: String,
        markdown: String,
        approved: Option<bool>,
    },
    Note(String),
}

/// The chat `title` as Markdown, from its stored events (`(at, event)`, oldest first). `when`
/// writes a Unix-ms time for people; `now` is when the export was made.
pub fn markdown(
    title: &str,
    events: &[(i64, Event)],
    now: i64,
    when: impl Fn(i64) -> String,
) -> String {
    let blocks = blocks(events);
    let title = if title.trim().is_empty() {
        EXPORT_UNTITLED
    } else {
        title.trim()
    };
    let mut out = format!("# {title}\n\n_{EXPORT_MADE} {}._\n", when(now));
    let mut in_steps = false;
    for block in &blocks {
        let step = matches!(block, Block::Step { .. });
        if in_steps && !step {
            out.push('\n');
        }
        match block {
            Block::Message {
                role,
                at,
                text,
                files,
                ..
            } => {
                if text.trim().is_empty() && files.is_empty() {
                    continue;
                }
                let who = match role {
                    Role::User => EXPORT_PERSON,
                    Role::Assistant => EXPORT_THRALL,
                };
                out.push_str(&format!("\n---\n\n**{who}** · {}\n\n", when(*at)));
                if !text.trim().is_empty() {
                    out.push_str(text.trim_end());
                    out.push('\n');
                }
                if !files.is_empty() {
                    out.push_str(&format!("\n_{EXPORT_ATTACHED} {}_\n", files.join(", ")));
                }
            }
            Block::Step {
                title,
                helper,
                status,
                summary,
                ..
            } => {
                if !in_steps {
                    out.push('\n');
                }
                let indent = if *helper { "  " } else { "" };
                let mark = match status {
                    Some(StepStatus::Ok) => "✓",
                    Some(StepStatus::Warn) => "!",
                    Some(StepStatus::Error) => "✗",
                    Some(StepStatus::Denied) | Some(StepStatus::Cancelled) => "–",
                    None => "…",
                };
                let summary = match status {
                    None => EXPORT_STEP_UNFINISHED,
                    Some(_) => summary.trim(),
                };
                let line = one_line(title);
                if summary.is_empty() {
                    out.push_str(&format!("{indent}- {mark} {line}\n"));
                } else {
                    out.push_str(&format!("{indent}- {mark} {line}: {}\n", one_line(summary)));
                }
            }
            Block::Plan {
                markdown, approved, ..
            } => {
                out.push_str(&format!("\n> **{EXPORT_PLAN}**\n>\n"));
                for line in markdown.trim().lines() {
                    if line.is_empty() {
                        out.push_str(">\n");
                    } else {
                        out.push_str(&format!("> {line}\n"));
                    }
                }
                match approved {
                    Some(true) => out.push_str(&format!(">\n> _{EXPORT_PLAN_APPROVED}_\n")),
                    Some(false) => out.push_str(&format!(">\n> _{EXPORT_PLAN_TURNED_DOWN}_\n")),
                    None => {}
                }
            }
            Block::Note(text) => out.push_str(&format!("\n> {text}\n")),
        }
        in_steps = step;
    }
    out
}

/// The events as blocks, with taken-back turns removed.
fn blocks(events: &[(i64, Event)]) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    // Each turn, with where its blocks start (a retracted turn takes the later ones too).
    let mut turns: Vec<(String, usize)> = Vec::new();
    let find = |blocks: &[Block], want: &str| {
        blocks.iter().rposition(|b| match b {
            Block::Message { id, .. } | Block::Step { id, .. } | Block::Plan { id, .. } => {
                id == want
            }
            Block::Note(_) => false,
        })
    };
    for (at, event) in events {
        match event {
            Event::TurnStarted { turn, .. } => turns.push((turn.clone(), blocks.len())),
            Event::TurnRetracted { turn } => {
                if let Some(pos) = turns.iter().position(|(t, _)| t == turn) {
                    blocks.truncate(turns[pos].1);
                    turns.truncate(pos);
                }
            }
            Event::MessageStarted { message, role, .. } => blocks.push(Block::Message {
                id: message.clone(),
                role: *role,
                at: *at,
                text: String::new(),
                files: Vec::new(),
            }),
            Event::MessageCompleted {
                message,
                text: done,
                files: attached,
            } => {
                let names: Vec<String> = attached.iter().map(|f| f.name.clone()).collect();
                match find(&blocks, message) {
                    Some(i) => {
                        if let Block::Message { text, files, .. } = &mut blocks[i] {
                            *text = done.clone();
                            *files = names;
                        }
                    }
                    // No start stored (older chats): Thrall's, as the person's always start.
                    None => blocks.push(Block::Message {
                        id: message.clone(),
                        role: Role::Assistant,
                        at: *at,
                        text: done.clone(),
                        files: names,
                    }),
                }
            }
            Event::StepStarted {
                step,
                title,
                helper,
                ..
            } => {
                blocks.push(Block::Step {
                    id: step.clone(),
                    title: title.clone(),
                    helper: helper.is_some(),
                    status: None,
                    summary: String::new(),
                });
            }
            Event::StepCompleted {
                step,
                status: done,
                summary: said,
                ..
            } => {
                if let Some(Block::Step {
                    status, summary, ..
                }) = find(&blocks, step).map(|i| &mut blocks[i])
                {
                    *status = Some(*done);
                    *summary = said.clone();
                }
            }
            Event::PlanProposed { plan, markdown } => blocks.push(Block::Plan {
                id: plan.clone(),
                markdown: markdown.clone(),
                approved: None,
            }),
            Event::PlanResolved { plan, approved, .. } => {
                if let Some(Block::Plan { approved: a, .. }) =
                    find(&blocks, plan).map(|i| &mut blocks[i])
                {
                    *a = Some(*approved);
                }
            }
            Event::Notice {
                level: NoticeLevel::Warning,
                text,
            } => blocks.push(Block::Note(format!(
                "**{EXPORT_NOTICE}** {}",
                one_line(text)
            ))),
            Event::Error { message, .. } => blocks.push(Block::Note(format!(
                "**{EXPORT_ERROR}** {}",
                one_line(message)
            ))),
            _ => {}
        }
    }
    blocks
}

/// A Unix-ms time as people read it, in this computer's time zone (`17 Nov 2026, 11:40`).
pub fn local_time(ms: i64) -> String {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|t| t.format(EXPORT_TIME_FORMAT).to_string())
        .unwrap_or_default()
}

/// The file name for chat `title` exported at `now` (Unix ms): `<title> <date>.md`, with
/// anything a file name can't hold taken out.
pub fn file_name(title: &str, now: i64) -> String {
    use chrono::TimeZone;
    let cleaned: String = title
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                ' '
            } else {
                c
            }
        })
        .collect();
    let cleaned: String = one_line(&cleaned)
        .chars()
        .take(EXPORT_NAME_MAX_CHARS)
        .collect();
    let cleaned = cleaned.trim().trim_end_matches('.').trim();
    let title = if cleaned.is_empty() {
        EXPORT_UNTITLED
    } else {
        cleaned
    };
    let date = chrono::Local
        .timestamp_millis_opt(now)
        .single()
        .map(|t| t.format(EXPORT_DATE_FORMAT).to_string())
        .unwrap_or_default();
    format!("{title} {date}").trim().to_owned() + "." + EXPORT_FILE_EXT
}

/// Write `text` as `name` in `folder` (made if needed), as `<name> (2).md` and so on when the
/// name is taken: where it went, or why not.
pub fn save(folder: &Path, name: &str, text: &str) -> Result<PathBuf, String> {
    std::fs::create_dir_all(folder)
        .map_err(|e| format!("couldn't make the folder {}: {e}", folder.display()))?;
    let stem = name
        .strip_suffix(&format!(".{EXPORT_FILE_EXT}"))
        .unwrap_or(name);
    for n in 1..=EXPORT_MAX_TRIES {
        let candidate = if n == 1 {
            format!("{stem}.{EXPORT_FILE_EXT}")
        } else {
            format!("{stem} ({n}).{EXPORT_FILE_EXT}")
        };
        let path = folder.join(candidate);
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path);
        match file {
            Ok(mut f) => {
                use std::io::Write;
                f.write_all(text.as_bytes())
                    .map_err(|e| format!("couldn't write {}: {e}", path.display()))?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("couldn't write {}: {e}", path.display())),
        }
    }
    Err(format!(
        "{} already has {EXPORT_MAX_TRIES} exports of this chat today",
        folder.display()
    ))
}

/// Text on one line (step titles and summaries are list items).
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use thrall_protocol::{ErrorCode, FileRef};

    fn when(ms: i64) -> String {
        format!("t{ms}")
    }

    fn started(turn: &str) -> (i64, Event) {
        (
            0,
            Event::TurnStarted {
                turn: turn.into(),
                scheduled: false,
            },
        )
    }

    fn message(at: i64, id: &str, role: Role, text: &str) -> Vec<(i64, Event)> {
        vec![
            (
                at,
                Event::MessageStarted {
                    turn: "t".into(),
                    message: id.into(),
                    role,
                },
            ),
            (
                at,
                Event::MessageCompleted {
                    message: id.into(),
                    text: text.into(),
                    files: Vec::new(),
                },
            ),
        ]
    }

    fn step(id: &str, title: &str, status: StepStatus, summary: &str) -> Vec<(i64, Event)> {
        vec![
            (
                0,
                Event::StepStarted {
                    turn: "t".into(),
                    step: id.into(),
                    tool: "shell".into(),
                    title: title.into(),
                    helper: None,
                },
            ),
            (
                0,
                Event::StepCompleted {
                    step: id.into(),
                    status,
                    summary: summary.into(),
                    diff: None,
                    files: Vec::new(),
                    saved: Vec::new(),
                },
            ),
        ]
    }

    #[test]
    fn a_chat_reads_as_a_document() {
        let mut events = vec![started("t1")];
        events.extend(message(1, "m1", Role::User, "What's the date?"));
        events.extend(step(
            "s1",
            "Running Get-Date",
            StepStatus::Ok,
            "16 November",
        ));
        events.extend(step(
            "s2",
            "Reading\nnotes.md",
            StepStatus::Error,
            "not there",
        ));
        events.extend(message(2, "m2", Role::Assistant, "It's the 16th."));
        let text = markdown("Dates", &events, 9, when);
        assert!(text.starts_with("# Dates\n\n_Exported from Thrall t9._\n"));
        assert!(text.contains("**You** · t1\n\nWhat's the date?\n"));
        assert!(
            text.contains(
                "\n- ✓ Running Get-Date: 16 November\n- ✗ Reading notes.md: not there\n\n"
            )
        );
        assert!(text.contains("**Thrall** · t2\n\nIt's the 16th.\n"));
    }

    #[test]
    fn taken_back_turns_are_left_out() {
        let mut events = vec![started("t1")];
        events.extend(message(1, "m1", Role::User, "first"));
        events.push(started("t2"));
        events.extend(message(2, "m2", Role::User, "typo"));
        events.extend(message(3, "m3", Role::Assistant, "answer to the typo"));
        events.push((4, Event::TurnRetracted { turn: "t2".into() }));
        events.push(started("t3"));
        events.extend(message(5, "m4", Role::User, "fixed"));
        let text = markdown("x", &events, 0, when);
        assert!(text.contains("first"));
        assert!(text.contains("fixed"));
        assert!(!text.contains("typo"));
    }

    #[test]
    fn plans_attachments_warnings_and_unfinished_steps_show() {
        let mut events = vec![started("t1")];
        events.push((
            1,
            Event::MessageStarted {
                turn: "t1".into(),
                message: "m1".into(),
                role: Role::User,
            },
        ));
        events.push((
            1,
            Event::MessageCompleted {
                message: "m1".into(),
                text: "look".into(),
                files: vec![FileRef {
                    file: "f".into(),
                    name: "photo.png".into(),
                    kind: "image".into(),
                    size: 1,
                }],
            },
        ));
        events.push((
            2,
            Event::PlanProposed {
                plan: "p1".into(),
                markdown: "1. Do it\n\n2. Check it".into(),
            },
        ));
        events.push((
            3,
            Event::PlanResolved {
                plan: "p1".into(),
                approved: true,
                answered_by: "web".into(),
            },
        ));
        events.push((
            4,
            Event::StepStarted {
                turn: "t1".into(),
                step: "s1".into(),
                tool: "shell".into(),
                title: "Running pip install".into(),
                helper: None,
            },
        ));
        events.push((
            5,
            Event::Error {
                code: ErrorCode::Internal,
                message: "Stopped".into(),
                retry: false,
            },
        ));
        let text = markdown("", &events, 0, when);
        assert!(text.starts_with("# Untitled chat\n"));
        assert!(text.contains("_Attached: photo.png_"));
        assert!(text.contains("> **Plan**\n>\n> 1. Do it\n>\n> 2. Check it\n>\n> _Approved._\n"));
        assert!(text.contains("- … Running pip install: didn't finish\n"));
        assert!(text.contains("> **Error:** Stopped\n"));
    }

    #[test]
    fn file_names_are_safe_and_dated() {
        let name = file_name("Fix: the <backup> script?", 0);
        assert!(name.starts_with("Fix the backup script "));
        assert!(name.ends_with(".md"));
        assert!(!name.contains(':') && !name.contains('<') && !name.contains('?'));
        assert!(file_name("  ", 0).starts_with("Untitled chat "));
        let long = "x".repeat(200);
        assert!(file_name(&long, 0).chars().count() < 100);
    }

    #[test]
    fn saving_twice_keeps_both() {
        let dir = std::env::temp_dir().join(format!("thrall-export-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let first = save(&dir, "Chat 2026-11-17.md", "one").unwrap();
        let second = save(&dir, "Chat 2026-11-17.md", "two").unwrap();
        assert_eq!(first.file_name().unwrap(), "Chat 2026-11-17.md");
        assert_eq!(second.file_name().unwrap(), "Chat 2026-11-17 (2).md");
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "one");
        assert_eq!(std::fs::read_to_string(&second).unwrap(), "two");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_replies_are_skipped() {
        let mut events = vec![started("t1")];
        events.extend(message(1, "m1", Role::Assistant, "  "));
        let text = markdown("x", &events, 0, when);
        assert!(!text.contains("**Thrall**"));
    }
}
