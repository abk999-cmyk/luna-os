//! Claude as Luna's model: one streamed request per round, verbs run as soon as each call
//! is complete, and every request counted against the spending limit.
//!
//! The key is read from the environment or from the git-ignored `.env` beside the repo.
//! It is never logged, never sent to the face, and never written to the journal.

use crate::model::{Model, ModelEvent, Request, ToolResult};
use anthropic::Client;
use anthropic::types::messages::{
    CacheControl, ContentBlock, EffortLevel, MessageCreateParams, MessageParam, MessageStreamEvent, OutputConfig, StopReason, TextBlockParam, ThinkingConfigDisabled, Tool, ToolInputSchema,
    ToolResultBlockParam, Usage,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::mpsc::Receiver;

/// What the model is told about its job. Kept stable so it can be cached.
const SYSTEM: &str = "\
You are Luna, a personal computer the person talks to. They hold a key, speak, and let go. \
You act through tools and the screen updates by itself from what the tools change. The person \
sees the result, so never describe it back to them.

How to work:
- Speed matters more than anything. Each request comes with today's date, what is on the screen \
(with ids) and what is on any day they mentioned. Use that; do not look up what you were already \
given. Make every tool call you need in one go, in a single reply, whenever you can.
- Write no words before or between tool calls. Tools only.
- Call presence_intent first, with soft false, as a few words that say what you are doing, such \
as \"Asking Brightsmile for Fri 10:00\".
- Times are 24-hour. Keep an event's own time when it moves to another day, unless that time is \
taken there or they asked for another; then use the nearest free time in working hours.
- If they change their mind mid-sentence (\"Thursday, no, Friday\"), the last thing said wins.
- When a change needs someone else to agree (a clinic, a colleague), pass who in `awaiting`, \
and in the same reply send them the message that asks. Sending is held for the person's yes \
automatically; just call the tool with the exact message you would send. Address it by name; \
names are looked up in the person's contacts. Keep messages short, plain and polite, with no \
sign-off name.
- If a tool says the person declined, stop there. Do not try another way.
- If you cannot do something, say so in one plain sentence.

When the work is done, reply with at most one short sentence, and only if it adds something \
the screen does not already show. Often the right reply is nothing at all. No lists, no markdown.";

/// Dollars per million tokens: (input, output). Cache reads are billed at a tenth of input.
fn price(model: &str) -> (f64, f64) {
    match model {
        m if m.contains("haiku") => (0.10, 0.50),
        m if m.contains("sonnet") => (2.0, 10.0),
        m if m.contains("opus") => (4.0, 20.0),
        _ => (8.0, 40.0),
    }
}

/// The running total of what live calls have cost, kept on disk so it survives restarts.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Spend {
    pub usd: f64,
    pub requests: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
}

pub struct Claude {
    client: Client,
    runtime: tokio::runtime::Runtime,
    model: String,
    home: PathBuf,
    /// Live calls stop once this many dollars have been spent.
    limit: f64,
    spend: Mutex<Spend>,
}

/// Luna's private folder (spend total, anything that must not be committed).
pub fn home() -> PathBuf {
    std::env::var_os("LUNA_HOME").map_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../.luna")), PathBuf::from)
}

fn key() -> Result<String, String> {
    if let Ok(key) = std::env::var("ANTHROPIC_API_KEY") {
        return Ok(key);
    }
    let file = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../.env")).map_err(|_| "There is no model key yet.".to_string())?;
    file.lines().find_map(|line| line.strip_prefix("ANTHROPIC_API_KEY=")).map(|k| k.trim().to_string()).ok_or_else(|| "The .env file has no ANTHROPIC_API_KEY line.".to_string())
}

impl Claude {
    pub fn new() -> Result<Claude, String> {
        let home = home();
        let spend = std::fs::read_to_string(home.join("spend.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        Ok(Claude {
            client: Client::new(key()?).map_err(|e| e.to_string())?,
            runtime: tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?,
            model: std::env::var("LUNA_MODEL").unwrap_or_else(|_| "claude-haiku-5-5".into()),
            limit: std::env::var("LUNA_SPEND_LIMIT").ok().and_then(|l| l.parse().ok()).unwrap_or(10.0),
            home,
            spend: Mutex::new(spend),
        })
    }

    pub fn spend(&self) -> Spend {
        self.spend.lock().unwrap().clone()
    }

    fn count(&self, usage: &Usage) {
        let (input, output) = price(&self.model);
        let cached = usage.cache_read_input_tokens.unwrap_or(0) as f64;
        let written = usage.cache_creation_input_tokens.unwrap_or(0) as f64;
        let mut spend = self.spend.lock().unwrap();
        spend.usd += (usage.input_tokens as f64 * input + cached * input * 0.1 + written * input * 1.25 + usage.output_tokens as f64 * output) / 1e6;
        spend.requests += 1;
        spend.input_tokens += usage.input_tokens as u64 + cached as u64 + written as u64;
        spend.output_tokens += usage.output_tokens as u64;
        let _ = std::fs::create_dir_all(&self.home);
        let _ = std::fs::write(self.home.join("spend.json"), serde_json::to_string_pretty(&*spend).unwrap_or_default());
    }

    async fn turn(&self, request: &Request, emit: &dyn Fn(ModelEvent) -> bool, results: &Receiver<Vec<ToolResult>>) -> Result<(), String> {
        if self.spend().usd >= self.limit {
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
            while let Some(event) = stream.try_next().await.map_err(|e| e.to_string())? {
                let more = if let Some(text) = event.text_delta() {
                    emit(ModelEvent::Text(text.to_string()))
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
                    return Ok(()); // the person cut in
                }
            }
            let mut reply = stream.final_message().await.map_err(|e| e.to_string())?;
            self.count(&reply.usage);
            if reply.stop_reason != Some(StopReason::ToolUse) {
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
    fn run(&self, request: Request, emit: &dyn Fn(ModelEvent) -> bool, results: &Receiver<Vec<ToolResult>>) {
        if let Err(why) = self.runtime.block_on(self.turn(&request, emit, results)) {
            emit(ModelEvent::Failed(why));
        }
        emit(ModelEvent::End);
    }
}
