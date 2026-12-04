//! Helpers (sub-agents): a task handed off by Thrall, worked on with a fresh context, the final
//! answer handed back. In the foreground a helper's steps show in the turn and ask permission like
//! any other; in the background it works read-only (plan mode, so nothing asks) and reports when
//! done.

use std::path::Path;

use futures::StreamExt;
use futures::future::BoxFuture;
use serde_json::{Value, json};
use thrall_core::constants::id_prefix;
use thrall_core::ids::{new_id, now_ms};
use thrall_gates::Mode;
use thrall_llm::{ChatMessage, ChatRequest, ChatRole, StreamEvent, ToolCallAssembler, ToolSpec};
use thrall_protocol::{Event, Usage};
use thrall_store::AgentRow;
use thrall_tools::agents::{self, AgentType};
use thrall_tools::tools::{DELEGATE, NOT_FOR_HELPERS};
use thrall_tools::{Cancel, ToolOutput};

use crate::checks::Track;
use crate::constants::{
    ASK_THINKER, BACKGROUND_HELPER_NOTE, BACKGROUND_NOT_HERE, HELPER_PROMPT, HELPER_ROLE_HEADING,
    LOOKING_HELPER_NOTE, MAX_HELPER_CALLS, SPLIT_DOER_NOTE, UNFILTERED_DESCRIPTION,
    UNFILTERED_HELPER, UNFILTERED_PROMPT,
};
use crate::error::AgentError;
use crate::state::{AppState, BackgroundTask};
use crate::steps::run_step;
use crate::turn::{CallBy, Emitter, today};
use thrall_core::constants::usage_role;

/// How a helper is set up beyond its task.
#[derive(Default)]
pub(crate) struct Helping<'a> {
    /// Its type: its instructions, tools, model, and whether it only looks.
    pub kind: Option<&'a AgentType>,
    /// The step that started it, so clients list its steps under that one.
    pub step: Option<&'a str>,
}

/// The `unfiltered` helper type, when this person may have it: the owner, with an Abliteration
/// key stored. No tools: it only writes, and Thrall acts on what comes back.
pub(crate) fn unfiltered(state: &AppState) -> Option<AgentType> {
    let owner = state.user_id == state.owner_id;
    let key = crate::settings::stored_key(state, thrall_llm::constants::ABLITERATION_ID).is_some();
    let model = state.config.agent.unfiltered_model.trim();
    (owner && key && !model.is_empty()).then(|| AgentType {
        name: UNFILTERED_HELPER.to_owned(),
        description: UNFILTERED_DESCRIPTION.to_owned(),
        tools: Some(Vec::new()),
        read_only: true,
        model: Some(model.to_owned()),
        light: false,
        prompt: UNFILTERED_PROMPT.to_owned(),
        source: agents::AgentSource::BuiltIn,
    })
}

/// Every helper type this person can use in `workspace`: the usual ones, plus `unfiltered` when
/// they may have it (it can't be replaced by a file of the same name).
pub(crate) fn helper_kinds(state: &AppState, workspace: &Path) -> Vec<AgentType> {
    let mut all: Vec<AgentType> = agents::discover(state.my_dir().as_deref(), workspace)
        .into_iter()
        .filter(|a| a.name != UNFILTERED_HELPER)
        .collect();
    all.extend(unfiltered(state));
    all
}

/// Count the helpers one reply of Thrall's started (for Settings: uses per type, and how often
/// it splits work across several at once).
pub(crate) fn count_helpers(state: &AppState, calls: &[thrall_llm::ToolCall]) {
    let types: Vec<String> = calls
        .iter()
        .filter(|c| c.name == DELEGATE)
        .map(|c| {
            serde_json::from_str::<Value>(&c.arguments)
                .ok()
                .and_then(|a| a.get("type").and_then(Value::as_str).map(str::to_owned))
                .unwrap_or_default()
        })
        .collect();
    if let Some(dir) = state.my_dir() {
        agents::record_use(&dir, &types, now_ms());
    }
}

