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
use crate::decide::{Ask, Decisions, Question, Rulebook, Tally, words};
use crate::journal::{Call, Journal, MomentView};
use crate::model::{Model, ModelEvent, Request, ToolResult};
use crate::reflex::{Act, Heard, Item, Setting, understand, worth_asking};
use crate::stage::{Patch, Stage};
use crate::view::{self, agreement, read, text};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant, SystemTime};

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
    /// The answer to a hold. With the `number` of the message it is about, it counts only while
    /// that message is the one on show.
    Answer { yes: bool, #[serde(default)] number: Option<u64> },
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
    /// Something being written: its words so far. It ends with a `Hold`, or with `Undrafted`.
    Draft { text: String },
    /// Take the words of the `Draft` down: they are on a page now, or will never be finished.
    Undrafted,
    /// Something went wrong, in words that say what to do next.
    Trouble { text: String },
    /// One line of the work trace. `ms` is how long the verb took, once it has finished.
    Trace { text: String, verb: Option<String>, ms: Option<f64> },
    Patch { patch: Patch },
    Moments { list: Vec<MomentView> },
    /// Luna has stopped and is waiting for a yes. `number` is for this exact message, and new
    /// words get a new one. `more` counts others waiting behind it.
    Hold { number: u64, hold: Preview, more: usize },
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

/// An irreversible call waiting for the person.
struct Held {
    number: u64,
    call: Call,
    /// For a message that puts right an undone moment: that moment.
    corrects: Option<u64>,
}

/// Goes back to the model with the result of anything it put on the screen.
const ON_SCREEN: &str = "The person can already see this. If nothing they asked for is left to do, end now without writing a word.";

/// What Luna has made of the sentence being spoken. All of it is dropped if the sentence is.
#[derive(Default)]
struct Sentence {
    /// The last thing pointed at.
    pointed: Option<String>,
    /// What was showing before, while a guess is showing instead.
    guessed_over: Option<Option<Showing>>,
    early: Option<Early>,
    earlies: u32,
    early_at: Option<Instant>,
}

/// A question already put to the model while the person was still talking.
struct Early {
    asked: Asked,
    /// What the model has answered so far, kept back until the sentence is finished.
    kept: Vec<ModelEvent>,
}

/// Everything an answer from the model rests on: every word, what was understood, and what
/// "it" meant.
type Asked = (Vec<String>, Heard, Option<String>);

pub struct Session {
    stage: Stage,
    caps: Registry,
    journal: Journal,
    decisions: Decisions,
    showing: Option<Showing>,
    sentence: Sentence,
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
    /// Messages waiting for the person, the one on show first.
    holds: VecDeque<Held>,
    /// How many messages there have been, which numbers the next one.
    held: u64,
    /// Something was asked of Luna, or said by it, since the message on show went up. A yes or
    /// a no may then be about that, or meant for new words that never came.
    overtaken: bool,
    /// How many messages the model has written in this turn.
    written: usize,
    /// The last thing the model did put its result on the screen.
    just_shown: bool,
    /// The `Draft` the face is showing.
    draft: Option<String>,
}

impl Session {
    /// A session over the made-up week, with no real account anywhere near it. The week always
    /// begins on the same day, so that tests and recordings do.
    pub fn demo(model: Arc<dyn Model>, emit: impl FnMut(Event) + Send + 'static) -> (Session, Receiver<Input>) {
        Session::demo_for(model, Date::parse("2027-01-12").expect("a valid date"), None, emit)
    }

    /// The same, beginning on a day of your choosing, with messages signed by `name`.
    pub fn demo_for(model: Arc<dyn Model>, today: Date, name: Option<String>, emit: impl FnMut(Event) + Send + 'static) -> (Session, Receiver<Input>) {
        let (inbox, rx) = channel();
        let session = Session {
            stage: Stage::default(),
            caps: Registry::default().with(Calendar::demo(today)).with(Tasks::demo(today)).with(Mail::demo(name)).with(Writing::demo()).with(Files::demo()).with(Web::demo()),
            journal: Journal::default(),
            decisions: Decisions::new(Rulebook),
            showing: None,
            sentence: Sentence::default(),
            focus: None,
            history: VecDeque::new(),
            reply: String::new(),
            model,
            inbox,
            emit: Box::new(emit),
            today,
            state: State::Idle,
            turn: 0,
            live: Arc::new(AtomicU64::new(0)),
            results: None,
            batch: Vec::new(),
            label: None,
            holds: VecDeque::new(),
            held: 0,
            overtaken: false,
            written: 0,
            just_shown: false,
            draft: None,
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

    /// Has the model ready before the first sentence, and again twice a day for as long as Luna
    /// stays open. The clock on the wall is read, because a Mac that sleeps stops the other one.
    fn keep_prepared(&self) {
        let (model, tools) = (self.model.clone(), self.caps.tools());
        std::thread::spawn(move || {
            loop {
                let last = SystemTime::now();
                model.prepare(&tools);
                while last.elapsed().is_ok_and(|gone| gone < Duration::from_secs(12 * 3600)) {
                    std::thread::sleep(Duration::from_secs(300));
                }
            }
        });
    }

    /// The same, once, for a caller that waits for it.
    pub fn prepare(&self) {
        self.model.prepare(&self.caps.tools());
    }

    /// Runs until the face says quit or goes away.
    pub fn run(&mut self, rx: Receiver<Input>) {
        self.keep_prepared();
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
            Input::Model { turn, event } if turn == self.turn => match &mut self.sentence.early {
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
            Command::Answer { yes, number } => self.answer(yes, number),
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
                self.sentence = Sentence::default();
                self.show(None);
                self.rest(State::Idle);
            }
            Command::Calendar { today, events } => {
                let loaded = Date::parse(&today).ok_or_else(|| "That is not a date.".to_string()).and_then(|day| self.caps.call("calendar.load", &json!({ "events": events })).map(|_| day));
                match loaded {
                    Ok(day) => {
                        self.cut();
                        self.sentence = Sentence::default();
                        self.drop_holds(|_| true); // they were about the calendar that is gone
                        for made_up in ["tasks.clear", "mail.clear"] {
                            let _ = self.caps.call(made_up, &json!({})); // a real day has nothing invented in it
                        }
                        self.show(None);
                        (self.today, self.focus, self.journal) = (day, None, Journal::default());
                        self.history.clear();
                        (self.emit)(Event::Moments { list: Vec::new() });
                        self.rest(State::Idle);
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
            self.sentence.pointed = pointing;
        }

        if done && !self.holds.is_empty() {
            // anything but a plain yes or no is a question, another request, or a change to the draft
            if let Some(reply @ (0 | 1)) = self.decisions.ask(&Question { ask: Ask::HoldReply, heard: &heard, options: &["yes", "no", "edit"] }, true) {
                self.unguess();
                return if self.overtaken { self.still_waiting() } else { self.answer(reply == 0, None) };
            }
        }

        let items = self.items();
        let focus = self.sentence.pointed.clone().or_else(|| self.focus.clone());
        let setting = Setting { today: self.today, items: &items, focus: focus.as_deref() };
        let understood = understand(&heard, &setting, &mut self.decisions, done);
        let focus = self.mark(&heard, &items, &understood).or(focus);
        if done {
            self.focus = focus;
            self.finish(heard, understood);
        } else {
            self.guess(&heard, understood, focus);
        }
    }

    /// Everything a sentence could be about.
    fn items(&mut self) -> Vec<Item> {
        let mut items = Vec::new();
        for verb in ["calendar.all", "tasks.list"] {
            for item in read(&mut self.caps, verb, json!({})) {
                let hour = text(&item, "time").split(':').next().and_then(|h| h.parse().ok());
                items.push(Item { id: text(&item, "id").into(), title: text(&item, "title").into(), at: Date::parse(text(&item, "day")).zip(hour) });
            }
        }
        items
    }

    /// Lights up what the words are about, and returns it: it is what "it" means from here on.
    fn mark(&mut self, heard: &str, items: &[Item], understood: &Heard) -> Option<String> {
        let titles: Vec<&str> = items.iter().map(|i| i.title.as_str()).collect();
        let found = match &understood.act {
            Some(Act::Move { id, .. } | Act::Tick(id) | Act::When(id)) => Some(id.clone()),
            _ => self.decisions.ask(&Question { ask: Ask::WhichItem, heard, options: &titles }, false).map(|i| items[i].id.clone()),
        };
        (self.emit)(Event::Mark { id: found.clone() });
        found
    }

    /// Half a sentence: show where it seems to be going, change nothing.
    fn guess(&mut self, heard: &str, understood: Heard, focus: Option<String>) {
        match &understood.act {
            Some(Act::Day(day)) => {
                self.sentence.guessed_over.get_or_insert(self.showing.clone());
                self.show(Some(Showing::Day(*day)));
            }
            Some(Act::Move { id, day, time }) => {
                if let Some((_, glance)) = self.plan(id, *day, time.as_deref()) {
                    (self.emit)(Event::Glance { glance, soft: true });
                }
            }
            _ => {}
        }

        // Ask the model early, but never about a word or two, and twice a sentence at most: each
        // request may lead to searches that cost money.
        let worth_it = !understood.rest.is_empty() && worth_asking(heard);
        let paced = self.sentence.early_at.is_none_or(|at| at.elapsed() >= Duration::from_millis(350));
        let asked: Asked = (words(heard), understood, focus);
        let news = self.sentence.early.as_ref().is_none_or(|e| e.asked != asked);
        if worth_it && news && paced && self.sentence.earlies < 2 && self.holds.is_empty() {
            self.sentence.earlies += 1;
            self.sentence.early_at = Some(Instant::now());
            self.ask_model(heard, &asked.1, asked.2.as_deref());
            self.sentence.early = Some(Early { asked, kept: Vec::new() });
        }
    }

    /// The whole sentence is in. Guesses that do not fit it are dropped; then Luna acts.
    fn finish(&mut self, heard: String, mut understood: Heard) {
        let sentence = std::mem::take(&mut self.sentence);
        let asked: Asked = (words(&heard), understood.clone(), self.focus.clone());
        let early = sentence.early.filter(|e| e.asked == asked && !understood.rest.is_empty());
        if matches!(understood.act, Some(Act::Move { .. })) && !self.holds.is_empty() && understood.rest.is_empty() {
            understood.rest = "change the waiting message to match".into();
        }
        if early.is_none() {
            self.cut();
            if !understood.rest.is_empty() {
                let focus = self.focus.clone();
                self.ask_model(&heard, &understood, focus.as_deref()); // before the act, so both see the same calendar
            }
        }
        if let Some(before) = sentence.guessed_over.filter(|_| !matches!(understood.act, Some(Act::Day(_)))) {
            self.show(before);
        }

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
        self.overtaken = !self.holds.is_empty();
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

    fn ask_model(&mut self, utterance: &str, understood: &Heard, focus: Option<&str>) {
        self.turn += 1;
        self.live.store(self.turn, Ordering::SeqCst);
        let (results, results_rx) = channel();
        self.results = Some(results);
        self.batch.clear();
        self.reply.clear();
        self.label = None;
        self.written = 0;
        self.just_shown = false;

        let request = Request { context: self.context(utterance, understood, focus), utterance: utterance.into(), tools: self.caps.tools() };
        let (model, inbox, live, turn) = (self.model.clone(), self.inbox.clone(), self.live.clone(), self.turn);
        std::thread::spawn(move || {
            let emit = |event| live.load(Ordering::SeqCst) == turn && inbox.send(Input::Model { turn, event }).is_ok();
            model.run(request, &emit, &results_rx);
        });
    }

    /// Everything the model would otherwise have to ask for, and nothing it does not need:
    /// today, any day that was mentioned, what "it" is, what was just said, and what Luna is
    /// already doing about it.
    fn context(&mut self, utterance: &str, understood: &Heard, focus: Option<&str>) -> String {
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
        if let Some(focus) = focus {
            out += &format!("\n\"It\" most likely means [{focus}].\n");
        }
        if let Some(draft) = self.holds.front() {
            out += &format!("\nThis message is written and waiting for their yes. It has not been sent: {}\n", draft.call.args);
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
                if self.just_shown && self.adds_nothing(&text) {
                    return;
                }
                self.overtaken = !self.holds.is_empty();
                (self.emit)(Event::Say { text });
            }
            ModelEvent::Failed(text) => (self.emit)(Event::Trouble { text }),
            ModelEvent::Writing { verb, json } => {
                if let Some(text) = self.caps.verb(&verb).and_then(|v| v.streams).and_then(|field| so_far(&json, field)) {
                    if self.draft.as_ref() != Some(&text) {
                        (self.emit)(Event::Draft { text: text.clone() });
                    }
                    self.draft = Some(text);
                }
            }
            ModelEvent::Call { id, verb, args } => {
                let offered = self.caps.verb(&verb).filter(|v| !v.hidden).map(|v| v.kind);
                if offered == Some(Kind::Irreversible) {
                    self.hold_written(Call { verb, args });
                } else {
                    let outcome = if offered.is_some() { self.exec(&verb, &args) } else { Err(format!("There is no verb called {verb}.")) };
                    self.just_shown = outcome.is_ok() && (offered == Some(Kind::Change) || verb == "web.show");
                    self.batch.push(match outcome {
                        Ok((content, _)) if self.just_shown => ToolResult { id, ok: true, content: json!({ "result": content, "note": ON_SCREEN }) },
                        Ok((content, _)) => ToolResult { id, ok: true, content },
                        Err(why) => ToolResult { id, ok: false, content: Value::String(why) },
                    });
                }
            }
            // With a message waiting, the rest is between Luna and the person: no need to go back to the model.
            ModelEvent::Round if self.written > 0 => self.end_turn(),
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
        let reply = if self.written > 0 { "wrote a message and is waiting for a yes".into() } else if reply.is_empty() { "done".into() } else { reply };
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
        if let Some(id) = args.get("id").and_then(Value::as_str) {
            self.focus = Some(id.into());
        }
        if kind != Kind::Read {
            let undo = done.undo.map(|(verb, args)| Call { verb, args }).into_iter().collect();
            self.journal.record(Call { verb: verb.into(), args: args.clone() }, undo);
            self.label = Some(done.summary.clone());
            self.focus = done.shows.clone().or(self.focus.take()); // "it" is now the page that changed
        }
        let page = done.shows.map(|name| page_of(verb, name));
        let arrived = page.is_some();
        self.showing = page.or(self.showing.take());
        self.refresh();
        if arrived {
            self.undraft();
        }
        Ok((done.result, done.summary))
    }

    /// Whether these words only repeat what has just appeared. The model is asked not to, and
    /// does it anyway. Anything new in them, such as what could not be done, is still said.
    fn adds_nothing(&self, said: &str) -> bool {
        let said = words(said);
        let seen: HashSet<String> = self.stage.texts().flat_map(|text| words(text)).collect();
        if said.iter().any(|w| matches!(w.as_str(), "not" | "no" | "but" | "couldnt" | "cant" | "cannot" | "didnt") && !seen.contains(w)) {
            return false;
        }
        said.iter().all(|w| w == "done") || said.iter().filter(|w| seen.contains(*w)).count() * 5 >= said.len() * 4
    }

    /// Runs one verb for the person, who is told if it fails.
    fn attempt(&mut self, verb: &str, args: Value) -> bool {
        let outcome = self.exec(verb, &args);
        if let Err(why) = &outcome {
            (self.emit)(Event::Trouble { text: why.clone() });
        }
        outcome.is_ok()
    }

    /// Makes one change as a moment of its own, apart from anything the model is in the middle of.
    fn act(&mut self, verb: &str, args: Value) -> bool {
        self.commit(false);
        let ok = self.attempt(verb, args);
        self.commit(false);
        ok
    }

    fn touch(&mut self, verb: String, args: Value) {
        match self.caps.verb(&verb).map(|v| v.kind) {
            Some(Kind::Irreversible) => {
                let held = self.held(Call { verb, args }, None);
                self.holds.push_back(held);
                self.show_hold();
                self.rest(State::Hold);
            }
            Some(Kind::Change) => drop(self.act(&verb, args)),
            _ => drop(self.attempt(&verb, args)),
        }
    }

    fn commit(&mut self, sent: bool) {
        let label = self.label.take().unwrap_or_else(|| "Change".into());
        if self.journal.commit(&label, sent) {
            (self.emit)(Event::Moments { list: self.journal.view() });
        }
    }

    /* ---- holds ---- */

    fn held(&mut self, call: Call, corrects: Option<u64>) -> Held {
        self.held += 1;
        Held { number: self.held, call, corrects }
    }

    /// Holds a message the model has written. It takes the place of one already waiting for the
    /// same person. Otherwise it goes on top, because it is what the person has just asked for
    /// and so what their next yes is about; the others wait behind it.
    fn hold_written(&mut self, call: Call) {
        let titled = |call: &Call| self.caps.preview(&call.verb, &call.args).map(|p| p.title);
        let title = titled(&call);
        let older = self.holds.iter().skip(self.written).position(|h| titled(&h.call) == title);
        if let Some(older) = older {
            self.holds.remove(self.written + older);
        }
        let held = self.held(call, None);
        self.holds.insert(self.written.min(self.holds.len()), held);
        self.written += 1;
        self.offer();
    }

    /// Puts the question about the first message, so that the next yes is an answer to it.
    fn offer(&mut self) {
        self.overtaken = false;
        self.show_hold();
    }

    fn show_hold(&mut self) {
        let shown = self.holds.front().and_then(|held| Some((held.number, self.caps.preview(&held.call.verb, &held.call.args)?)));
        if let Some((number, hold)) = shown {
            (self.emit)(Event::Hold { number, hold, more: self.holds.len() - 1 });
            self.draft = None;
        }
    }

    /// Lets go of some messages unsent, and shows the next one that is still waiting.
    fn drop_holds(&mut self, which: impl Fn(&Held) -> bool) {
        let before = self.holds.len();
        self.holds.retain(|held| !which(held));
        if self.holds.len() < before {
            (self.emit)(Event::Held { yes: false });
            self.offer();
        }
    }

    /// A yes or a no that may not have been meant for the message on show. Nothing is sent or
    /// dropped on it; the question is put again.
    fn still_waiting(&mut self) {
        self.cut();
        (self.emit)(Event::Trouble { text: "The message has not changed yet and is still waiting. Say “send it” to send it as it is.".into() });
        self.offer();
        self.rest(State::Hold);
    }

    fn answer(&mut self, yes: bool, number: Option<u64>) {
        if self.holds.front().is_none_or(|held| number.is_some_and(|number| number != held.number)) {
            return; // nothing is waiting, or not the message this was about
        }
        if yes && self.overtaken {
            return self.still_waiting();
        }
        self.cut();
        let Some(Held { call, .. }) = self.holds.pop_front() else { return };
        (self.emit)(Event::Held { yes });
        if yes {
            let practice = self.caps.preview(&call.verb, &call.args).is_some_and(|p| p.practice);
            match self.exec(&call.verb, &call.args) {
                Ok((sent, summary)) => {
                    self.commit(true);
                    self.note_asked(&call, text(&sent, "to"));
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
        self.offer(); // the next one, if any
        self.rest(State::Done);
    }

    /// Notes which moves a message that has just gone asked about, on the calendar and with the
    /// moments that made them.
    fn note_asked(&mut self, message: &Call, to: &str) {
        let said = format!("{} {}", text(&message.args, "subject"), text(&message.args, "body"));
        for id in read(&mut self.caps, "calendar.asks", json!({ "to": to, "said": said, "today": self.today.iso() })) {
            let asked = Call { verb: "calendar.asked".into(), args: json!({ "id": id }) };
            if self.caps.call(&asked.verb, &asked.args).is_ok() {
                self.journal.sent_about(id.as_str().unwrap_or_default(), message, asked);
            }
        }
    }

    /* ---- time ---- */

    fn back(&mut self) {
        self.cut();
        let (mut page, mut now) = (None, None);
        let pulled = self.journal.back(|call| replay(&mut self.caps, call, &mut page).map(|said| now = said));
        self.replayed(page);
        if let Some(Err(why)) = pulled {
            return self.not_replayed(why);
        }
        self.drop_holds(|held| held.corrects.is_none()); // a message about a change that is going away goes with it
        let Some(Ok(pulled)) = pulled else { return self.rest(State::Idle) };
        self.told("Undone", pulled.label.clone(), now.unwrap_or(pulled.label));
        // Something already sent cannot be pulled back, so offer to put it right.
        for sent in pulled.out_of_date {
            if let Some(args) = self.caps.correction(&sent.verb, &sent.args) {
                let held = self.held(Call { verb: sent.verb, args }, Some(pulled.id));
                self.holds.push_back(held);
                self.show_hold();
            }
        }
        self.rest(State::Done);
    }

    fn forward(&mut self) {
        self.cut();
        let mut page = None;
        let brought = self.journal.forward(|call| replay(&mut self.caps, call, &mut page).map(drop));
        self.replayed(page);
        match brought {
            Some(Err(why)) => return self.not_replayed(why),
            Some(Ok((id, label))) => {
                self.drop_holds(|held| held.corrects == Some(id)); // the message it was to put right is true again
                self.told("Done again", label.clone(), label);
            }
            None => {}
        }
        self.rest(State::Done);
    }

    /// Brings the screen up to date after undo or redo, with the page that changed if there is one.
    fn replayed(&mut self, page: Option<Showing>) {
        if let Some(Showing::Page(_, name)) = &page {
            self.focus = Some(name.clone());
        }
        self.showing = page.or(self.showing.take());
        self.refresh();
    }

    fn not_replayed(&mut self, why: String) {
        (self.emit)(Event::Trouble { text: why });
        (self.emit)(Event::Moments { list: self.journal.view() });
        self.rest(State::Done);
    }

    /// Says what undo or redo did: `now` is how things stand because of it.
    fn told(&mut self, word: &str, label: String, now: String) {
        let line = format!("{word}: {label}");
        self.line(now, word);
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
        self.sentence.early = None;
        self.undraft();
        self.commit(false);
    }

    fn undraft(&mut self) {
        if self.draft.take().is_some() {
            (self.emit)(Event::Undrafted);
        }
    }

    /// Takes down a guess and puts back what was there before the sentence began.
    fn unguess(&mut self) {
        if let Some(before) = std::mem::take(&mut self.sentence).guessed_over {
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

/// The page a verb puts up belongs to the verb's own capability.
fn page_of(verb: &str, name: String) -> Showing {
    Showing::Page(verb.split('.').next().unwrap_or_default().into(), name)
}

/// Makes one call of an undo or a redo and notes the page it shows. Returns how things stand
/// now, if the verb was made for undo and so says it; any other says what it did, which reads
/// backwards beside the word "Undone".
fn replay(caps: &mut Registry, call: &Call, page: &mut Option<Showing>) -> Result<Option<String>, String> {
    let done = caps.call(&call.verb, &call.args)?;
    *page = done.shows.map(|name| page_of(&call.verb, name)).or(page.take());
    Ok(caps.verb(&call.verb).filter(|v| v.hidden).map(|_| done.summary))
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
