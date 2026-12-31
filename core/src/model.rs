//! The model, seen from the core: something that hears a request and answers with a stream
//! of verb calls and words. The core does not care whether that is Claude or a recording.

use serde::Deserialize;
use serde_json::Value;
use std::sync::mpsc::Receiver;
use std::time::Duration;

pub struct Request {
    pub utterance: String,
    /// What the model needs so it does not have to look things up: today's date, what is
    /// on the screen (with ids), and what is on any day the person mentioned.
    pub context: String,
    /// The tool definitions from `Registry::tools`.
    pub tools: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ModelEvent {
    /// The model's reply to the person.
    Text(String),
    /// A verb call that is still being written: its input so far, as unfinished JSON.
    Writing { verb: String, json: String },
    /// Run this verb.
    Call { id: String, verb: String, args: Value },
    /// The model has asked for everything it wants this round and now waits for the results.
    Round,
    /// Something went wrong. The words are for the person and say what to do next.
    Failed(String),
    /// The request is finished.
    End,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolResult {
    pub id: String,
    pub ok: bool,
    pub content: Value,
}

pub trait Model: Send + Sync {
    /// Does ahead of time whatever makes the first request with these tools slow. Takes a
    /// while, so call it on a thread of its own.
    fn prepare(&self, _tools: &Value) {}

    /// The person has started to speak; get ready to answer quickly.
    fn warm(&self) {}

    /// Answers one request, on a thread of its own. `emit` returns false once nobody is
    /// listening (the person cut in): stop at once. After each `Round`, the results of that
    /// round's calls arrive on `results`.
    fn run(&self, request: Request, emit: &dyn Fn(ModelEvent) -> bool, results: &Receiver<Vec<ToolResult>>);
}

#[derive(Deserialize)]
struct Recording {
    /// Every one of these words must be in the utterance for the recording to play.
    when: Vec<String>,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
struct Step {
    #[serde(default)]
    after_ms: u64,
    #[serde(default)]
    call: Option<RecordedCall>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    round: bool,
}

#[derive(Deserialize)]
struct RecordedCall {
    verb: String,
    args: Value,
}

/// Plays back recorded model streams. It stands in for Claude until there is a key, and
/// stays afterwards as the fixed input for tests and speed measurements.
pub struct ScriptedModel {
    recordings: Vec<Recording>,
    /// 1.0 plays the recorded waits, 0.0 plays with none.
    pace: f64,
}

impl ScriptedModel {
    pub fn new(pace: f64) -> ScriptedModel {
        let recordings = [include_str!("../recordings/dentist.json"), include_str!("../recordings/shorter.json"), include_str!("../recordings/afternoon.json")].iter().map(|json| serde_json::from_str(json).expect("recordings ship with the core and are valid")).collect();
        ScriptedModel { recordings, pace }
    }
}

impl Model for ScriptedModel {
    fn run(&self, request: Request, emit: &dyn Fn(ModelEvent) -> bool, results: &Receiver<Vec<ToolResult>>) {
        let heard = request.utterance.to_lowercase();
        let Some(recording) = self.recordings.iter().find(|r| r.when.iter().all(|w| heard.contains(w.as_str()))) else {
            emit(ModelEvent::Text("I only know a recorded script until a model key is added.".into()));
            emit(ModelEvent::End);
            return;
        };
        for (n, step) in recording.steps.iter().enumerate() {
            if self.pace > 0.0 && step.after_ms > 0 {
                std::thread::sleep(Duration::from_secs_f64(step.after_ms as f64 * self.pace / 1000.0));
            }
            let event = match step {
                Step { call: Some(call), .. } => ModelEvent::Call { id: format!("call-{n}"), verb: call.verb.clone(), args: call.args.clone() },
                Step { text: Some(text), .. } => ModelEvent::Text(text.clone()),
                _ => ModelEvent::Round,
            };
            let waits = step.round;
            if !emit(event) || (waits && results.recv().is_err()) {
                return; // cut off
            }
        }
        emit(ModelEvent::End);
    }
}
