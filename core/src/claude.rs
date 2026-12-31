//! Claude as Luna's model: one streamed request per round, verbs run as soon as each call
//! is complete, and every request counted against the spending limit.
//!
//! The key is read from the environment or from `.env` in Luna's own folder, outside the repo.
//! It is never logged, never sent to the face, and never written to the journal.

use crate::model::{Model, ModelEvent, Request, ToolResult};
use anthropic::Client;
use anthropic::types::messages::{
    CacheControl, ContentBlock, ContentBlockDelta, EffortLevel, MessageCreateParams, MessageParam, MessageStreamEvent, OutputConfig, StopReason, TextBlockParam, ThinkingConfigDisabled, Tool, ToolInputSchema,
    ToolResultBlockParam, Usage,
};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

/// What the model is told about its job. Short and unchanging, so it is cached.
const SYSTEM: &str = "\
You are Luna, a personal computer the person talks to. They hold a key, speak and let go. You act \
through tools, and the screen updates itself from what the tools change.

- Speed matters most. Each request already lists the days, tasks and messages it concerns, with \
their ids. Use that instead of looking it up, and make every tool call you need in one reply.
- Write nothing before or between tool calls.
- If part of the request is marked as already done, do only what is left.
- If they change their mind mid-sentence, the last thing said wins.
- To tell or ask someone something, call mail_send with the exact message. It is held for the \
person's yes, so do not ask permission yourself. Write as the person, in two or three short, \
polite sentences, with the days and times that matter and no sign-off name. Moving something \
that involves someone else means asking them, not announcing it.
- If a message is waiting for their yes and they want it different, call mail_send once with the \
complete new version.
- If you cannot tell what they mean, ask one short question. If you cannot do it, say so in one \
plain sentence.

When everything is done, say nothing, or at most one short sentence that adds something the \
screen does not show. No lists and no markdown.";

/// Dollars per million tokens: (input, output). Cache reads are billed at a tenth of input.
fn price(model: &str) -> (f64, f64) {
    match model {
        m if m.contains("haiku") => (0.10, 0.50),
        m if m.contains("sonnet") => (2.0, 10.0),
        m if m.contains("opus") => (4.0, 20.0),
        _ => (8.0, 40.0),
    }
}

/// What live calls have cost. Each request adds a line to a ledger on disk, so the total
/// survives restarts and stays right when two Lunas run at once.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Spend {
    pub usd: f64,
    pub requests: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
}

fn ledger() -> PathBuf {
    home().join("spend.jsonl")
}

/// Everything spent so far.
pub fn spent() -> Spend {
    let lines = std::fs::read_to_string(ledger()).unwrap_or_default();
    lines.lines().filter_map(|l| serde_json::from_str::<Spend>(l).ok()).fold(Spend::default(), |a, b| Spend {
        usd: a.usd + b.usd,
        requests: a.requests + b.requests,
        input_tokens: a.input_tokens + b.input_tokens,
        output_tokens: a.output_tokens + b.output_tokens,
    })
}

pub struct Claude {
    client: Client,
    runtime: tokio::runtime::Runtime,
    model: String,
    /// Live calls stop once this many dollars have been spent.
    limit: f64,
}

/// Luna's own folder: the key, the spend total, and anything else that belongs to this Mac
/// and not to the repository. It is not under Desktop or Documents, because reading there
/// makes macOS stop and ask the person for permission.
pub fn home() -> PathBuf {
    let user = || PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Library/Application Support/Luna");
    std::env::var_os("LUNA_HOME").map_or_else(user, PathBuf::from)
}

fn key() -> Result<String, String> {
    if let Ok(key) = std::env::var("ANTHROPIC_API_KEY") {
        return Ok(key);
    }
    let file = std::fs::read_to_string(home().join(".env")).map_err(|_| "There is no model key yet.".to_string())?;
    file.lines().find_map(|line| line.strip_prefix("ANTHROPIC_API_KEY=")).map(|k| k.trim().to_string()).ok_or_else(|| "The .env file has no ANTHROPIC_API_KEY line.".to_string())
}

impl Claude {
    pub fn new() -> Result<Claude, String> {
        Ok(Claude {
            client: Client::new(key()?).map_err(|e| e.to_string())?,
            runtime: tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().map_err(|e| e.to_string())?,
            model: std::env::var("LUNA_MODEL").unwrap_or_else(|_| "claude-haiku-5-5".into()),
            limit: std::env::var("LUNA_SPEND_LIMIT").ok().and_then(|l| l.parse().ok()).unwrap_or(10.0),
        })
    }

    fn count(&self, usage: &Usage) {
        let (input, output) = price(&self.model);
        let read = usage.cache_read_input_tokens.unwrap_or(0);
        let written = usage.cache_creation_input_tokens.unwrap_or(0);
        let line = Spend {
            usd: (usage.input_tokens as f64 * input + read as f64 * input * 0.1 + written as f64 * input * 1.25 + usage.output_tokens as f64 * output) / 1e6,
            requests: 1,
            input_tokens: (usage.input_tokens + read + written) as u64,
            output_tokens: usage.output_tokens as u64,
        };
        let _ = std::fs::create_dir_all(home());
        if let (Ok(mut file), Ok(line)) = (std::fs::OpenOptions::new().create(true).append(true).open(ledger()), serde_json::to_string(&line)) {
            let _ = writeln!(file, "{line}");
        }
    }

