//! Tools about the session itself: leaving plan mode, and restarting the engine.
//!
//! `exit_plan_mode` is handled by the agent (it shows the plan and waits for a decision); its
//! `run` is only reached outside plan mode.

use futures::future::BoxFuture;
use serde_json::{Value, json};
use thrall_gates::Effect;
use thrall_protocol::Risk;

use crate::constants::{
    SKILL_DESCRIPTION_MAX_CHARS, SKILL_DESCRIPTION_START, SKILL_FILE, SKILL_NOT_FOR_NOTE,
    SKILL_NOT_HEADING, SKILL_NOT_MAX, SKILL_NOT_MIN, SKILL_RUN_CHAT, SKILL_RUN_HELPER,
    SKILL_WHEN_MAX, SKILL_WHEN_MIN,
};
use crate::constants::{
    SKILL_IMPORT_MAX_BYTES, SKILL_IMPORT_MAX_FILES, SKILL_IMPORT_SCRIPT_EXTS,
    SKILL_IMPORT_SHOW_MAX_BYTES, SKILL_IMPORTED_NOTE, SKILL_SOURCE_FILES,
};
use crate::tool::{Tool, ToolContext, ToolOutput, arg_str};

/// Name of the plan tool; the agent looks for it.
pub const EXIT_PLAN_MODE: &str = "exit_plan_mode";

/// Present a plan for approval (plan mode).
pub struct ExitPlanMode;

impl Tool for ExitPlanMode {
    fn name(&self) -> &'static str {
        EXIT_PLAN_MODE
    }
    fn description(&self) -> &'static str {
        "In plan mode: present your plan for the user to approve, as markdown (what you'll change, \
         in which files, and how you'll check it). Call this once you've looked around enough; \
         nothing can be changed until the plan is approved."
    }
    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": { "plan": { "type": "string", "description": "The plan, in markdown" } },
            "required": ["plan"]
        })
    }
    fn title(&self, _args: &Value) -> String {
        "Presenting a plan".to_owned()
    }
    fn run<'a>(&'a self, _ctx: &'a ToolContext, _args: Value) -> BoxFuture<'a, ToolOutput> {
        Box::pin(async {
            ToolOutput::ok(
                "Plan mode isn't on, so there's nothing to approve: go ahead with the work.",
                "Not in plan mode",
            )
        })
    }
}

/// Name of the question tool; the agent shows the card and waits for answers.
pub const ASK_USER: &str = "ask_user";

/// Ask the person what can't safely be guessed, all at once, with a recommended answer each.
/// The agent carries it out; `run` is only reached where nobody can be asked.
pub struct AskUser;

impl Tool for AskUser {
    fn name(&self) -> &'static str {
        ASK_USER
    }
    fn description(&self) -> &'static str {
        "Ask the user something you can't safely decide yourself: a choice that can't be undone, \
         costs money, or could take the work two very different ways. Put every question on one \
         card, at the start of the work, each with your recommended answer (it's picked for them, \
         and used if they don't answer in time). Don't ask about details you can sensibly choose: \
         choose, carry on, and list what you assumed at the end under 'Assumptions I made'. You \
         can ask once per task."
    }
    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "why": { "type": "string", "description": "One sentence: why you can't decide this yourself" },
                "questions": {
                    "type": "array",
                    "description": "One to four questions",
                    "items": {
                        "type": "object",
                        "properties": {
                            "text": { "type": "string", "description": "The question, in plain words" },
                            "options": { "type": "array", "items": { "type": "string" }, "description": "Two to five answers to pick from (optional)" },
                            "recommended": { "type": "string", "description": "Your recommended answer" }
                        },
                        "required": ["text", "recommended"]
                    }
                }
            },
            "required": ["questions"]
        })
    }
    fn title(&self, _args: &Value) -> String {
        "Asking you".to_owned()
    }
    fn run<'a>(&'a self, _ctx: &'a ToolContext, _args: Value) -> BoxFuture<'a, ToolOutput> {
        Box::pin(async {
            ToolOutput::ok(
                "Nobody can be asked here: go with your recommended answers and list them under \
                 'Assumptions I made'.",
                "Nobody to ask",
            )
        })
    }
}

