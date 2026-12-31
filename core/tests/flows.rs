//! The promises the core makes, checked end to end on the made-up day:
//! content before the sentence ends, taps without the model, undo that is real,
//! and nothing irreversible without a yes.

use luna_core::journal::MomentView;
use luna_core::model::{Model, ModelEvent, Request, ScriptedModel, ToolResult};
use luna_core::session::{Command, Event, Input, Session, State};
use luna_core::stage::{Patch, Stage};
use serde_json::{Value, json};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};

struct Rig {
    session: Session,
    rx: Receiver<Input>,
    events: Arc<Mutex<Vec<Event>>>,
}

impl Rig {
    fn with(model: impl Model + 'static) -> Rig {
        let events: Arc<Mutex<Vec<Event>>> = Arc::default();
        let sink = events.clone();
        let (session, rx) = Session::demo(Arc::new(model), move |e| sink.lock().unwrap().push(e));
        Rig { session, rx, events }
    }

    /// A rig whose recorded model answers with no waiting.
    fn new() -> Rig {
        Rig::with(ScriptedModel::new(0.0))
    }

    /// Sends a command, lets Luna work until it stops, and returns what the face was told.
    fn send(&mut self, command: Command) -> Vec<Event> {
        self.session.handle(Input::Command(command));
        self.session.settle(&self.rx);
        std::mem::take(&mut *self.events.lock().unwrap())
    }

    fn hear(&mut self, text: &str, done: bool) -> Vec<Event> {
        self.send(Command::Hear { text: text.into(), done })
    }

    fn day_is_open(&mut self) {
        self.hear("What's on my plate today?", true);
    }

    fn kids(&self, id: &str) -> Vec<String> {
        self.session.stage().get(id).map(|n| n.kids.clone()).unwrap_or_default()
    }

    fn prop(&self, id: &str, key: &str) -> Value {
        self.session.stage().get(id).and_then(|n| n.props.get(key)).cloned().unwrap_or(Value::Null)
    }

    /// The events marked on a weekday of the week strip (0 is Monday).
    fn marks(&self, weekday: usize) -> Value {
        self.prop("today.week", "days")[weekday]["marks"].clone()
    }

    /// How many emails have really gone out.
    fn sent(&mut self) -> String {
        let events = self.send(Command::Touch { verb: "mail.sent".into(), args: json!({}) });
        traces(&events).last().cloned().unwrap_or_default()
    }
}

fn traces(events: &[Event]) -> Vec<String> {
    events.iter().filter_map(|e| if let Event::Trace { text, .. } = e { Some(text.clone()) } else { None }).collect()
}

fn patches(events: &[Event]) -> Vec<&Patch> {
    events.iter().filter_map(|e| if let Event::Patch { patch } = e { Some(patch) } else { None }).collect()
}

fn moments(events: &[Event]) -> Vec<MomentView> {
    events.iter().rev().find_map(|e| if let Event::Moments { list, .. } = e { Some(list.clone()) } else { None }).unwrap_or_default()
}

fn labels(list: &[MomentView]) -> Vec<(&str, bool, bool)> {
    list.iter().map(|m| (m.label.as_str(), m.on, m.locked)).collect()
}

/// A model that must never be asked: proves a path does not touch it.
struct Unreachable;
impl Model for Unreachable {
    fn run(&self, _: Request, _: &dyn Fn(ModelEvent) -> bool, _: &Receiver<Vec<ToolResult>>) {
        panic!("this request should not have reached the model");
    }
}

#[test]
fn the_day_appears_before_the_sentence_ends_and_without_the_model() {
    let mut rig = Rig::with(Unreachable);

    let early = rig.hear("What's on my", false);
    assert!(patches(&early).is_empty(), "nothing to show yet");

    let mid = rig.hear("What's on my plate", false);
    assert!(!patches(&mid).is_empty(), "content starts on half a sentence");
    assert_eq!(rig.kids("today.calendar"), ["ev-standup", "ev-review", "ev-dentist", "ev-dinner"]);
    assert_eq!(rig.prop("today.lede", "rest"), "Four things on the calendar, two replies owed, and one deadline: Send invoice to Northwind.");
    assert!(mid.contains(&Event::Intent { text: "Today".into(), soft: true }));

    let end = rig.hear("What's on my plate today?", true);
    assert!(patches(&end).is_empty(), "the rest of the sentence changes nothing");
    assert!(moments(&end).is_empty(), "looking is not a change, so it leaves no moment");
    assert_eq!(rig.session.state(), State::Done);
}

