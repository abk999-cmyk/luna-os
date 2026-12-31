//! The session: one loop that hears commands from the face, runs verbs, keeps the journal,
//! and tells the face everything that happens as a stream of events.
//!
//! Everything arrives on one channel and is handled one at a time, so there are no locks
//! and nothing can happen "in between". The model runs on its own thread and talks to the
//! session through that same channel; cutting in simply stops listening to it.
//!
//! While the person is still talking, Luna guesses: it opens the day, sketches the move, and
//! may already have asked the model. Guesses only look. Nothing changes until the sentence
//! is finished, and every guess is checked against the whole sentence before it counts.

use crate::capability::{Kind, Preview, Registry};
use crate::caps::{calendar::Calendar, files::Files, mail::Mail, tasks::Tasks, web::Web, writing::Writing};
use crate::date::{Date, mentioned};
use crate::decide::{Ask, Decisions, Question, Rulebook, Tally};
use crate::journal::{Call, Journal, MomentView};
use crate::model::{Model, ModelEvent, Request, ToolResult};
use crate::reflex::{Act, Heard, Item, Setting, gist, understand};
use crate::stage::{Patch, Stage};
use crate::view::{self, agreement, read, text};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// What the face sends.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "c", rename_all = "snake_case")]
pub enum Command {
    /// What has been heard (or typed) so far. `done` marks the end of the sentence.
    /// `pointing` is the thing under the pointer, which is what "this" means.
    Hear {
        text: String,
        #[serde(default)]
        done: bool,
        #[serde(default)]
        pointing: Option<String>,
    },
    /// The key has gone down. Nothing has been heard yet.
    Listen,
    /// The answer to a hold.
    Answer { yes: bool },
    /// A direct touch: run this verb now, without the model.
    Touch { verb: String, #[serde(default)] args: Value },
    Back,
    Forward,
    /// Stop listening and stop whatever is in flight. A held draft stays held.
    Cancel,
    /// Put away the day. Looking is not a change, so this leaves no moment.
    Dismiss,
    /// Use this read-only copy of a calendar, and this date, in place of the made-up week.
    Calendar { today: String, events: Value },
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
    /// A small answer that needs no more room than a line. `soft` means it is still a guess.
    Glance { glance: Glance, soft: bool },
    /// The thing Luna takes to be meant.
    Mark { id: Option<String> },
    /// Luna's one-sentence reply.
    Say { text: String },
    /// A message being written: its words so far. A `Hold` with the finished message follows.
    Draft { text: String },
    /// Something went wrong, in words that say what to do next.
    Trouble { text: String },
    /// One line of the work trace. `ms` is how long the verb took, once it has finished.
    Trace { text: String, verb: Option<String>, ms: Option<f64> },
    Patch { patch: Patch },
    Moments { list: Vec<MomentView> },
    /// Luna has stopped and is waiting for a yes. `more` counts others waiting behind this one.
    Hold { hold: Preview, more: usize },
    Held { yes: bool },
}

/// "Dentist, Tue 12 Jan 14:30 → Fri 15 Jan 14:30, Brightsmile Dental not asked yet".
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Glance {
    pub title: String,
    pub from: String,
    pub to: Option<String>,
    pub note: Option<String>,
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

/// What is on the Stage.
#[derive(Debug, Clone, PartialEq)]
enum Showing {
    Day(Date),
    /// A page of a capability, by the capability's name and the page's own.
    Page(String, String),
}

/// A question already put to the model while the person was still talking.
struct Early {
    gist: Vec<String>,
    /// What the model has answered so far, kept back until the sentence is finished.
    kept: Vec<ModelEvent>,
}

pub struct Session {
    stage: Stage,
    caps: Registry,
    journal: Journal,
    decisions: Decisions,
    showing: Option<Showing>,
    /// What was there before this sentence, while a guess is showing instead.
    guessed_over: Option<Option<Showing>>,
    /// What "it" means: the last thing pointed at, named or changed.
    focus: Option<String>,
    /// The last few exchanges, so a follow-up makes sense to the model.
    history: VecDeque<(String, String)>,
    reply: String,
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
    label: Option<String>,
    early: Option<Early>,
    earlies: u32,
    early_at: Option<Instant>,
    /// Irreversible calls waiting for the person, the one on show first.
    holds: VecDeque<Call>,
    /// The draft on show has been asked to change and has not changed yet.
    redrafting: bool,
    /// The model has written a message in this turn.
    drafted: bool,
}

impl Session {
    /// A session over the made-up week, with no real account anywhere near it.
    pub fn demo(model: Arc<dyn Model>, emit: impl FnMut(Event) + Send + 'static) -> (Session, Receiver<Input>) {
        let (inbox, rx) = channel();
        let session = Session {
            stage: Stage::default(),
            caps: Registry::default().with(Calendar::demo()).with(Tasks::demo()).with(Mail::demo()).with(Writing::demo()).with(Files::demo()).with(Web::demo()),
            journal: Journal::default(),
            decisions: Decisions::new(Rulebook),
            showing: None,
            guessed_over: None,
            focus: None,
            history: VecDeque::new(),
            reply: String::new(),
            model,
            inbox,
            emit: Box::new(emit),
            today: Date::parse("2027-01-12").expect("a valid date"),
            state: State::Idle,
            turn: 0,
            live: Arc::new(AtomicU64::new(0)),
            results: None,
            batch: Vec::new(),
            label: None,
            early: None,
            earlies: 0,
            early_at: None,
            holds: VecDeque::new(),
            redrafting: false,
            drafted: false,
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
    /// How often the machine could decide by itself.
    pub fn tally(&self) -> Tally {
        self.decisions.tally
    }

    /// Runs until the face says quit or goes away.
    pub fn run(&mut self, rx: Receiver<Input>) {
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
            match rx.recv_timeout(Duration::from_secs(20)) {
                Ok(input) => self.handle(input),
                Err(_) => break,
            }
        }
    }

    pub fn handle(&mut self, input: Input) {
        match input {
            Input::Command(command) => self.command(command),
            Input::Model { turn, event } if turn == self.turn => match &mut self.early {
                Some(early) => early.kept.push(event),
                None => self.model_event(event),
            },
            Input::Model { .. } => {} // from a turn that was cut off
        }
    }

    fn command(&mut self, command: Command) {
        match command {
            Command::Hear { text, done, pointing } => self.hear(text, done, pointing),
            Command::Listen => {
                self.cut();
                self.unguess();
                self.set_state(State::Listening);
                self.model.warm();
            }
            Command::Answer { yes } => self.answer(yes),
            Command::Touch { verb, args } => self.touch(verb, args),
            Command::Back => self.back(),
            Command::Forward => self.forward(),
            Command::Cancel => {
                self.cut();
                self.unguess();
                self.rest(State::Idle);
            }
            Command::Dismiss => {
                self.cut();
                self.guessed_over = None;
                self.show(None);
                self.rest(State::Idle);
            }
            Command::Calendar { today, events } => {
                let loaded = Date::parse(&today).ok_or_else(|| "That is not a date.".to_string()).and_then(|day| self.caps.call("calendar.load", &json!({ "events": events })).map(|_| day));
                match loaded {
                    Ok(day) => {
                        self.show(None);
                        (self.today, self.focus, self.journal) = (day, None, Journal::default());
                        self.history.clear();
                        self.holds.clear();
                        (self.emit)(Event::Moments { list: Vec::new() });
                    }
                    Err(why) => (self.emit)(Event::Trouble { text: format!("I could not read that calendar. {why}") }),
                }
            }
            Command::Sync => {
                for patch in self.stage.rebuild() {
                    (self.emit)(Event::Patch { patch });
                }
                (self.emit)(Event::Moments { list: self.journal.view() });
                self.show_hold();
                (self.emit)(Event::State { state: self.state });
            }
            Command::Quit => {}
        }
    }

    /* ---- hearing ---- */

    fn hear(&mut self, heard: String, done: bool, pointing: Option<String>) {
        if self.state == State::Working {
            self.cut(); // barge in
        }
        if !done {
            self.set_state(State::Listening);
        }
        (self.emit)(Event::Heard { text: heard.clone(), done });
        if pointing.is_some() {
            self.focus = pointing;
        }

        if done && !self.holds.is_empty() {
            match self.decisions.ask(&Question { ask: Ask::HoldReply, heard: &heard, options: &["yes", "no", "edit"] }, true) {
                Some(0) => return self.answer(true),
                Some(1) => return self.answer(false),
                _ => {} // not a plain yes or no: a question, another request, or a change to the draft
            }
        }

        let items = self.items();
        let setting = Setting { today: self.today, items: &items, focus: self.focus.as_deref() };
        let understood = understand(&heard, &setting, &mut self.decisions, done);
        self.mark(&heard, &items, &understood);
        if done { self.finish(heard, understood) } else { self.guess(&heard, &understood) }
    }

    /// Everything a sentence could be about.
    fn items(&mut self) -> Vec<Item> {
        let mut items = Vec::new();
        for (verb, is_task) in [("calendar.all", false), ("tasks.list", true)] {
            for item in read(&mut self.caps, verb, json!({})) {
                items.push(Item { id: text(&item, "id").into(), title: text(&item, "title").into(), is_task });
            }
        }
        items
    }

    /// Lights up what the words are about, and remembers it as what "it" means.
    fn mark(&mut self, heard: &str, items: &[Item], understood: &Heard) {
        let titles: Vec<&str> = items.iter().map(|i| i.title.as_str()).collect();
        let found = match &understood.act {
            Some(Act::Move { id, .. } | Act::Tick(id) | Act::When(id)) => Some(id.clone()),
            _ => self.decisions.ask(&Question { ask: Ask::WhichItem, heard, options: &titles }, false).map(|i| items[i].id.clone()),
        };
        (self.emit)(Event::Mark { id: found.clone() });
        if found.is_some() {
            self.focus = found;
        }
    }

    /// Half a sentence: show where it seems to be going, change nothing.
    fn guess(&mut self, heard: &str, understood: &Heard) {
        match &understood.act {
            Some(Act::Day(day)) => {
                self.guessed_over.get_or_insert(self.showing.clone());
                self.show(Some(Showing::Day(*day)));
            }
            Some(Act::Move { id, day, time }) => {
                if let Some((_, glance)) = self.plan(id, *day, time.as_deref()) {
                    (self.emit)(Event::Glance { glance, soft: true });
                }
            }
            _ => {}
        }

        // Ask the model early, a few times a sentence at most, and never about a word or two.
        let gist = gist(heard);
        let worth_it = !understood.rest.is_empty() && gist.len() >= 3;
        let news = self.early.as_ref().is_none_or(|e| e.gist != gist);
        let paced = self.early_at.is_none_or(|at| at.elapsed() >= Duration::from_millis(350));
        if worth_it && news && paced && self.earlies < 4 && self.holds.is_empty() {
            self.earlies += 1;
            self.early_at = Some(Instant::now());
            self.ask_model(heard, understood);
            self.early = Some(Early { gist, kept: Vec::new() });
        }
    }

    /// The whole sentence is in. Guesses that do not fit it are dropped; then Luna acts.
    fn finish(&mut self, heard: String, mut understood: Heard) {
        (self.earlies, self.early_at) = (0, None);
        if matches!(understood.act, Some(Act::Move { .. })) && !self.holds.is_empty() && understood.rest.is_empty() {
            understood.rest = "change the waiting message to match".into();
        }
        let early = self.early.take().filter(|e| e.gist == gist(&heard) && !understood.rest.is_empty());
        if early.is_none() {
            self.cut();
            if !understood.rest.is_empty() {
                self.ask_model(&heard, &understood); // before the act, so both see the same calendar
            }
        }
        if !matches!(understood.act, Some(Act::Day(_))) {
            self.unguess();
        }
        self.guessed_over = None;

        match understood.act {
            Some(Act::Undo) => return self.back(),
            Some(Act::Day(day)) => self.show(Some(Showing::Day(day))),
            Some(Act::When(id)) => {
                if let Some((plan, glance)) = self.plan(&id, None, None) {
                    let glance = Glance { to: None, note: Some(text(&plan, "place").into()).filter(|p: &String| !p.is_empty()), ..glance };
                    (self.emit)(Event::Glance { glance, soft: false });
                }
            }
            Some(Act::Move { id, day, time }) => {
                if let Some((plan, glance)) = self.plan(&id, day, time.as_deref()) {
                    let args = json!({ "id": id, "day": plan["day"], "time": plan["time"] });
                    if self.act("calendar.move", args) {
                        (self.emit)(Event::Glance { glance, soft: false });
                    }
                } else if understood.rest.is_empty() {
                    (self.emit)(Event::Trouble { text: "That day has no free slot. Name a time and I will use it.".into() });
                }
            }
            Some(Act::Tick(id)) => {
                if self.act("tasks.set_done", json!({ "id": id, "done": true })) {
                    let title = task_title(&mut self.caps, &id);
                    self.line(title, "Done");
                }
            }
            None => {}
        }

        if understood.rest.is_empty() {
            self.remember(heard, "done".into());
            return self.rest(State::Done);
        }
        self.remember(heard, "still working on it".into());
        self.redrafting = !self.holds.is_empty();
        self.set_state(State::Working);
        for event in early.map(|e| e.kept).unwrap_or_default() {
            self.model_event(event);
        }
    }

    /// Where a move would land, and how to show it. Nothing is changed.
    fn plan(&mut self, id: &str, day: Option<Date>, time: Option<&str>) -> Option<(Value, Glance)> {
        let plan = self.caps.call("calendar.plan", &json!({ "id": id, "day": day.map(Date::iso), "time": time })).ok()?.result;
        let when = |day: &str, time: &str| Some(format!("{} {}", Date::parse(text(&plan, day))?.short(), text(&plan, time)));
        let note = match (plan["clash"].as_str(), plan["with"].as_str()) {
            (Some(clash), _) => Some(format!("Overlaps {clash}")),
            (_, Some(who)) => Some(agreement(&json!({ "who": who, "asked": false }))),
            _ => None,
        };
        let glance = Glance { title: text(&plan, "title").into(), from: when("from_day", "from_time")?, to: when("day", "time"), note };
        Some((plan, glance))
    }

    /* ---- asking the model ---- */

    fn ask_model(&mut self, utterance: &str, understood: &Heard) {
        self.turn += 1;
        self.live.store(self.turn, Ordering::SeqCst);
        let (results, results_rx) = channel();
        self.results = Some(results);
        self.batch.clear();
        self.reply.clear();
        self.label = None;
        self.drafted = false;

        let request = Request { context: self.context(utterance, understood), utterance: utterance.into(), tools: self.caps.tools() };
        let (model, inbox, live, turn) = (self.model.clone(), self.inbox.clone(), self.live.clone(), self.turn);
        std::thread::spawn(move || {
            let emit = |event| live.load(Ordering::SeqCst) == turn && inbox.send(Input::Model { turn, event }).is_ok();
            model.run(request, &emit, &results_rx);
        });
    }

    /// Everything the model would otherwise have to ask for, and nothing it does not need:
    /// today, any day that was mentioned, what "it" is, what was just said, and what Luna is
    /// already doing about it.
    fn context(&mut self, utterance: &str, understood: &Heard) -> String {
        let mut out = format!("Today is {} ({}).\n", self.today.long(), self.today.iso());
        let mut days = vec![self.today];
        if let Some(Showing::Day(day)) = &self.showing {
            days.push(*day);
        }
        days.extend(mentioned(utterance, self.today));
        let mut shown: Vec<Date> = Vec::new();
        for day in days {
            if shown.contains(&day) {
                continue;
            }
            shown.push(day);
            out += &format!("\n{} ({}):\n", day.long(), day.iso());
            for e in read(&mut self.caps, "calendar.list", json!({ "day": day.iso() })) {
                let with = e["with"].as_str().map(|w| format!(", with {w}")).unwrap_or_default();
                out += &format!("- {} {}, {} minutes{with} [{}]\n", text(&e, "time"), text(&e, "title"), e["minutes"], text(&e, "id"));
            }
        }
        if let Some(Showing::Page(cap, name)) = &self.showing {
            if let Some(page) = self.caps.page(cap, name) {
                out += &format!("\nOn screen, from {cap} ({name}); \"this\" most likely means it:\n{}\n", page.words());
            }
        }
        out += "\nTasks:\n";
        for t in read(&mut self.caps, "tasks.list", json!({})) {
            out += &format!("- {}{} [{}]\n", text(&t, "title"), if t["done"] == true { " (done)" } else { "" }, text(&t, "id"));
        }
        out += "\nWaiting for a reply:\n";
        for m in read(&mut self.caps, "mail.needs_reply", json!({})) {
            out += &format!("- {}: {} [{}]\n", text(&m, "from"), text(&m, "subject"), text(&m, "id"));
        }
        if !self.history.is_empty() {
            out += "\nJust before this:\n";
            for (said, reply) in &self.history {
                out += &format!("- They said \"{said}\". Luna: {reply}\n");
            }
        }
        if let Some(focus) = &self.focus {
            out += &format!("\n\"It\" most likely means [{focus}].\n");
        }
        if let Some(draft) = self.holds.front() {
            out += &format!("\nThis message is written and waiting for their yes. It has not been sent: {}\n", draft.args);
        }
        if let Some(Act::Move { id, day, time }) = &understood.act {
            if let Some((plan, glance)) = self.plan(id, *day, time.as_deref()) {
                let who = plan["with"].as_str().map(|w| format!(" {w} is involved and has not been told or asked.")).unwrap_or_default();
                out += &format!("\nAlready done, do not repeat: {} moved from {} to {}.{who}\nReply with only the tool calls for what is left, which is: \"{}\".\n", glance.title, glance.from, glance.to.unwrap_or_default(), understood.rest);
            }
        }
        out
    }

    fn model_event(&mut self, event: ModelEvent) {
        match event {
            ModelEvent::Text(text) => {
                self.reply += &text;
                (self.emit)(Event::Say { text });
            }
            ModelEvent::Failed(text) => (self.emit)(Event::Trouble { text }),
            ModelEvent::Writing { verb, json } => {
                if let Some(text) = self.caps.verb(&verb).and_then(|v| v.streams).and_then(|field| so_far(&json, field)) {
                    (self.emit)(Event::Draft { text });
                }
            }
            ModelEvent::Call { id, verb, args } => {
                if self.caps.verb(&verb).is_some_and(|v| v.kind == Kind::Irreversible) {
                    self.drafted = true;
                    if std::mem::take(&mut self.redrafting) {
                        self.holds.pop_front(); // this is the new version of the draft on show
                        self.holds.push_front(Call { verb, args });
                    } else {
                        self.holds.push_back(Call { verb, args });
                    }
                    self.show_hold();
                } else {
                    let outcome = self.exec(&verb, &args);
                    if let Some(item) = args.get("id").and_then(Value::as_str) {
                        self.focus = Some(item.into());
                    }
                    self.batch.push(match outcome {
                        Ok((content, _)) => ToolResult { id, ok: true, content },
                        Err(why) => ToolResult { id, ok: false, content: Value::String(why) },
                    });
                }
            }
            // With a message waiting, the rest is between Luna and the person: no need to go back to the model.
            ModelEvent::Round if self.drafted => self.end_turn(),
            ModelEvent::Round => {
                if let Some(results) = &self.results {
                    let _ = results.send(std::mem::take(&mut self.batch));
                }
            }
            ModelEvent::End => self.end_turn(),
        }
    }

    fn end_turn(&mut self) {
        self.cut();
        let reply = std::mem::take(&mut self.reply);
        if !reply.is_empty() {
            self.redrafting = false; // it answered in words instead, so the draft stands as it is
        }
        let reply = if self.drafted { "wrote a message and is waiting for a yes".into() } else if reply.is_empty() { "done".into() } else { reply };
        if let Some((_, last)) = self.history.back_mut() {
            *last = reply;
        }
        self.rest(State::Done);
    }

    fn remember(&mut self, said: String, reply: String) {
        self.history.push_back((said, reply));
        if self.history.len() > 3 {
            self.history.pop_front();
        }
    }

    /* ---- doing ---- */

    /// Runs one verb. Returns what to hand back to the model and a line for the trace.
    fn exec(&mut self, verb: &str, args: &Value) -> Result<(Value, String), String> {
        let Some(spec) = self.caps.verb(verb) else {
            return Err(format!("There is no verb called {verb}."));
        };
        let (doing, kind) = (spec.doing, spec.kind);
        (self.emit)(Event::Trace { text: doing.into(), verb: Some(verb.into()), ms: None });
        let started = Instant::now();
        let outcome = self.caps.call(verb, args);
        let ms = Some(started.elapsed().as_secs_f64() * 1000.0);
        let line = match &outcome {
            Ok(done) => done.summary.clone(),
            Err(why) => why.clone(),
        };
        (self.emit)(Event::Trace { text: line, verb: Some(verb.into()), ms });
        let done = outcome?;
        let shows = done.shows.and_then(|page| Some(Showing::Page(verb.split('.').next()?.into(), page)));
        if kind != Kind::Read {
            let undo = done.undo.map(|(verb, args)| Call { verb, args }).into_iter().collect();
            self.journal.record(Call { verb: verb.into(), args: args.clone() }, undo);
            self.label = Some(done.summary.clone());
        }
        if shows.is_some() {
            self.showing = shows;
        }
        self.refresh();
        Ok((done.result, done.summary))
    }

    /// Runs one verb as a moment of its own.
    fn act(&mut self, verb: &str, args: Value) -> bool {
        let ok = match self.exec(verb, &args) {
            Ok(_) => true,
            Err(why) => {
                (self.emit)(Event::Trouble { text: why });
                false
            }
        };
        self.commit(false);
        ok
    }

    fn touch(&mut self, verb: String, args: Value) {
        if self.caps.verb(&verb).is_some_and(|v| v.kind == Kind::Irreversible) {
            self.holds.push_back(Call { verb, args });
            self.show_hold();
            return self.rest(State::Hold);
        }
        if let Some(item) = args.get("id").and_then(Value::as_str) {
            self.focus = Some(item.into());
        }
        self.act(&verb, args);
    }

    fn commit(&mut self, sent: bool) {
        let label = self.label.take().unwrap_or_else(|| "Change".into());
        if self.journal.commit(&label, sent) {
            (self.emit)(Event::Moments { list: self.journal.view() });
        }
    }

    /* ---- holds ---- */

    fn show_hold(&mut self) {
        let shown = self.holds.front().and_then(|call| self.caps.preview(&call.verb, &call.args));
        if let Some(hold) = shown {
            (self.emit)(Event::Hold { hold, more: self.holds.len() - 1 });
        }
    }

    fn answer(&mut self, yes: bool) {
        self.cut();
        if yes && std::mem::take(&mut self.redrafting) {
            // They asked for a change that never arrived. Do not send the old words on a yes meant for new ones.
            (self.emit)(Event::Trouble { text: "The message has not changed yet. Say “send it” again to send it as it is.".into() });
            self.show_hold();
            return self.rest(State::Hold);
        }
        let Some(call) = self.holds.pop_front() else { return };
        self.redrafting = false;
        (self.emit)(Event::Held { yes });
        if yes {
            let to = text(&call.args, "to").to_string();
            let practice = self.caps.preview(&call.verb, &call.args).is_some_and(|p| p.practice);
            match self.exec(&call.verb, &call.args) {
                Ok((_, summary)) => {
                    self.commit(true);
                    let _ = self.caps.call("calendar.asked", &json!({ "who": to }));
                    self.refresh();
                    self.line(summary.clone(), if practice { "practice only" } else { "gone" });
                    self.remember("send it".into(), summary);
                }
                Err(why) => (self.emit)(Event::Trouble { text: why }),
            }
        } else {
            (self.emit)(Event::Trace { text: "Put away. Nothing was sent.".into(), verb: None, ms: None });
            self.remember("not now".into(), "put the message away unsent".into());
        }
        self.show_hold(); // the next one, if any
        self.rest(State::Done);
    }

    /* ---- time ---- */

    fn back(&mut self) {
        self.cut();
        while self.holds.pop_front().is_some() {
            (self.emit)(Event::Held { yes: false }); // a message about a change that is going away goes with it
        }
        let Some(pulled) = self.journal.back() else { return self.rest(State::Idle) };
        self.replay(&pulled.undo);
        self.told("Undone", pulled.label);
        // Something already sent cannot be pulled back, so offer to put it right.
        if let Some(sent) = pulled.out_of_date {
            if let Some(args) = self.caps.correction(&sent.verb, &sent.args) {
                self.holds.push_back(Call { verb: sent.verb, args });
                self.show_hold();
            }
        }
        self.rest(State::Done);
    }

    fn forward(&mut self) {
        self.cut();
        if let Some((label, calls)) = self.journal.forward() {
            self.replay(&calls);
            self.told("Done again", label);
        }
        self.rest(State::Done);
    }

    fn replay(&mut self, calls: &[Call]) {
        for call in calls {
            let _ = self.caps.call(&call.verb, &call.args);
        }
        self.refresh();
    }

    fn told(&mut self, word: &str, label: String) {
        let line = format!("{word}: {label}");
        self.line(label, word);
        (self.emit)(Event::Trace { text: line.clone(), verb: None, ms: None });
        (self.emit)(Event::Moments { list: self.journal.view() });
        self.remember("undo or redo".into(), line);
    }

    /// The smallest answer: a thing and one word about it.
    fn line(&mut self, title: String, word: &str) {
        (self.emit)(Event::Glance { glance: Glance { title, from: word.into(), to: None, note: None }, soft: false });
    }

    /* ---- stopping and resting ---- */

    /// Stops the model if it is running. What it already changed stays, as a moment of its own.
    fn cut(&mut self) {
        self.turn += 1;
        self.live.store(self.turn, Ordering::SeqCst);
        self.results = None; // the model's thread wakes, finds nobody listening, and ends
        self.batch.clear();
        self.early = None;
        self.commit(false);
    }

    /// Takes down a guess and puts back what was there before the sentence began.
    fn unguess(&mut self) {
        (self.earlies, self.early_at) = (0, None);
        if let Some(before) = self.guessed_over.take() {
            self.show(before);
        }
    }

    /// Settles into a state; if a message is waiting for a yes, that is always the state.
    fn rest(&mut self, state: State) {
        self.set_state(if self.holds.is_empty() { state } else { State::Hold });
    }

    fn set_state(&mut self, state: State) {
        if self.state != state {
            self.state = state;
            (self.emit)(Event::State { state });
        }
    }

    /* ---- the Stage ---- */

    fn show(&mut self, showing: Option<Showing>) {
        if self.showing != showing {
            self.showing = showing;
            self.refresh();
        }
    }

    /// Describes what is showing again and sends the face only what changed.
    fn refresh(&mut self) {
        let want = match &self.showing {
            Some(Showing::Day(day)) => Some(view::day(*day, self.today, &mut self.caps)),
            Some(Showing::Page(cap, name)) => self.caps.page(cap, name),
            None => None,
        };
        if want.is_none() {
            self.showing = None; // a page whose subject is gone goes with it
        }
        // one thing at a time: whatever else was there makes way first
        let keep = want.as_ref().map(|t| t.id.as_str());
        let mut patches: Vec<Patch> = [view::DAY, view::PAGE].into_iter().filter(|id| Some(*id) != keep && self.stage.get(id).is_some()).map(|id| Patch::Del { id: id.into() }).collect();
        patches.extend(want.iter().flat_map(|tree| self.stage.diff(tree)));
        for patch in patches {
            if self.stage.apply(&patch).is_ok() {
                (self.emit)(Event::Patch { patch });
            }
        }
    }
}

fn task_title(caps: &mut Registry, id: &str) -> String {
    read(caps, "tasks.list", json!({})).iter().find(|t| t["id"] == id).map(|t| text(t, "title").to_string()).unwrap_or_default()
}

/// The text of one field in JSON that is still being written.
fn so_far(json: &str, field: &str) -> Option<String> {
    let start = json.find(&format!("\"{field}\""))? + field.len() + 2;
    let value = json[start..].trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    let mut end = value.len();
    let mut escaped = false;
    for (i, c) in value.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => {
                end = i;
                break;
            }
            _ => {}
        }
    }
    // an escape cut in half at the end is dropped until the rest of it arrives
    let text = &value[..end];
    (0..=6).filter_map(|cut| text.get(..text.len().checked_sub(cut)?)).find_map(|t| serde_json::from_str(&format!("\"{t}\"")).ok())
}

#[cfg(test)]
mod tests {
    use super::so_far;

    #[test]
    fn reads_a_message_while_it_is_being_written() {
        assert_eq!(so_far(r#"{"to":"Maya","bo"#, "body"), None);
        assert_eq!(so_far(r#"{"to":"Maya","body": "Hello,\n\nCould w"#, "body").as_deref(), Some("Hello,\n\nCould w"));
        assert_eq!(so_far(r#"{"body":"It\u20"#, "body").as_deref(), Some("It"), "half an escape waits");
        assert_eq!(so_far(r#"{"body":"Say \"hi\"","to":"x"}"#, "body").as_deref(), Some("Say \"hi\""));
    }
}