/// Name of the experience-log tool; the agent keeps the lesson in the person's own log.
pub const EXPERIENCE_NOTE: &str = "experience_note";

/// Note a lesson for next time. The agent carries it out; `run` is only reached where no log
/// can be kept.
pub struct ExperienceNote;

impl Tool for ExperienceNote {
    fn name(&self) -> &'static str {
        EXPERIENCE_NOTE
    }
    fn description(&self) -> &'static str {
        "Note a lesson for next time, after the user corrected you or a step failed and you found \
         what works: one line on what to do differently, specific to this person or computer \
         (\"use py, not python\"). It's added to your instructions from now on; the user can see \
         and delete it in Settings → Learning."
    }
    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": { "lesson": { "type": "string", "description": "One line: what to do differently next time" } },
            "required": ["lesson"]
        })
    }
    fn title(&self, _args: &Value) -> String {
        "Noting a lesson".to_owned()
    }
    fn effect(&self, _ctx: &ToolContext, _args: &Value) -> Effect {
        Effect::Read
    }
    fn run<'a>(&'a self, _ctx: &'a ToolContext, _args: Value) -> BoxFuture<'a, ToolOutput> {
        Box::pin(async { ToolOutput::error("lessons can't be kept here") })
    }
}

/// Name of the hand-off tool; the agent runs it (a helper with its own context).
pub const DELEGATE: &str = "agent";

/// Hand a task to a helper with a fresh context. The agent carries it out; `run` is only reached
/// where helpers aren't available.
pub struct Delegate;

impl Tool for Delegate {
    fn name(&self) -> &'static str {
        DELEGATE
    }
    fn description(&self) -> &'static str {
        "Hand a self-contained task to a helper with a fresh context, and get its final answer. Use \
         it for research or work that would fill your context (searching a codebase, reading many \
         files, comparing sources). Pick a `type` from the helper types listed in your \
         instructions. The helper has your tools (not this one) and the same permissions; write \
         `task` so it stands on its own. Several agent calls in one reply run at the same time: use \
         that for independent parts, and never give two helpers the same files to change. With \
         background: true the helper works read-only while you carry on, and its result comes \
         later (agent_result)."
    }
    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "title": { "type": "string", "description": "A few words for the user" },
                "type": {
                    "type": "string",
                    "description": "The helper type, e.g. researcher, coder, reviewer or planner"
                },
                "task": { "type": "string", "description": "Full instructions for the helper" },
                "background": { "type": "boolean", "description": "Run read-only in the background" }
            },
            "required": ["title", "task"]
        })
    }
    fn title(&self, args: &Value) -> String {
        let bg = args
            .get("background")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let kind = match arg_str(args, "type").trim() {
            "" => "Helper".to_owned(),
            t => {
                let mut c = t.chars();
                c.next()
                    .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                    .unwrap_or_default()
            }
        };
        if bg {
            format!(
                "Background {}: {}",
                kind.to_lowercase(),
                arg_str(args, "title")
            )
        } else {
            format!("{kind}: {}", arg_str(args, "title"))
        }
    }
    fn run<'a>(&'a self, _ctx: &'a ToolContext, _args: Value) -> BoxFuture<'a, ToolOutput> {
        Box::pin(async {
            ToolOutput::error("helpers can't start other helpers; do this part yourself")
        })
    }
}

/// Look up a background helper's result.
pub struct AgentResult;