#[test]
fn a_tap_updates_the_screen_without_the_model_and_can_be_pulled_back() {
    let mut rig = Rig::with(Unreachable);
    rig.day_is_open();
    let before = rig.session.stage().clone();

    let tapped = rig.send(Command::Touch { verb: "tasks.set_done".into(), args: json!({ "id": "t-invoice", "done": true }) });
    assert_eq!(rig.prop("t-invoice", "done"), true);
    // the sentence at the top follows the data: the deadline is gone
    assert_eq!(rig.prop("today.lede", "rest"), "Four things on the calendar, two replies owed, and no deadlines.");
    assert_eq!(patches(&tapped).len(), 2, "only the two things that changed are sent");
    assert_eq!(labels(&moments(&tapped)), [("Done: Send invoice to Northwind", true, false)], "every touch is a moment of its own");

    rig.send(Command::Back);
    assert_eq!(rig.session.stage(), &before, "pulling back restores the screen exactly");
    rig.send(Command::Forward);
    assert_eq!(rig.prop("t-invoice", "done"), true);
}

#[test]
fn moving_the_dentist_stops_at_a_hold_before_anything_is_sent() {
    let mut rig = Rig::new();
    rig.day_is_open();

    let heard = rig.hear("Move the dentist", false);
    assert!(heard.contains(&Event::Mark { id: Some("ev-dentist".into()) }), "Luna lights up the dentist as it is named");

    let turn = rig.hear("Move the dentist to Friday", true);
    assert_eq!(rig.session.state(), State::Hold);

    // Nobody has asked the clinic yet, so nothing is shown as settled.
    assert_eq!(rig.kids("today.calendar"), ["ev-standup", "ev-review", "ev-dentist", "ev-dinner"], "the old slot stays until the clinic agrees");
    assert_eq!(rig.prop("ev-dentist", "state"), "leaving");
    assert_eq!(rig.prop("ev-dentist", "meta"), "Asking Brightsmile for Fri 15 Jan 10:00");
    assert_eq!(rig.marks(4), json!([{ "id": "ev-sync", "state": "set" }, { "id": "ev-dentist", "state": "asking" }, { "id": "ev-lunch", "state": "set" }]));
    assert!(turn.contains(&Event::Intent { text: "Asking Brightsmile for Fri 10:00".into(), soft: false }));

    let hold = turn.iter().find_map(|e| if let Event::Hold { hold } = e { Some(hold) } else { None }).expect("a hold is shown");
    assert_eq!(hold.title, "Send this to Brightsmile Dental?");
    assert_eq!(hold.fields[0], ("To".to_string(), "Brightsmile Dental <front-desk@brightsmile.example>".to_string()));
    assert_eq!(hold.yes, "Send");
    assert_eq!(rig.sent(), "0 sent", "nothing leaves before the yes");
}

#[test]
fn a_yes_sends_once_and_the_send_cannot_be_pulled_back() {
    let mut rig = Rig::new();
    rig.day_is_open();
    rig.hear("Move the dentist to Friday", true);

    let after = rig.send(Command::Answer { yes: true });
    assert!(after.contains(&Event::Held { yes: true }));
    assert!(traces(&after).contains(&"Sent to Brightsmile Dental".to_string()));
    assert_eq!(rig.session.state(), State::Done);
    assert_eq!(rig.sent(), "1 sent");
    assert_eq!(labels(&moments(&after)), [("Asking Brightsmile for Fri 10:00", true, false), ("Sent to Brightsmile Dental", true, true)]);

    // pulling back undoes the calendar change and leaves the sent email standing
    let back = rig.send(Command::Back);
    assert_eq!(rig.prop("ev-dentist", "state"), "set");
    assert_eq!(rig.marks(4).as_array().unwrap().len(), 2);
    assert_eq!(labels(&moments(&back)), [("Asking Brightsmile for Fri 10:00", false, false), ("Sent to Brightsmile Dental", true, true)]);
    assert_eq!(rig.sent(), "1 sent");

    rig.send(Command::Forward);
    assert_eq!(rig.prop("ev-dentist", "state"), "leaving");
}

#[test]
fn a_no_sends_nothing_and_keeps_what_was_already_done() {
    let mut rig = Rig::new();
    rig.day_is_open();
    rig.hear("Move the dentist to Friday", true);

    let after = rig.send(Command::Answer { yes: false });
    assert!(traces(&after).contains(&"Held back. Nothing was sent.".to_string()));
    assert_eq!(rig.sent(), "0 sent");
    assert_eq!(labels(&moments(&after)), [("Asking Brightsmile for Fri 10:00", true, false)]);
    assert_eq!(rig.session.state(), State::Done);
}

