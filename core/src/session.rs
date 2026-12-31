//! The session: one loop that hears commands from the face, runs verbs, keeps the journal,
//! and tells the face everything that happens as a stream of events.
//!
//! Everything arrives on one channel and is handled one at a time, so there are no locks
//! and nothing can happen "in between". The model runs on its own thread and talks to the
//! session through that same channel; cutting in simply stops listening to it.

use crate::capability::{Kind, Preview, Registry};
use crate::caps::{calendar::Calendar, mail::Mail, tasks::Tasks};
use crate::date::{Date, mentioned};
use crate::journal::{Action, Journal, MomentView};
use crate::model::{Model, ModelEvent, Request, ToolResult};
use crate::stage::{Patch, Stage};
use crate::view::{Today, View, reflex};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// What the face sends.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "c", rename_all = "snake_case")]
pub enum Command {
    /// What has been heard (or typed) so far. `done` marks the end of the sentence.
    Hear { text: String, #[serde(default)] done: bool },
    /// The answer to a hold.
    Answer { yes: bool },
    /// A direct touch: run this verb now, without the model.
    Touch { verb: String, #[serde(default)] args: Value },
    Back,
    Forward,
    /// Stop whatever is in flight.
    Cancel,
    /// Put away what is on the Stage. Looking is not a change, so this leaves no moment.
    Dismiss,
    /// Send the whole Stage and timeline again, for a face that has just attached.
    Sync,
    Quit,
}

/// What the face is told. One JSON object per line on the wire.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "e", rename_all = "snake_case")]
pub enum Event {
    Ready,
    State { state: State },
    Heard { text: String, done: bool },
    /// What Luna understood. `soft` means it may still change.
    Intent { text: String, soft: bool },
    /// The thing on the Stage that Luna thinks is meant.
    Mark { id: Option<String> },
    /// More of Luna's one-sentence reply, as it is written. Pieces are meant to be joined.
    Say { text: String },
    /// Something went wrong, in words that say what to do next.
    Trouble { text: String },
    /// One line of the work trace. `ms` is how long the verb took, once it has finished.
    Trace { text: String, verb: Option<String>, ms: Option<f64> },
    Patch { patch: Patch },
    /// The recent end of the timeline. `total` counts every moment, including older ones not listed.
    Moments { list: Vec<MomentView>, total: usize },
    /// Luna has stopped and is waiting for a yes.
    Hold { hold: Preview },
    Held { yes: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Idle,
    Listening,
    Working,
    Hold,
    Done,
}

pub enum Input {
    Command(Command),
    Model { turn: u64, event: ModelEvent },
}

/// An irreversible call that is waiting for the person.
struct Pending {
    /// Set when the model asked for it and is waiting for the result.
    call_id: Option<String>,
    verb: String,
    args: Value,
}

pub struct Session {
    stage: Stage,
    caps: Registry,
    journal: Journal,
    views: Vec<Box<dyn View>>,
    open: Vec<String>,
    model: Arc<dyn Model>,
    inbox: Sender<Input>,
    emit: Box<dyn FnMut(Event) + Send>,
    today: Date,
    state: State,
    /// Model events carry the turn they belong to; anything from an older turn is ignored.
    turn: u64,
    live: Arc<AtomicU64>,
    results: Option<Sender<Vec<ToolResult>>>,
    batch: Vec<ToolResult>,
    round_waiting: bool,
    pending: Option<Pending>,
    /// This sentence has already been answered without the model.
    reflexed: bool,
    marked: Option<String>,
}

impl Session {
    /// A session over the made-up day, with no real account anywhere near it.
    pub fn demo(model: Arc<dyn Model>, emit: impl FnMut(Event) + Send + 'static) -> (Session, Receiver<Input>) {
        let (inbox, rx) = channel();
        let today = Date::parse("2027-01-12").expect("a valid date");
        let session = Session {
            stage: Stage::default(),
            caps: Registry::default().with(Calendar::demo()).with(Tasks::demo()).with(Mail::demo()),
            journal: Journal::default(),
            views: vec![Box::new(Today { day: today })],
            open: Vec::new(),
            model,
            inbox,
            emit: Box::new(emit),
            today,
            state: State::Idle,
            turn: 0,
            live: Arc::new(AtomicU64::new(0)),
            results: None,
            batch: Vec::new(),
            round_waiting: false,
            pending: None,
            reflexed: false,
            marked: None,
        };
        (session, rx)
    }

    /// The channel the face (and the model) talk to the session through.
    pub fn inbox(&self) -> Sender<Input> {
        self.inbox.clone()
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn stage(&self) -> &Stage {
        &self.stage
    }

    /// Runs until the face says quit or goes away.
    pub fn run(mut self, rx: Receiver<Input>) {
        (self.emit)(Event::Ready);
        while let Ok(input) = rx.recv() {
            if matches!(input, Input::Command(Command::Quit)) {
                break;
            }
            self.handle(input);
        }
    }

    /// Keeps handling what the model sends until Luna stops working (done, holding, or cut off).
    pub fn settle(&mut self, rx: &Receiver<Input>) {
        while self.state == State::Working {
            match rx.recv_timeout(Duration::from_secs(10)) {
                Ok(input) => self.handle(input),
                Err(_) => break,
            }
        }
    }

    pub fn handle(&mut self, input: Input) {
        match input {
            Input::Command(command) => self.command(command),
            Input::Model { turn, event } if turn == self.turn => self.model_event(event),
            Input::Model { .. } => {} // from a turn that was cut off
        }
    }

    fn command(&mut self, command: Command) {
        match command {
            Command::Hear { text, done } => self.hear(text, done),
            Command::Answer { yes } => self.answer(yes),
            Command::Touch { verb, args } => self.touch(verb, args),
            Command::Back => self.travel(true),
            Command::Forward => self.travel(false),
            Command::Cancel => self.cut(),
            Command::Dismiss => {
                self.cut();
                for view in std::mem::take(&mut self.open) {
                    let patch = Patch::Del { id: view };
                    if self.stage.apply(&patch).is_ok() {
                        (self.emit)(Event::Patch { patch });
                    }
                }
            }
            Command::Sync => {
                for patch in self.stage.rebuild() {
                    (self.emit)(Event::Patch { patch });
                }
                (self.emit)(Event::Moments { list: self.journal.view(), total: self.journal.len() });
                (self.emit)(Event::State { state: self.state });
            }
            Command::Quit => {}
        }
    }

    /* ---- hearing ---- */

    fn hear(&mut self, text: String, done: bool) {
        if self.pending.is_some() {
            // While holding, a sentence can only answer the hold, and only a plain yes sends.
            (self.emit)(Event::Heard { text: text.clone(), done });
            if done {
                match verdict(&text) {
                    Some(yes) => self.answer(yes),
                    None => (self.emit)(Event::Trace { text: "Still holding. Say “send it” or “not now”.".into(), verb: None, ms: None }),
                }
            }
            return;
        }
        if self.state == State::Working {
            self.cut(); // barge in
        }
        if !done {
            self.set_state(State::Listening);
        }
        (self.emit)(Event::Heard { text: text.clone(), done });
        self.mark(&text);

        // Things Luna can answer by itself start the moment they are recognisable.
        if !self.reflexed {
            if let Some(view) = reflex(&text) {
                self.reflexed = true;
                self.intent(capital(view), true);
                if !self.open.iter().any(|v| v == view) {
                    self.open.push(view.into());
                    self.refresh();
                }
            }
        }
        if !done {
            return;
        }
        if self.reflexed {
            self.reflexed = false;
            let label = self.today.short();
            self.intent(format!("Today · {label}"), false);
            self.mark("");
            self.set_state(State::Done);
        } else {
            self.ask_model(text);
        }
    }

    fn ask_model(&mut self, utterance: String) {
        self.turn += 1;
        self.live.store(self.turn, Ordering::SeqCst);
        self.journal.begin(&utterance);
        self.set_state(State::Working);

        let (results, results_rx) = channel();
        self.results = Some(results);
        self.batch.clear();
        self.round_waiting = false;

        let mut tools = self.caps.tools();
        if let Some(list) = tools.as_array_mut() {
            list.push(json!({
                "name": "presence_intent",
                "description": "Show the person, in a few words, what you understood. Call it first with soft true, and again with soft false once the details are settled.",
                "input_schema": { "type": "object", "properties": { "text": { "type": "string" }, "soft": { "type": "boolean" } }, "required": ["text", "soft"], "additionalProperties": false },
            }));
        }
        let request = Request { context: self.context(&utterance), utterance, tools };
        let (model, inbox, live, turn) = (self.model.clone(), self.inbox.clone(), self.live.clone(), self.turn);
        std::thread::spawn(move || {
            let emit = |event| live.load(Ordering::SeqCst) == turn && inbox.send(Input::Model { turn, event }).is_ok();
            model.run(request, &emit, &results_rx);
        });
    }

    /// Everything the model would otherwise have to ask for: the date, what is on screen,
    /// and what is on any day that was mentioned. One round of calls is then usually enough.
    fn context(&mut self, utterance: &str) -> String {
        let mut out = format!("Today is {} ({}).\n\nOn screen:\n", self.today.long(), self.today.iso());
        let mut any = false;
        for id in self.stage.ids() {
            let node = self.stage.get(id).expect("listed ids exist");
            let prop = |key: &str| node.props.get(key).and_then(Value::as_str).unwrap_or("");
            if matches!(node.kind.as_str(), "event" | "task" | "mail") {
                any = true;
                let done = if node.props.get("done") == Some(&Value::Bool(true)) { " (done)" } else { "" };
                out += &format!("- {} [{id}]: {} {} {} {}{done}\n", node.kind, prop("time"), prop("from"), prop("title"), prop("meta"));
            }
        }
        if !any {
            out += "- nothing\n";
        }
        for day in mentioned(utterance, self.today).into_iter().filter(|d| *d != self.today) {
            out += &format!("\n{} ({}):\n", day.long(), day.iso());
            let events = self.caps.call("calendar.list", &json!({ "day": day.iso() })).ok().and_then(|o| o.result.as_array().cloned()).unwrap_or_default();
            for e in &events {
                let text = |key: &str| e.get(key).and_then(Value::as_str).unwrap_or("");
                out += &format!("- {} {} for {} minutes [{}]\n", text("time"), text("title"), e["minutes"], text("id"));
            }
            if events.is_empty() {
                out += "- nothing\n";
            }
        }
        out
    }

    /* ---- the model's side of a turn ---- */

    fn model_event(&mut self, event: ModelEvent) {
        match event {
            ModelEvent::Text(text) => (self.emit)(Event::Say { text }),
            ModelEvent::Failed(text) => (self.emit)(Event::Trouble { text }),
            ModelEvent::Call { id, verb, args } => {
                if self.caps.verb(&verb).is_some_and(|v| v.kind == Kind::Irreversible) {
                    self.hold(Pending { call_id: Some(id), verb, args });
                } else {
                    let outcome = self.exec(&verb, &args);
                    self.batch.push(result(id, outcome));
                }
            }
            ModelEvent::Round if self.pending.is_some() => self.round_waiting = true,
            ModelEvent::Round => self.flush(),
            ModelEvent::End => {
                self.results = None;
                self.commit();
                self.mark("");
                self.set_state(State::Done);
            }
        }
    }

    fn flush(&mut self) {
        if let Some(results) = &self.results {
            let _ = results.send(std::mem::take(&mut self.batch));
        }
    }

    /* ---- running verbs ---- */

    /// Runs one verb for the model or for a touch. Returns what to hand back and a line for the trace.
    fn exec(&mut self, verb: &str, args: &Value) -> Result<(Value, String), String> {
        if verb == "presence.intent" {
            let text = args.get("text").and_then(Value::as_str).ok_or("presence.intent needs text.")?.to_string();
            let soft = args.get("soft").and_then(Value::as_bool).unwrap_or(false);
            if !soft {
                self.journal.begin(&text);
            }
            self.intent(text, soft);
            return Ok((Value::Null, String::new()));
        }
        if let Some(op) = verb.strip_prefix("stage.") {
            return self.compose(op, args).map(|()| (Value::Null, String::new()));
        }

        let Some(spec) = self.caps.verb(verb) else {
            return Err(format!("There is no verb called {verb}."));
        };
        let (doing, kind) = (spec.doing, spec.kind);
        (self.emit)(Event::Trace { text: doing.into(), verb: Some(verb.into()), ms: None });
        let started = Instant::now();
        let outcome = self.caps.call(verb, args);
        let ms = Some(started.elapsed().as_secs_f64() * 1000.0);
        match outcome {
            Ok(done) => {
                if kind != Kind::Read {
                    let undo = done.undo.map(|(verb, args)| Action::Call { verb, args }).into_iter().collect();
                    self.journal.record(Action::Call { verb: verb.into(), args: args.clone() }, undo);
                    self.refresh();
                }
                (self.emit)(Event::Trace { text: done.summary.clone(), verb: Some(verb.into()), ms });
                Ok((done.result, done.summary))
            }
            Err(why) => {
                (self.emit)(Event::Trace { text: why.clone(), verb: Some(verb.into()), ms });
                Err(why)
            }
        }
    }

    /// The model composing the Stage by hand: stage.put, stage.set, stage.del.
    fn compose(&mut self, op: &str, args: &Value) -> Result<(), String> {
        let mut patch = args.clone();
        patch.as_object_mut().ok_or("A stage verb takes an object.")?.insert("op".into(), op.into());
        let patch: Patch = serde_json::from_value(patch).map_err(|e| format!("That is not a stage patch: {e}"))?;
        let undo = self.stage.apply(&patch).map_err(|e| e.to_string())?;
        self.journal.record(Action::Patch(patch.clone()), undo.into_iter().map(Action::Patch).collect());
        (self.emit)(Event::Patch { patch });
        Ok(())
    }

    /// Describes every open view again and sends the face only what changed.
    fn refresh(&mut self) {
        let mut patches = Vec::new();
        for view in &self.views {
            if self.open.iter().any(|name| name == view.name()) {
                patches.extend(self.stage.diff(&view.project(&mut self.caps)));
            }
        }
        for patch in patches {
            if self.stage.apply(&patch).is_ok() {
                (self.emit)(Event::Patch { patch });
            }
        }
    }

    fn touch(&mut self, verb: String, args: Value) {
        if self.caps.verb(&verb).is_some_and(|v| v.kind == Kind::Irreversible) {
            return self.hold(Pending { call_id: None, verb, args });
        }
        if let Ok((_, summary)) = self.exec(&verb, &args) {
            self.journal.begin(&summary);
        }
        self.commit();
    }

    /* ---- holds ---- */

    fn hold(&mut self, pending: Pending) {
        if let Some(hold) = self.caps.preview(&pending.verb, &pending.args) {
            (self.emit)(Event::Hold { hold });
        }
        self.pending = Some(pending);
        self.set_state(State::Hold);
    }

    fn answer(&mut self, yes: bool) {
        let Some(pending) = self.pending.take() else { return };
        (self.emit)(Event::Held { yes });
        let outcome = if yes {
            self.commit(); // what led here stays its own moment, and can still be pulled back
            self.set_state(State::Working);
            let outcome = self.exec(&pending.verb, &pending.args);
            if let Ok((_, summary)) = &outcome {
                self.journal.begin(summary);
                self.journal.lock();
            }
            self.commit();
            outcome
        } else {
            (self.emit)(Event::Trace { text: "Held back. Nothing was sent.".into(), verb: None, ms: None });
            Err("The person said not now.".into())
        };

        match pending.call_id {
            Some(id) if self.results.is_some() => {
                self.set_state(State::Working);
                self.batch.push(result(id, outcome));
                if std::mem::take(&mut self.round_waiting) {
                    self.flush();
                }
            }
            _ => self.set_state(if yes { State::Done } else { State::Idle }),
        }
    }

    /* ---- time ---- */

    fn travel(&mut self, back: bool) {
        self.cut();
        let Some((label, actions)) = (if back { self.journal.back() } else { self.journal.forward() }) else { return };
        for action in actions {
            match action {
                Action::Patch(patch) => {
                    if self.stage.apply(&patch).is_ok() {
                        (self.emit)(Event::Patch { patch });
                    }
                }
                Action::Call { verb, args } => {
                    let _ = self.caps.call(&verb, &args);
                }
            }
        }
        self.refresh();
        let text = format!("{}: {label}", if back { "Pulled back" } else { "Brought back" });
        (self.emit)(Event::Trace { text, verb: None, ms: None });
        (self.emit)(Event::Moments { list: self.journal.view(), total: self.journal.len() });
    }

    /// Stops whatever is in flight. What was already done stays done, as a moment of its own.
    fn cut(&mut self) {
        if self.state == State::Working || self.pending.is_some() {
            self.turn += 1;
            self.live.store(self.turn, Ordering::SeqCst);
            self.results = None; // the model's thread wakes, finds nobody listening, and ends
            self.batch.clear();
            self.round_waiting = false;
            if self.pending.take().is_some() {
                (self.emit)(Event::Held { yes: false });
            }
            self.commit();
            self.set_state(State::Idle);
        }
    }

    /* ---- small things ---- */

    fn commit(&mut self) {
        if self.journal.commit() {
            (self.emit)(Event::Moments { list: self.journal.view(), total: self.journal.len() });
        }
    }

    fn set_state(&mut self, state: State) {
        if self.state != state {
            self.state = state;
            (self.emit)(Event::State { state });
        }
    }

    fn intent(&mut self, text: String, soft: bool) {
        (self.emit)(Event::Intent { text, soft });
    }

    /// Lights up the thing on the Stage that the words seem to be about. Purely local.
    fn mark(&mut self, heard: &str) {
        let heard = heard.to_lowercase();
        let found = self.stage.ids().into_iter().find(|id| {
            let title = self.stage.get(id).and_then(|n| n.props.get("title")).and_then(Value::as_str).unwrap_or("");
            title.to_lowercase().split_whitespace().any(|word| word.len() >= 5 && heard.contains(word))
        });
        let found = found.map(String::from);
        if found != self.marked {
            self.marked = found.clone();
            (self.emit)(Event::Mark { id: found });
        }
    }
}

/// What a reply to a hold means: a plain yes, a plain no, or neither. Anything that is not
/// exactly one of the short phrases below is "neither", and neither never sends.
fn verdict(said: &str) -> Option<bool> {
    const YES: [&str; 12] = ["yes", "send", "send it", "send that", "yes send it", "ok", "okay", "ok send it", "go ahead", "do it", "sure", "yes please"];
    const NO: [&str; 13] = ["no", "not now", "dont", "dont send", "dont send it", "dont send that", "cancel", "stop", "nope", "no thanks", "leave it", "never mind", "put it away"];
    let words: String = said.to_lowercase().chars().filter(|c| c.is_alphanumeric() || c.is_whitespace()).collect();
    let phrase = words.split_whitespace().collect::<Vec<_>>().join(" ");
    if YES.contains(&phrase.as_str()) {
        Some(true)
    } else if NO.contains(&phrase.as_str()) {
        Some(false)
    } else {
        None
    }
}

fn result(id: String, outcome: Result<(Value, String), String>) -> ToolResult {
    match outcome {
        Ok((content, _)) => ToolResult { id, ok: true, content },
        Err(why) => ToolResult { id, ok: false, content: Value::String(why) },
    }
}

fn capital(s: &str) -> String {
    let mut chars = s.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}