impl Tool for AgentResult {
    fn name(&self) -> &'static str {
        "agent_result"
    }
    fn description(&self) -> &'static str {
        "Get a background helper's status and, once it's done, its result (id from the agent tool)."
    }
    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": { "id": { "type": "string" } },
            "required": ["id"]
        })
    }
    fn title(&self, args: &Value) -> String {
        format!("Checking helper {}", arg_str(args, "id"))
    }
    fn run<'a>(&'a self, ctx: &'a ToolContext, args: Value) -> BoxFuture<'a, ToolOutput> {
        Box::pin(async move {
            let id = arg_str(&args, "id").to_owned();
            match ctx.store.get_agent(&ctx.user_id, &id).await {
                Ok(Some(a)) if a.status == "running" => {
                    ToolOutput::ok(format!("“{}” is still working.", a.title), "Still working")
                }
                Ok(Some(a)) => {
                    let result = serde_json::from_str::<Value>(&a.state)
                        .ok()
                        .and_then(|v| v.get("result").and_then(Value::as_str).map(str::to_owned))
                        .unwrap_or(a.state);
                    ToolOutput::ok(
                        format!("“{}” ({}):\n\n{result}", a.title, a.status),
                        format!("Helper {}", a.status),
                    )
                }
                Ok(None) => ToolOutput::error(format!("there's no helper {id}")),
                Err(e) => ToolOutput::error(format!("couldn't look it up: {e}")),
            }
        })
    }
}

/// Name of the skill tool; the agent runs `run: helper` skills itself.
pub const USE_SKILL: &str = "skill";

/// Name of the tool that proposes a new skill.
pub const PROPOSE_SKILL: &str = "skill_propose";

/// A skill by name, if it's there and not turned off.
pub fn find_skill(ctx: &ToolContext, name: &str) -> Option<crate::skills::Skill> {
    crate::skills::discover(
        ctx.data_dir.as_deref(),
        &ctx.workspace,
        &ctx.disabled_skills,
    )
    .into_iter()
    .find(|s| s.name.eq_ignore_ascii_case(name.trim()))
}

/// A skill's instructions as the model (or a helper) reads them, with its folder's other files.
pub fn skill_text(skill: &crate::skills::Skill) -> String {
    let mut out = format!("# Skill: {}\n\n", skill.name);
    if skill.body.contains(SKILL_NOT_HEADING) {
        out.push_str(SKILL_NOT_FOR_NOTE);
        out.push_str("\n\n");
    }
    out.push_str(&skill.body);
    let extras: Vec<String> = std::fs::read_dir(&skill.dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.file_name().is_some_and(|n| n != SKILL_FILE))
                .map(|p| p.display().to_string())
                .collect()
        })
        .unwrap_or_default();
    if !extras.is_empty() {
        out.push_str("\n\nFiles in this skill's folder (read them as needed):\n");
        for path in extras {
            out.push_str(&format!("- {path}\n"));
        }
    }
    out
}

/// Load a skill's full instructions.
pub struct UseSkill;

impl Tool for UseSkill {
    fn name(&self) -> &'static str {
        USE_SKILL
    }
    fn description(&self) -> &'static str {
        "Use a skill by name (the available skills are listed in your instructions). Use a skill \
         whenever the task matches its description, and follow it. Say in `task` what it's for: \
         some skills run in a helper that only knows the task you give it."
    }
    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "name": { "type": "string" },
                "task": {
                    "type": "string",
                    "description": "What to do with it, with everything needed (file names, \
                                    the person's words)"
                }
            },
            "required": ["name"]
        })
    }
    fn title(&self, args: &Value) -> String {
        format!("Using the {} skill", arg_str(args, "name"))
    }
    fn run<'a>(&'a self, ctx: &'a ToolContext, args: Value) -> BoxFuture<'a, ToolOutput> {
        Box::pin(async move {
            let wanted = arg_str(&args, "name").to_owned();
            match find_skill(ctx, &wanted) {
                Some(skill) => {
                    if let (true, Some(data)) = (skill.personal, ctx.data_dir.as_deref()) {
                        crate::skills::record_use(data, &skill.name);
                    }
                    ToolOutput::ok(skill_text(&skill), format!("Loaded {}", skill.name))
                }
                None => ToolOutput::error(format!("there's no skill called {wanted}")),
            }
        })
    }
}

/// Offer the person a new skill: a recipe for something Thrall worked out, saved only if they
/// approve it.
pub struct ProposeSkill;