/// Whether `call` is an `agent` call that runs in the foreground (those can run side by side).
pub(crate) fn is_foreground_helper(call: &thrall_llm::ToolCall) -> bool {
    call.name == DELEGATE
        && serde_json::from_str::<Value>(&call.arguments)
            .ok()
            .and_then(|a| a.get("background").and_then(Value::as_bool))
            != Some(true)
}

/// The `agent` tool: run a helper and hand back its answer (or start one in the background).
/// `step` is the agent call's own step.
pub(crate) fn delegate<'a>(
    emitter: &'a Emitter<'a>,
    state: &'a AppState,
    workspace: &'a Path,
    args: &'a Value,
    mode: Mode,
    cancel: &'a Cancel,
    step: &'a str,
) -> BoxFuture<'a, Result<ToolOutput, AgentError>> {
    Box::pin(async move {
        let task = args
            .get("task")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_owned();
        let title = args
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("a task")
            .to_owned();
        if task.is_empty() {
            return Ok(ToolOutput::error("give the helper a task"));
        }
        let wanted = args
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        let kind = if wanted.is_empty() {
            None
        } else {
            let kinds = helper_kinds(state, workspace);
            match kinds
                .iter()
                .find(|a| a.name.eq_ignore_ascii_case(wanted))
                .cloned()
            {
                Some(kind) => Some(kind),
                None => {
                    let names: Vec<String> = kinds.into_iter().map(|a| a.name).collect();
                    return Ok(ToolOutput::error(format!(
                        "there's no helper type called {wanted}; use one of: {}",
                        names.join(", ")
                    )));
                }
            }
        };
        if args.get("background").and_then(Value::as_bool) == Some(true) {
            return start_background(emitter, state, workspace, title, task, kind).await;
        }
        let helping = Helping {
            kind: kind.as_ref(),
            step: Some(step),
        };
        let answer = run_helper(
            emitter, state, workspace, &task, mode, cancel, None, helping,
        )
        .await?;
        Ok(ToolOutput::ok(answer, format!("Helper finished: {title}")))
    })
}

async fn start_background(
    emitter: &Emitter<'_>,
    state: &AppState,
    workspace: &Path,
    title: String,
    task: String,
    kind: Option<AgentType>,
) -> Result<ToolOutput, AgentError> {
    if !state.can_run_background() {
        return Ok(ToolOutput::error(BACKGROUND_NOT_HERE));
    }
    let agent_id = new_id(id_prefix::AGENT);
    state
        .store
        .add_agent(
            &state.user_id,
            AgentRow {
                id: agent_id.clone(),
                session_id: emitter.session_id.to_owned(),
                title: title.clone(),
                status: "running".to_owned(),
                state: "{}".to_owned(),
                started_at: now_ms(),
            },
        )
        .await?;
    emitter
        .emit(Event::AgentStarted {
            agent: agent_id.clone(),
            title: title.clone(),
        })
        .await?;
    state.queue_background(BackgroundTask {
        user_id: state.user_id.clone(),
        agent_id: agent_id.clone(),
        session_id: emitter.session_id.to_owned(),
        workspace: workspace.to_path_buf(),
        title,
        task,
        kind,
    });
    Ok(ToolOutput::ok(
        format!(
            "Started background helper {agent_id}. Carry on; check it later with agent_result. \
             The user is told when it finishes. Background helpers can't change files: if its \
             task asks for one, its answer holds the contents under a 'File: <name>' line, and you \
             save it with write_file when you collect the result."
        ),
        format!("Started {agent_id}"),
    ))
}

/// Whether a helper of `kind` may use `tool`.
fn may_use(kind: Option<&AgentType>, tool: &str) -> bool {
    !NOT_FOR_HELPERS.contains(&tool)
        && kind
            .and_then(|k| k.tools.as_ref())
            .is_none_or(|only| only.iter().any(|t| t == tool))
}