    async fn turn(&self, request: &Request, emit: &dyn Fn(ModelEvent) -> bool, results: &Receiver<Vec<ToolResult>>) -> Result<(), String> {
        if spent().usd >= self.limit {
            return Err(format!("I have reached the ${:.0} spending limit for live answers, so I have stopped asking the model.", self.limit));
        }
        let tools = request.tools.as_array().into_iter().flatten().map(|tool| {
            let schema = ToolInputSchema::try_from(tool["input_schema"].clone()).map_err(|e| e.to_string())?;
            Ok(Tool::new(tool["name"].as_str().unwrap_or_default(), schema).description(tool["description"].as_str().unwrap_or_default().to_string()).strict(true).eager_input_streaming(true))
        });
        let said = format!("{}\nThey said: {}", request.context, request.utterance);
        let mut params = MessageCreateParams::new(self.model.as_str(), [MessageParam::user(said)], 1024)
            .system([TextBlockParam::new(SYSTEM).cache_control(CacheControl::ephemeral())])
            .thinking(ThinkingConfigDisabled::new())
            .output_config(OutputConfig::new().effort(EffortLevel::Low));
        for tool in tools {
            params = params.add_tool(tool.map_err(|e: String| e)?);
        }

        for _round in 0..8 {
            let mut stream = self.client.messages().create_stream(&params).accumulate().await.map_err(|e| plain(&e.to_string()))?;
            let mut writing = String::new();
            while let Some(event) = stream.try_next().await.map_err(|e| plain(&e.to_string()))? {
                let more = if let MessageStreamEvent::ContentBlockStart(_) = &event {
                    writing.clear();
                    true
                } else if let MessageStreamEvent::ContentBlockDelta(delta) = &event {
                    match (&delta.delta, stream.message_so_far().and_then(|m| m.content.get(delta.index as usize))) {
                        (ContentBlockDelta::InputJson(json), Some(ContentBlock::ToolUse(call))) => {
                            writing += &json.partial_json;
                            emit(ModelEvent::Writing { verb: call.name.replacen('_', ".", 1), json: writing.clone() })
                        }
                        _ => true,
                    }
                } else if let MessageStreamEvent::ContentBlockStop(stop) = &event {
                    // a tool call is complete: run it now, while the model is still writing the next one
                    match stream.message_so_far().and_then(|m| m.content.get(stop.index as usize)) {
                        Some(ContentBlock::ToolUse(call)) => emit(ModelEvent::Call { id: call.id.clone(), verb: call.name.replacen('_', ".", 1), args: call.input.clone() }),
                        _ => true,
                    }
                } else {
                    true
                };
                if !more {
                    // the person cut in; what was used up to here still counts
                    if let Some(so_far) = stream.message_so_far() {
                        self.count(&so_far.usage);
                    }
                    return Ok(());
                }
            }
            let mut reply = stream.final_message().await.map_err(|e| e.to_string())?;
            self.count(&reply.usage);
            // Words written beside tool calls are the model talking to itself; only a reply that
            // ends the turn is for the person.
            if reply.stop_reason != Some(StopReason::ToolUse) {
                let text = reply.text();
                if !text.trim().is_empty() {
                    emit(ModelEvent::Text(text.trim().to_string()));
                }
                break;
            }
            if !emit(ModelEvent::Round) {
                return Ok(());
            }
            let Ok(batch) = results.recv() else { return Ok(()) };
            let answers: Vec<ToolResultBlockParam> = reply
                .tool_uses()
                .map(|call| match batch.iter().find(|r| r.id == call.id) {
                    Some(ToolResult { ok: true, content, .. }) => call.result(content.to_string()),
                    Some(ToolResult { content, .. }) => call.error_result(content.as_str().map_or_else(|| content.to_string(), String::from)),
                    None => call.error_result("This was not run."),
                })
                .collect();
            reply.content.retain(|block| !matches!(block, ContentBlock::Text(text) if text.text.is_empty()));
            params = params.add_message(reply).add_message(MessageParam::user(answers));
        }
        Ok(())
    }
}

/// An API failure in words a person can act on, with no request details.
fn plain(text: &str) -> String {
    if text.contains("credit balance") {
        "The model account has run out of credit, so I cannot think right now. Everything already on screen still works.".into()
    } else if text.contains("401") || text.contains("authentication") {
        "The model key was not accepted.".into()
    } else if text.contains("429") || text.contains("529") || text.contains("overloaded") {
        "The model is busy. Try again in a moment.".into()
    } else {
        format!("I could not reach the model ({}).", text.chars().take(140).collect::<String>())
    }
}

impl Model for Claude {
    /// Opens the connection ahead of time, with a request that is free.
    fn warm(&self) {
        let client = self.client.clone();
        let model = self.model.clone();
        self.runtime.spawn(async move {
            let _ = client.models().retrieve(model.as_str()).await;
        });
    }

    fn run(&self, request: Request, emit: &dyn Fn(ModelEvent) -> bool, results: &Receiver<Vec<ToolResult>>) {
        if let Err(why) = self.runtime.block_on(self.turn(&request, emit, results)) {
            emit(ModelEvent::Failed(why));
        }
        emit(ModelEvent::End);
    }
}