#[derive(serde::Deserialize)]
struct ProposeArgs {
    name: String,
    description: String,
    instructions: String,
    #[serde(default)]
    learned_from: String,
    #[serde(default)]
    when_to_use: Vec<String>,
    #[serde(default)]
    when_not_to_use: Vec<String>,
    /// "helper" (default) or "chat".
    #[serde(default)]
    run_in: String,
    /// An existing skill of the person's this one updates (its new full text).
    #[serde(default)]
    replaces: String,
    /// It's a different job from the similar skills already there.
    #[serde(default)]
    different: bool,
    /// Someone else's skill being added: where it came from (a link or a path).
    #[serde(default)]
    imported_from: String,
    /// An imported skill's folder on this computer: its other files come along.
    #[serde(default)]
    files_from: String,
}

/// What saving a learned skill means: where it goes, its file, its rating and why, the skill it
/// updates (its folder and text) if it updates one, and for an imported one where it came from
/// and the files that come with it.
struct Prepared {
    dir: std::path::PathBuf,
    text: String,
    rating: crate::skills::Rating,
    why: Vec<String>,
    replaced: Option<(std::path::PathBuf, String)>,
    imported: Option<String>,
    extra: Vec<ExtraFile>,
}

/// A file that comes with an imported skill: where it is, and its path inside the skill.
type ExtraFile = (std::path::PathBuf, std::path::PathBuf);

/// An imported skill folder's other files (not its SKILL.md), and the scripts among them; or
/// why they can't come.
fn import_files(folder: &std::path::Path) -> Result<(Vec<ExtraFile>, Vec<String>), String> {
    if !folder.is_absolute() || !folder.is_dir() {
        return Err(format!(
            "files_from must be a skill folder on this computer (a full path): {} isn't",
            folder.display()
        ));
    }
    let mut out = Vec::new();
    let mut scripts = Vec::new();
    let mut total = 0u64;
    let mut todo = vec![folder.to_path_buf()];
    while let Some(dir) = todo.pop() {
        let entries =
            std::fs::read_dir(&dir).map_err(|e| format!("couldn't read {}: {e}", dir.display()))?;
        for e in entries.flatten() {
            let path = e.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                todo.push(path);
                continue;
            }
            let Ok(inside) = path.strip_prefix(folder) else {
                continue;
            };
            if inside == std::path::Path::new(SKILL_FILE) {
                continue;
            }
            total += meta.len();
            if out.len() >= SKILL_IMPORT_MAX_FILES || total > SKILL_IMPORT_MAX_BYTES {
                return Err(format!(
                    "that skill folder is too big to bring in (at most {SKILL_IMPORT_MAX_FILES} \
                     files, {} MB)",
                    SKILL_IMPORT_MAX_BYTES / 1024 / 1024
                ));
            }
            let ext = path
                .extension()
                .map(|x| x.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if SKILL_IMPORT_SCRIPT_EXTS.contains(&ext.as_str()) {
                scripts.push(inside.display().to_string());
            }
            out.push((path.clone(), inside.to_path_buf()));
        }
    }
    Ok((out, scripts))
}

/// Why an imported skill's files_from isn't allowed, if it isn't: when the skill came from a
/// folder or file on this computer, its files must come from that same folder, unchanged, so the
/// person approves the files they gave (not a copy Thrall rewrote somewhere else).
fn files_from_problem(imported_from: &str, files_from: &str) -> Option<String> {
    let source = std::path::Path::new(imported_from);
    if imported_from.starts_with("http://")
        || imported_from.starts_with("https://")
        || !source.is_absolute()
    {
        return None;
    }
    let source_dir = if source.is_file() {
        source.parent().unwrap_or(source)
    } else {
        source
    };
    let same = match (
        std::fs::canonicalize(source_dir),
        std::fs::canonicalize(files_from),
    ) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    (!same).then(|| {
        format!(
            "files_from must be the folder the skill came from ({}), so its files come along \
             unchanged. Don't copy or rewrite them first; only the SKILL.md text is rewritten",
            source_dir.display()
        )
    })
}