fn helper_tools(state: &AppState, kind: Option<&AgentType>) -> Vec<ToolSpec> {
    state
        .tools
        .iter()
        .filter(|t| may_use(kind, t.name()))
        .map(|t| ToolSpec {
            name: t.name().to_owned(),
            description: t.description().to_owned(),
            parameters: t.parameters(),
        })
        .collect()
}

/// The model a helper of `kind` works on: its own, else the helper model for reading and
/// summing-up helpers (when one is set), else Thrall's.
fn helper_model(state: &AppState, kind: Option<&AgentType>) -> String {
    let light = state.config.agent.helper_model.trim();
    kind.and_then(|k| k.model.clone())
        .or_else(|| (kind.is_some_and(|k| k.light) && !light.is_empty()).then(|| light.to_owned()))
        .unwrap_or_else(|| state.model())
}

/// The files a helper claimed, freed when it's dropped.
struct FileClaims<'a> {
    state: &'a AppState,
    owner: Option<String>,
}

impl Drop for FileClaims<'_> {
    fn drop(&mut self) {
        if let Some(owner) = &self.owner {
            self.state.release_files(owner);
        }
    }
}

/// Work on `task` until the helper answers. Its conversation stays its own; only the answer comes
/// back. With `doer`, the helper is split mode's Doer: its model, its step limit, and a way to ask
/// the Thinker. A helper type that only looks works in plan mode, whatever `mode` is.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn run_helper(
    emitter: &Emitter<'_>,
    state: &AppState,
    workspace: &Path,
    task: &str,
    mode: Mode,
    cancel: &Cancel,
    mut doer: Option<&mut crate::split::Doer>,
    helping: Helping<'_>,
) -> Result<String, AgentError> {
    let kind = helping.kind;
    // Whichever way the helper ends, the files it was changing are free again.
    let _claims = FileClaims {
        state,
        owner: helping.step.map(str::to_owned),
    };
    let mut mode = if kind.is_some_and(|k| k.read_only) {
        Mode::Plan
    } else {
        mode
    };
    let mut track = Track::default();
    track.in_helper = true;
    track.helper_step = helping.step.map(str::to_owned);
    let mut tools = helper_tools(state, kind);
    let (model, role, max_calls) = match &doer {
        Some(d) => {
            tools.push(crate::split::ask_thinker_spec());
            (
                d.model.clone(),
                usage_role::DOER,
                // The doer works the chat's own turn, so it has the chat's limit (none: no end).
                state
                    .config
                    .agent
                    .max_steps(
                        mode == Mode::FullAuto,
                        state.is_unleashed() && emitter.records(),
                    )
                    .unwrap_or(usize::MAX),
            )
        }
        None => (
            helper_model(state, kind),
            usage_role::CHAT,
            MAX_HELPER_CALLS,
        ),
    };
    let role_text = kind
        .map(|k| format!("{HELPER_ROLE_HEADING}{}", k.prompt))
        .unwrap_or_default();
    let mut messages = vec![
        ChatMessage::new(
            ChatRole::System,
            format!(
                "{HELPER_PROMPT}{role_text}{}{}{}\n\nWorking folder: {}\nOperating system: {}\nToday: {}{}",
                if mode == Mode::Plan && !emitter.records() {
                    BACKGROUND_HELPER_NOTE
                } else {
                    ""
                },
                if mode == Mode::Plan && emitter.records() && kind.is_some_and(|k| k.read_only) {
                    LOOKING_HELPER_NOTE
                } else {
                    ""
                },
                if doer.is_some() { SPLIT_DOER_NOTE } else { "" },
                workspace.display(),
                std::env::consts::OS,
                today(),
                crate::extras::standing_instructions(state, emitter.session_id, workspace)
            ),
        ),
        ChatMessage::new(ChatRole::User, task),
    ];
    let limit = state.config.agent.helper_cost_limit_usd();
    let mut spent = 0.0_f64;
    let mut last = String::new();
    for _ in 0..max_calls {
        if let Some(limit) = limit
            && spent >= limit
        {
            return Ok(format!(
                "{last}\n\n(The helper was stopped: it reached its spending limit of ${limit:.2}. \
                 The limit is in Settings → Helpers.)"
            ));
        }
        if cancel.is_cancelled() {
            return Ok(format!("{last}\n\n(The helper was stopped.)"));
        }
        let request = ChatRequest {
            model: model.clone(),
            messages: messages.clone(),
            max_tokens: state.config.provider.max_tokens,
            tools: tools.clone(),
            thinking: None,
        };
        let mut text = String::new();
        let mut calls = ToolCallAssembler::default();
        let mut usage = Usage::default();
        let mut cached_tokens = 0;
        let mut stream = state.llm.stream(request);
        let mut failed = None;
        while let Some(item) = stream.next().await {
            match item {
                Ok(StreamEvent::Text(t)) => text.push_str(&t),
                Ok(StreamEvent::ToolCall(d)) => calls.push(d),
                Ok(StreamEvent::Usage(u)) => {
                    usage = Usage {
                        input_tokens: u.input_tokens,
                        output_tokens: u.output_tokens,
                        cost_usd: u.cost_usd,
                    };
                    cached_tokens = u.cached_tokens;
                }
                Ok(_) => {}
                Err(e) => {
                    failed = Some(e);
                    break;
                }
            }
        }
        spent += usage.cost_usd.unwrap_or_default();
        let by = CallBy {
            model: model.clone(),
            role,
            cached_tokens,
        };
        emitter.record_side_usage_by(state, usage, by).await?;
        if let Some(e) = failed {
            return Ok(format!("The helper couldn't finish: {e}"));
        }
        let calls = calls.finish();
        if calls.is_empty() {
            return Ok(if text.trim().is_empty() {
                "(The helper finished without an answer.)".to_owned()
            } else {
                thrall_gates::redact(&text).0
            });
        }
        last.clone_from(&text);
        let mut asked = ChatMessage::new(ChatRole::Assistant, text);
        asked.tool_calls = calls.clone();
        messages.push(asked);
        for call in &calls {
            let content = if let Some(d) = doer.as_deref_mut()
                && call.name == ASK_THINKER
            {
                crate::split::ask(emitter, state, d, &call.arguments).await?
            } else if !may_use(kind, &call.name) {
                format!("Error: this helper can't use {}.", call.name)
            } else {
                run_step(
                    emitter, state, workspace, call, &mut mode, &mut track, cancel,
                )
                .await?
            };
            if let Some(d) = doer.as_deref_mut() {
                d.edited.clone_from(&track.edited);
            }
            messages.push(ChatMessage::tool_result(call.id.clone(), content));
        }
    }
    Ok(format!(
        "{last}\n\n(The helper stopped after {max_calls} steps without finishing.)"
    ))
}