#[test]
fn only_a_plain_yes_sends_and_an_unclear_reply_keeps_holding() {
    let mut rig = Rig::new();
    rig.day_is_open();
    rig.hear("Move the dentist to Friday", true);

    // none of these is a plain yes or a plain no: the email stays held, unsent and undiscarded
    for unclear in ["Make it shorter", "Send it to Maya instead", "No wait, send it", "Hmm", "Yes but change the time"] {
        let events = rig.hear(unclear, true);
        assert_eq!(rig.session.state(), State::Hold, "{unclear:?} should keep holding");
        assert!(traces(&events).iter().any(|t| t.starts_with("Still holding")), "{unclear:?} should say it is still holding");
    }
    assert_eq!(rig.sent(), "0 sent");

    rig.hear("Don't send that.", true);
    assert_eq!(rig.session.state(), State::Done, "a plain no puts it away");
    assert_eq!(rig.sent(), "0 sent");

    // and a plain yes, on a fresh hold, sends exactly once
    rig.send(Command::Back);
    rig.hear("Move the dentist to Friday", true);
    rig.hear("Send it!", true);
    assert_eq!(rig.sent(), "1 sent");
}

#[test]
fn pulling_back_returns_the_exact_screen_and_dismiss_clears_it() {
    let mut rig = Rig::new();
    rig.day_is_open();
    let opened = rig.session.stage().clone();
    rig.hear("Move the dentist to Friday", true);
    rig.send(Command::Answer { yes: false });
    let moved = rig.session.stage().clone();
    assert_ne!(moved, opened);

    rig.send(Command::Back);
    assert_eq!(rig.session.stage(), &opened);
    assert!(rig.send(Command::Back).is_empty(), "nothing further back");
    rig.send(Command::Forward);
    assert_eq!(rig.session.stage(), &moved);

    let gone = rig.send(Command::Dismiss);
    assert_eq!(rig.session.stage(), &Stage::default());
    assert!(moments(&gone).is_empty(), "putting the day away is not a change");
}

#[test]
fn cutting_in_stops_the_model_and_nothing_arrives_late() {
    let mut rig = Rig::with(ScriptedModel::new(1.0)); // the recorded waits are real here
    rig.day_is_open();
    let before = rig.session.stage().clone();

    rig.session.handle(Input::Command(Command::Hear { text: "Move the dentist to Friday".into(), done: true }));
    assert_eq!(rig.session.state(), State::Working);
    rig.session.handle(Input::Command(Command::Cancel));
    assert_eq!(rig.session.state(), State::Idle);

    std::thread::sleep(std::time::Duration::from_millis(700)); // long enough for the recording to have moved the dentist
    while let Ok(late) = rig.rx.try_recv() {
        rig.session.handle(late);
    }
    assert_eq!(rig.session.stage(), &before, "a cut-off turn changes nothing afterwards");
    assert_eq!(rig.sent(), "0 sent");
}

#[test]
fn a_wrong_call_is_refused_in_words_and_leaves_no_moment() {
    let mut rig = Rig::with(Unreachable);
    rig.day_is_open();

    for (verb, args) in [
        ("calendar.fly", json!({})),
        ("calendar.move", json!({ "id": "ev-dentist", "day": "Friday", "time": "10:00", "awaiting": null })),
        ("calendar.move", json!({ "id": "ev-dentist", "day": "2027-01-15", "time": "25:00", "awaiting": null })),
        ("calendar.move", json!({ "id": "ev-dentist", "day": "2027-01-15", "time": "10:00", "awaiting": null, "extra": 1 })),
    ] {
        let events = rig.send(Command::Touch { verb: verb.into(), args });
        assert!(patches(&events).is_empty(), "{verb} changed the screen");
        assert!(moments(&events).is_empty(), "{verb} left a moment");
    }
    assert!(rig.kids("today.calendar").contains(&"ev-dentist".to_string()));
}

#[test]
fn the_wire_format_is_plain_json_lines() {
    let command: Command = serde_json::from_str(r#"{"c":"hear","text":"hello","done":true}"#).unwrap();
    assert_eq!(command, Command::Hear { text: "hello".into(), done: true });
    let command: Command = serde_json::from_str(r#"{"c":"touch","verb":"tasks.set_done","args":{"id":"t-deck","done":true}}"#).unwrap();
    assert!(matches!(command, Command::Touch { .. }));

    let patch = Patch::Put { id: "a".into(), kind: "row".into(), props: json!({ "title": "Hi" }).as_object().unwrap().clone(), parent: Some("day".into()), at: Some(0) };
    assert_eq!(serde_json::to_value(Event::Patch { patch }).unwrap(), json!({ "e": "patch", "patch": { "op": "put", "id": "a", "kind": "row", "props": { "title": "Hi" }, "in": "day", "at": 0 } }));
    assert_eq!(serde_json::to_value(Event::State { state: State::Hold }).unwrap(), json!({ "e": "state", "state": "hold" }));
}