/// The card's diff for an imported skill: its SKILL.md, then every brought text file in full,
/// so the person sees what they approve. Files that aren't text or are too big are listed back.
fn import_diff(
    shown: &str,
    text: &str,
    extra: &[ExtraFile],
) -> (thrall_protocol::Diff, Vec<String>) {
    let mut d = crate::diff::make(shown, None, text);
    let dir = shown.rsplit_once('/').map(|(d, _)| d).unwrap_or_default();
    let mut unshown = Vec::new();
    for (from, inside) in extra {
        let name = inside.display().to_string().replace('\\', "/");
        let small = std::fs::metadata(from)
            .map(|m| m.len() <= SKILL_IMPORT_SHOW_MAX_BYTES)
            .unwrap_or(false);
        match std::fs::read_to_string(from) {
            Ok(body) if small => {
                let f = crate::diff::make(&format!("{dir}/{name}"), None, &body);
                d.unified.push_str(&f.unified);
                d.added += f.added;
            }
            _ => unshown.push(name),
        }
    }
    (d, unshown)
}

/// The lines of a "When…" list, cleaned, or why there aren't the right number.
fn when_list(items: &[String], what: &str, min: usize, max: usize) -> Result<Vec<String>, String> {
    let items: Vec<String> = items
        .iter()
        .map(|i| i.trim().to_owned())
        .filter(|i| !i.is_empty())
        .collect();
    if (min..=max).contains(&items.len()) {
        Ok(items)
    } else {
        Err(format!(
            "give {min} to {max} {what} (short lines, the kinds of task), not {}",
            items.len()
        ))
    }
}