/// Run a queued background helper to the end and report.
pub(crate) async fn run_background(state: &AppState, task: BackgroundTask) {
    let (sink, _ignored) = tokio::sync::mpsc::channel(1);
    // Background steps are neither shown nor recorded; plan mode keeps them read-only.
    let emitter = Emitter::new(state, &task.session_id, &task.agent_id, &sink, false);
    let helping = Helping {
        kind: task.kind.as_ref(),
        step: None,
    };
    let result = run_helper(
        &emitter,
        state,
        &task.workspace,
        &task.task,
        Mode::Plan,
        &Cancel::never(),
        None,
        helping,
    )
    .await;
    let (status, answer) = match result {
        Ok(answer) => ("done", answer),
        Err(e) => ("failed", e.to_string()),
    };
    let summary: String = answer
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or_default()
        .chars()
        .take(160)
        .collect();
    if let Err(e) = state
        .store
        .finish_agent(
            &state.user_id,
            &task.agent_id,
            status,
            &json!({ "result": answer }).to_string(),
            now_ms(),
        )
        .await
    {
        tracing::warn!(%e, "couldn't record a helper's result");
    }
    crate::runners::announce(
        state,
        &task.session_id,
        Event::AgentCompleted {
            agent: task.agent_id,
            title: task.title,
            status: status.to_owned(),
            summary,
        },
    )
    .await;
}