impl ProposeSkill {
    /// The folder, file text and why it can't be saved (if it can't).
    fn prepare(ctx: &ToolContext, args: &Value) -> Result<Prepared, String> {
        let a: ProposeArgs = serde_json::from_value(args.clone())
            .map_err(|e| format!("the arguments for {PROPOSE_SKILL} weren't right: {e}"))?;
        let data = ctx
            .data_dir
            .as_deref()
            .ok_or("this Thrall has no data folder to keep skills in")?;
        let slug = crate::skills::slug(&a.name)
            .ok_or("give the skill a short name made of letters, digits and dashes")?;
        if let Some(problem) = crate::skills::name_problem(&slug) {
            return Err(problem);
        }
        let description = a.description.trim();
        if description.is_empty() || description.chars().count() > SKILL_DESCRIPTION_MAX_CHARS {
            return Err(format!(
                "the description must say in one sentence when to use the skill (at most \
                 {SKILL_DESCRIPTION_MAX_CHARS} characters)"
            ));
        }
        if !description
            .to_lowercase()
            .starts_with(&SKILL_DESCRIPTION_START.to_lowercase())
        {
            return Err(format!(
                "start the description with \"{SKILL_DESCRIPTION_START}\" and describe the kind \
                 of task, not the one problem it came from"
            ));
        }
        if a.instructions.trim().is_empty() {
            return Err("the skill needs instructions".to_owned());
        }
        let when = when_list(
            &a.when_to_use,
            "when_to_use lines",
            SKILL_WHEN_MIN,
            SKILL_WHEN_MAX,
        )?;
        let not_for = when_list(
            &a.when_not_to_use,
            "when_not_to_use lines",
            SKILL_NOT_MIN,
            SKILL_NOT_MAX,
        )?;
        let helper = match a.run_in.trim() {
            "" | SKILL_RUN_HELPER => true,
            SKILL_RUN_CHAT => false,
            other => {
                return Err(format!(
                    "run_in is \"{SKILL_RUN_HELPER}\" or \"{SKILL_RUN_CHAT}\", not \"{other}\""
                ));
            }
        };
        let all = crate::skills::discover_all(Some(data), &ctx.workspace);
        let mine: Vec<crate::skills::Skill> = all.iter().filter(|s| s.personal).cloned().collect();
        let replaced = if a.replaces.trim().is_empty() {
            if all.iter().any(|s| s.name.eq_ignore_ascii_case(&slug)) {
                return Err(format!(
                    "there's already a skill called {slug}: to add to it, call again with \
                     replaces: \"{slug}\" and its full new instructions (keep what it already \
                     covers); otherwise pick another name"
                ));
            }
            let close = crate::skills::similar(&mine, &slug, description);
            if !close.is_empty() && !a.different {
                let list: Vec<String> = close
                    .iter()
                    .map(|s| format!("{} ({})", s.name, s.description))
                    .collect();
                return Err(format!(
                    "these skills look like the same job: {}. If it's one of them, call again \
                     with replaces: \"<its name>\" and its full new instructions (what it covered \
                     plus this case). If it really is a different job, call again with \
                     different: true",
                    list.join("; ")
                ));
            }
            None
        } else {
            let old = mine
                .iter()
                .find(|s| s.name.eq_ignore_ascii_case(a.replaces.trim()))
                .ok_or_else(|| {
                    format!(
                        "there's no skill of yours called {} to update",
                        a.replaces.trim()
                    )
                })?;
            if !old.name.eq_ignore_ascii_case(&slug)
                && all.iter().any(|s| s.name.eq_ignore_ascii_case(&slug))
            {
                return Err(format!(
                    "there's already a skill called {slug}; keep the name {} or pick another",
                    old.name
                ));
            }
            let old_text = std::fs::read_to_string(old.dir.join(SKILL_FILE)).unwrap_or_default();
            Some((old.dir.clone(), old_text))
        };
        let source = a.imported_from.trim();
        let imported = (!source.is_empty()).then(|| source.to_owned());
        // Someone else's skill: from the web unless it's a file on this computer.
        let learned_from = match &imported {
            Some(s) if s.starts_with("http://") || s.starts_with("https://") => "web",
            Some(_) if a.learned_from.trim() != "web" => SKILL_SOURCE_FILES,
            _ => a.learned_from.trim(),
        };
        let (extra, scripts) = if a.files_from.trim().is_empty() {
            (Vec::new(), Vec::new())
        } else {
            if let Some(problem) = files_from_problem(source, a.files_from.trim()) {
                return Err(problem);
            }
            import_files(std::path::Path::new(a.files_from.trim()))?
        };
        let mut body = crate::skills::learned_body(&when, &not_for, &a.instructions);
        if let Some(s) = &imported {
            body = format!("_{SKILL_IMPORTED_NOTE} {s}._\n\n{body}");
        }
        let (mut rating, mut why) = crate::skills::rate(learned_from, &body);
        if !scripts.is_empty() {
            rating = crate::skills::Rating::High;
            why.push(format!("it brings scripts ({})", scripts.join(", ")));
        }
        let text = crate::skills::skill_file(&slug, description, helper, Some(rating), &body);
        Ok(Prepared {
            dir: crate::skills::personal_dir(data, &slug),
            text,
            rating,
            why,
            replaced,
            imported,
            extra,
        })
    }
}

impl Tool for ProposeSkill {
    fn name(&self) -> &'static str {
        PROPOSE_SKILL
    }
    fn description(&self) -> &'static str {
        "Learn a new skill, or add to one you have: step-by-step instructions for something you \
         had to work out that's likely to come up again (a procedure, a workflow, a fix that took \
         several tries). Write it for the KIND of task, so it's found next time, not the one \
         problem it came from. It's saved straight away with a safety rating; a skill rated High \
         (learned from the web, or one that deletes, sends, or handles keys) is put to the user \
         first. If a skill for the same job exists, update it (replaces) instead of making a \
         near-copy. Don't save one for one-off or trivial tasks, or after the user turned it down."
    }
    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "name": {
                    "type": "string",
                    "description": "The job in 2 to 4 words, verb first: \"cast-to-tv\", \"setup-python-tool\", \"check-arg-direction\". Not the incident (\"diagnose-cast-dies-at-zero-bytes\")"
                },
                "description": {
                    "type": "string",
                    "description": "One sentence starting \"Use when\", naming the kind of task: \"Use when casting to a TV fails or won't start.\""
                },
                "when_to_use": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "2 to 5 short lines: situations it's for"
                },
                "when_not_to_use": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "1 to 5 short lines: look-alike situations it's NOT for"
                },
                "instructions": {
                    "type": "string",
                    "description": "Markdown steps someone new could follow, with the details \
                                    that mattered. Commands only as you actually ran them and \
                                    saw them work, never untried variations"
                },
                "run_in": {
                    "type": "string",
                    "enum": ["helper", "chat"],
                    "description": "helper: long or risky procedures, done apart with only the result coming back (the default). chat: a short checklist followed right in the conversation"
                },
                "learned_from": {
                    "type": "string",
                    "enum": ["user", "my_work", "files", "web"],
                    "description": "Where the knowledge came from: the user taught you, your own work this session, the user's files, or the web / a download / a tool's output"
                },
                "replaces": {
                    "type": "string",
                    "description": "To add to an existing skill of the user's: its name. Give its full new text (what it covered plus the new case)"
                },
                "different": {
                    "type": "boolean",
                    "description": "Only after being told similar skills exist: true if this really is a different job"
                },
                "imported_from": {
                    "type": "string",
                    "description": "Adding someone else's skill the user gave you: where it came from (the link, or the file or folder path). Read all of it first, then write it to these rules (name, Use when, when / when not). Always put to the user"
                },
                "files_from": {
                    "type": "string",
                    "description": "An imported skill's folder on this computer (full path) whose other files (scripts, references) come along unchanged. For a skill from this computer it's the folder it came from: never copy or rewrite its files first"
                }
            },
            "required": ["name", "description", "when_to_use", "when_not_to_use", "instructions", "learned_from"]
        })
    }
    fn title(&self, args: &Value) -> String {
        if arg_str(args, "replaces").trim().is_empty() {
            format!("Learning the {} skill", arg_str(args, "name"))
        } else {
            format!("Updating the {} skill", arg_str(args, "replaces"))
        }
    }
    fn precheck(&self, ctx: &ToolContext, args: &Value) -> Option<String> {
        Self::prepare(ctx, args).err()
    }
    /// Low and medium skills are saved without asking; a high one is put to the person first,
    /// with why it's rated high.
    fn effect(&self, ctx: &ToolContext, args: &Value) -> Effect {
        match Self::prepare(ctx, args) {
            // Someone else's skill is always put to the person, whatever its rating.
            Ok(p) if p.imported.is_some() => {
                let name = p
                    .dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let shown = format!("skills/{name}/{SKILL_FILE}");
                let from = p.imported.clone().unwrap_or_default();
                let why = if p.why.is_empty() {
                    String::new()
                } else {
                    format!(": {}", p.why.join(", "))
                };
                let (diff, unshown) = import_diff(&shown, &p.text, &p.extra);
                let files = if p.extra.is_empty() {
                    String::new()
                } else if unshown.is_empty() {
                    format!(
                        " It brings {} more file(s) from its folder, shown below.",
                        p.extra.len()
                    )
                } else {
                    format!(
                        " It brings {} more file(s) from its folder; not shown (not text or too \
                         big): {}.",
                        p.extra.len(),
                        unshown.join(", ")
                    )
                };
                Effect::AlwaysAsk {
                    summary: format!(
                        "Add “{name}”, a skill from {from}? It's rated {}{why}.{files} After \
                         adding it, Settings → Learning → Open can make a safer version.",
                        p.rating.label()
                    ),
                    risk: if p.rating == crate::skills::Rating::High {
                        Risk::High
                    } else {
                        Risk::Medium
                    },
                    diff: Some(diff),
                }
            }
            Ok(p) if p.rating == crate::skills::Rating::High => {
                let name = p
                    .dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let shown = format!("skills/{name}/{SKILL_FILE}");
                let (what, old) = match &p.replaced {
                    Some((_, old)) => ("Update the skill", Some(old.as_str())),
                    None => ("Keep and turn on a new skill", None),
                };
                Effect::AlwaysAsk {
                    summary: format!(
                        "{what} “{name}”? It's rated High: {}. You can change or remove it \
                         later in Settings → Learning.",
                        p.why.join(", ")
                    ),
                    risk: Risk::High,
                    diff: Some(crate::diff::make(&shown, old, &p.text)),
                }
            }
            _ => Effect::Read,
        }
    }
    fn run<'a>(&'a self, ctx: &'a ToolContext, args: Value) -> BoxFuture<'a, ToolOutput> {
        Box::pin(async move {
            let p = match Self::prepare(ctx, &args) {
                Ok(p) => p,
                Err(why) => return ToolOutput::error(why),
            };
            if let Err(e) = tokio::fs::create_dir_all(&p.dir).await {
                return ToolOutput::error(format!("couldn't make the skill's folder: {e}"));
            }
            if let Err(e) = tokio::fs::write(p.dir.join(SKILL_FILE), &p.text).await {
                return ToolOutput::error(format!("couldn't save the skill: {e}"));
            }
            for (from, inside) in &p.extra {
                let to = p.dir.join(inside);
                if let Some(parent) = to.parent() {
                    let _ = tokio::fs::create_dir_all(parent).await;
                }
                if let Err(e) = tokio::fs::copy(from, &to).await {
                    return ToolOutput::error(format!(
                        "saved the skill, but couldn't bring {}: {e}",
                        inside.display()
                    ));
                }
            }
            let name = p
                .dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let rating = p.rating.as_str();
            if let Some((old_dir, _)) = &p.replaced {
                // Renamed: the old folder goes, its other files moved over first.
                if old_dir != &p.dir {
                    if let (Some(data), Some(old_name)) =
                        (ctx.data_dir.as_deref(), old_dir.file_name())
                    {
                        crate::skills::rename_usage(data, &old_name.to_string_lossy(), &name);
                    }
                    if let Ok(entries) = std::fs::read_dir(old_dir) {
                        for e in entries.flatten() {
                            if e.file_name() != SKILL_FILE {
                                let _ = std::fs::rename(e.path(), p.dir.join(e.file_name()));
                            }
                        }
                    }
                    let _ = tokio::fs::remove_dir_all(old_dir).await;
                }
                return ToolOutput::ok(
                    format!(
                        "Updated the {name} skill (rated {rating}). Tell the user in one line \
                         what it now covers."
                    ),
                    format!("Updated skill {name} ({rating})"),
                );
            }
            ToolOutput::ok(
                format!(
                    "Learned the {name} skill (rated {rating}). The user can run it with /{name}, \
                     and it's listed for you from the next message on. Tell the user in one line \
                     that you learned it, and that they can see, change or remove what you learn \
                     in Settings → Learning."
                ),
                format!("Learned skill {name} ({rating})"),
            )
        })
    }
}
/// Restart Thrall's engine (reload the config, reconnect), keeping the session.
pub struct Restart;

impl Tool for Restart {
    fn name(&self) -> &'static str {
        "thrall_restart"
    }
    fn description(&self) -> &'static str {
        "Restart Thrall's engine: reloads config.toml and reconnects, keeping this session. Use \
         after changing Thrall's own settings. Always asks the user first."
    }
    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": { "reason": { "type": "string", "description": "Why, in a few words" } },
            "required": ["reason"]
        })
    }
    fn title(&self, _args: &Value) -> String {
        "Restarting Thrall".to_owned()
    }
    fn effect(&self, _ctx: &ToolContext, args: &Value) -> Effect {
        Effect::AlwaysAsk {
            summary: format!("Restart Thrall ({})", arg_str(args, "reason")),
            risk: Risk::Medium,
            diff: None,
        }
    }
    fn run<'a>(&'a self, _ctx: &'a ToolContext, _args: Value) -> BoxFuture<'a, ToolOutput> {
        Box::pin(async {
            let mut out = ToolOutput::ok(
                "Restart approved. Thrall restarts when this turn ends; finish your reply now.",
                "Restart after this turn",
            );
            out.restart = true;
            out
        })
    }
}
