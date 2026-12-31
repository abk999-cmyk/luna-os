//! The promises the core makes, checked end to end on the made-up week: answers form before
//! the sentence ends, a change of mind is followed, taps and undo are instant and exact,
//! nothing is shown as true before it is, and nothing irreversible happens without a plain yes.

use luna_core::date::Date;
use luna_core::journal::MomentView;
use luna_core::model::{Model, ModelEvent, Request, ScriptedModel, ToolResult};
use luna_core::session::{Command, Event, Glance, Input, Session, State};
use luna_core::stage::{Patch, Stage};
use serde_json::{Value, json};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::Duration;

struct Rig {
    session: Session,
    rx: Receiver<Input>,
    events: Arc<Mutex<Vec<Event>>>,
}

impl Rig {
    /// Beginning on another day, at the Mac of someone with a name.
    fn on(today: &str, name: &str, model: impl Model + 'static) -> Rig {
        let events: Arc<Mutex<Vec<Event>>> = Arc::default();
        let sink = events.clone();
        let (session, rx) = Session::demo_for(Arc::new(model), Date::parse(today).unwrap(), Some(name.into()), move |e| sink.lock().unwrap().push(e));
        Rig { session, rx, events }
    }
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
    /// A rig that fails the test if the model is asked anything.
    fn alone() -> Rig {
        Rig::with(Unreachable)
    }

    /// Sends a command, lets Luna work until it stops, and returns what the face was told.
    fn send(&mut self, command: Command) -> Vec<Event> {
        self.session.handle(Input::Command(command));
        self.session.settle(&self.rx);
        std::mem::take(&mut *self.events.lock().unwrap())
    }
    fn say(&mut self, text: &str) -> Vec<Event> {
        self.send(Command::Hear { text: text.into(), done: true, pointing: None })
    }
    fn half(&mut self, text: &str) -> Vec<Event> {
        self.send(Command::Hear { text: text.into(), done: false, pointing: None })
    }
    fn prop(&self, id: &str, key: &str) -> Value {
        self.session.stage().get(id).and_then(|n| n.props.get(key)).cloned().unwrap_or(Value::Null)
    }
    fn rows(&self) -> Vec<String> {
        self.session.stage().get("day.rows").map(|n| n.kids.clone()).unwrap_or_default()
    }
    fn sent(&mut self) -> usize {
        let events = self.send(Command::Touch { verb: "mail.sent".into(), args: json!({}) });
        traces(&events).last().and_then(|t| t.split(' ').next()?.parse().ok()).unwrap()
    }
    /// The whole demo up to the hold: the day, then "move it to Friday and tell them".
    fn up_to_the_hold(&mut self) -> Vec<Event> {
        self.say("What's on my plate today?");
        self.send(Command::Hear { text: "Move it to Friday and tell them".into(), done: true, pointing: Some("ev-dentist".into()) })
    }
}

fn traces(events: &[Event]) -> Vec<String> {
    events.iter().filter_map(|e| if let Event::Trace { text, .. } = e { Some(text.clone()) } else { None }).collect()
}
fn patches(events: &[Event]) -> usize {
    events.iter().filter(|e| matches!(e, Event::Patch { .. })).count()
}
fn glances(events: &[Event]) -> Vec<(Glance, bool)> {
    events.iter().filter_map(|e| if let Event::Glance { glance, soft } = e { Some((glance.clone(), *soft)) } else { None }).collect()
}
fn hold(events: &[Event]) -> Option<(String, String)> {
    events.iter().rev().find_map(|e| if let Event::Hold { hold, .. } = e { Some((hold.fields[0].1.clone(), hold.body.join("\n\n"))) } else { None })
}
fn trouble(events: &[Event]) -> Option<String> {
    events.iter().find_map(|e| if let Event::Trouble { text } = e { Some(text.clone()) } else { None })
}
fn moments(events: &[Event]) -> Vec<(String, bool, bool)> {
    let list: Vec<MomentView> = events.iter().rev().find_map(|e| if let Event::Moments { list } = e { Some(list.clone()) } else { None }).unwrap_or_default();
    list.into_iter().map(|m| (m.label, m.on, m.locked)).collect()
}

struct Unreachable;
impl Model for Unreachable {
    fn run(&self, request: Request, _: &dyn Fn(ModelEvent) -> bool, _: &Receiver<Vec<ToolResult>>) {
        panic!("this should not have reached the model: {}", request.utterance);
    }
}

/// Fails the way a dead network or an empty account does.
struct Broken;
impl Model for Broken {
    fn run(&self, _: Request, emit: &dyn Fn(ModelEvent) -> bool, _: &Receiver<Vec<ToolResult>>) {
        emit(ModelEvent::Failed("I could not reach the model.".into()));
        emit(ModelEvent::End);
    }
}

#[test]
fn the_day_forms_before_the_sentence_ends_and_without_the_model() {
    let mut rig = Rig::alone();
    assert_eq!(patches(&rig.half("What's on my")), 0, "nothing to show yet");
    assert!(patches(&rig.half("What's on my plate")) > 0, "content starts on half a sentence");
    assert_eq!(rig.prop("day.lede", "lead"), "A light day.");
    assert_eq!(rig.prop("day.lede", "rest"), "Only one thing can’t wait.");
    // one column, in the order the day runs: the urgent thing, then events, replies in the first real gap
    assert_eq!(rig.rows(), ["t-invoice", "ev-standup", "m-maya", "m-hollis", "ev-review", "ev-dentist", "ev-dinner"]);

    let end = rig.say("What's on my plate today?");
    assert_eq!(patches(&end), 0, "the rest of the sentence changes nothing");
    assert!(moments(&end).is_empty(), "looking is not a change, so it leaves no moment");
    assert_eq!(rig.session.state(), State::Done);
}

#[test]
fn a_change_of_mind_is_followed() {
    let mut rig = Rig::alone();
    rig.half("What's on today");
    assert_eq!(rig.prop("day", "title"), "Tuesday 12 January");
    rig.say("What's on today, no, tomorrow");
    assert_eq!(rig.prop("day", "title"), "Wednesday 13 January");

    let thursday = rig.half("Move the dentist to Thursday");
    assert_eq!(glances(&thursday)[0].0.to.as_deref(), Some("Thu 14 Jan 14:00"), "half past two is taken on Thursday, so the nearest free time");
    assert!(glances(&thursday)[0].1, "still a guess");
    let friday = rig.say("Move the dentist to Thursday, no, Friday");
    assert_eq!(glances(&friday).last().unwrap(), &(Glance { title: "Dentist".into(), from: "Tue 12 Jan 14:30".into(), to: Some("Fri 15 Jan 14:30".into()), note: Some("Brightsmile Dental not asked yet".into()) }, false));
    assert_eq!(moments(&friday), [("Dentist → Fri 15 Jan 14:30".into(), true, false)]);
}

#[test]
fn a_wrong_guess_leaves_nothing_behind() {
    let mut rig = Rig::new();
    rig.half("What's on my plate");
    rig.send(Command::Cancel);
    assert_eq!(rig.session.stage(), &Stage::default(), "cancelling takes the guess down");

    // the day was only a guess: the whole sentence was about something else
    rig.half("What about today");
    rig.say("What about the dentist this afternoon");
    assert_eq!(rig.session.stage(), &Stage::default());
    rig.say("Move the dentist to Friday");
    assert_eq!(rig.session.stage(), &Stage::default(), "and the cancelled guess does not leak into the next sentence");
}

#[test]
fn a_tap_updates_the_screen_without_the_model_and_can_be_pulled_back() {
    let mut rig = Rig::alone();
    rig.say("What's on my plate today?");
    let before = rig.session.stage().clone();

    let tapped = rig.send(Command::Touch { verb: "tasks.set_done".into(), args: json!({ "id": "t-invoice", "done": true }) });
    assert_eq!(rig.prop("day.lede", "rest"), "Nothing is pressing.", "the headline follows the data");
    assert_eq!(patches(&tapped), 2, "only the two things that changed are sent");
    assert_eq!(moments(&tapped), [("Done: Send invoice to Northwind".into(), true, false)], "every touch is a moment");

    rig.send(Command::Back);
    assert_eq!(rig.session.stage(), &before, "pulling back restores the screen exactly");
    rig.send(Command::Forward);
    assert_eq!(rig.prop("t-invoice", "done"), true);
}

#[test]
fn move_it_and_tell_them_lands_at_once_and_holds_the_message() {
    let mut rig = Rig::new();
    let turn = rig.up_to_the_hold();
    assert_eq!(rig.session.state(), State::Hold);

    // the change is made by reflex, before the model has said anything
    let change = turn.iter().position(|e| matches!(e, Event::Patch { .. })).unwrap();
    let message = turn.iter().position(|e| matches!(e, Event::Hold { .. })).unwrap();
    assert!(change < message);
    // and is not dressed up as settled: the old slot stays, and it says nobody has been asked
    assert_eq!(rig.prop("ev-dentist", "state"), "leaving");
    assert_eq!(rig.prop("ev-dentist", "meta"), "To Fri 15 Jan 14:30 · Brightsmile Dental not asked yet");
    assert_eq!(hold(&turn).unwrap().0, "Brightsmile Dental <front-desk@brightsmile.example>");
    assert_eq!(rig.sent(), 0, "nothing leaves before the yes");

    // asked only once it has been
    let after = rig.say("Yep, send it");
    assert_eq!(rig.prop("ev-dentist", "meta"), "To Fri 15 Jan 14:30 · Brightsmile Dental has been asked");
    assert_eq!(moments(&after), [("Dentist → Fri 15 Jan 14:30".into(), true, false), ("Sent to Brightsmile Dental".into(), true, true)]);
    assert_eq!(rig.sent(), 1);
    assert_eq!(rig.session.state(), State::Done);
}

#[test]
fn undoing_after_a_send_offers_to_put_it_right() {
    let mut rig = Rig::new();
    rig.up_to_the_hold();
    rig.say("Send it");

    let back = rig.send(Command::Back);
    assert_eq!(rig.prop("ev-dentist", "state"), "set", "the calendar is back at once");
    let (to, body) = hold(&back).expect("a correction is offered");
    assert_eq!(to, "Brightsmile Dental <front-desk@brightsmile.example>");
    assert!(body.contains("disregard my last message"));
    assert_eq!(rig.sent(), 1, "the correction also waits for a yes");
    rig.say("yes");
    assert_eq!(rig.sent(), 2);
}

#[test]
fn undoing_before_a_send_takes_the_message_with_it() {
    let mut rig = Rig::new();
    rig.up_to_the_hold();
    rig.say("undo that");
    assert_eq!(rig.prop("ev-dentist", "state"), "set");
    assert_eq!(rig.session.state(), State::Done, "nothing is held any more");
    assert_eq!(rig.sent(), 0);
}

#[test]
fn a_no_puts_the_message_away_and_says_nobody_was_asked() {
    let mut rig = Rig::new();
    rig.up_to_the_hold();
    rig.say("Don't send that.");
    assert_eq!(rig.sent(), 0);
    assert_eq!(rig.session.state(), State::Done);
    assert_eq!(rig.prop("ev-dentist", "meta"), "To Fri 15 Jan 14:30 · Brightsmile Dental not asked yet");
}

#[test]
fn asking_for_a_change_redrafts_and_keeps_holding() {
    let mut rig = Rig::new();
    let first = hold(&rig.up_to_the_hold()).unwrap().1;
    let shorter = hold(&rig.say("Make it shorter")).unwrap().1;
    assert!(shorter.len() < first.len());
    assert_eq!((rig.session.state(), rig.sent()), (State::Hold, 0));
    rig.say("Send it");
    assert_eq!(rig.sent(), 1, "one message goes, the new one");
}

#[test]
fn looking_at_something_else_does_not_disturb_a_held_message() {
    let mut rig = Rig::new();
    rig.up_to_the_hold();
    rig.say("What is on Friday?");
    assert_eq!(rig.prop("day", "title"), "Friday 15 January");
    assert_eq!(rig.prop("ev-dentist", "state"), "asking");
    rig.send(Command::Dismiss);
    rig.send(Command::Cancel);
    assert_eq!((rig.session.state(), rig.sent()), (State::Hold, 0), "still waiting, still unsent");
    rig.send(Command::Answer { yes: true, number: None });
    assert_eq!(rig.sent(), 1);
}

#[test]
fn a_yes_meant_for_new_words_never_sends_the_old_ones() {
    let mut rig = Rig::with(Broken);
    rig.send(Command::Touch { verb: "mail.send".into(), args: json!({ "to": "Maya", "subject": "Hi", "body": "Long words" }) });
    let failed = rig.say("Make it shorter");
    assert_eq!(trouble(&failed).as_deref(), Some("I could not reach the model."));
    let yes = rig.say("Send it");
    assert!(trouble(&yes).unwrap().contains("has not changed yet"));
    assert_eq!(rig.sent(), 0);
    rig.say("Send it");
    assert_eq!(rig.sent(), 1);
}

#[test]
fn an_answer_that_names_a_message_counts_only_for_that_one() {
    let mail = |to: &str| Command::Touch { verb: "mail.send".into(), args: json!({ "to": to, "subject": "Hi", "body": "Hello" }) };
    let shown = |events: &[Event]| events.iter().rev().find_map(|e| if let Event::Hold { number, .. } = e { Some(*number) } else { None });
    let mut rig = Rig::alone();
    let first = shown(&rig.send(mail("Maya"))).unwrap();
    assert_eq!(shown(&rig.send(mail("Sam"))), Some(first), "Sam's waits behind Maya's");

    let yes = Command::Answer { yes: true, number: Some(first) };
    let second = shown(&rig.send(yes.clone())).unwrap();
    assert_ne!(first, second);
    assert!(rig.send(yes).is_empty(), "a second press of the same button is not a yes to the next message");
    assert!(rig.send(Command::Answer { yes: false, number: Some(first) }).is_empty());
    assert_eq!((rig.session.state(), rig.sent()), (State::Hold, 1));
    rig.send(Command::Answer { yes: true, number: Some(second) });
    assert_eq!((rig.session.state(), rig.sent()), (State::Done, 2));
}

/// Answers each request with the next list of events, and keeps what it was told.
#[derive(Default)]
struct Script {
    answers: Mutex<std::collections::VecDeque<Vec<ModelEvent>>>,
    heard: Arc<Mutex<Vec<String>>>,
}
impl Model for Script {
    fn run(&self, request: Request, emit: &dyn Fn(ModelEvent) -> bool, results: &Receiver<Vec<ToolResult>>) {
        self.heard.lock().unwrap().push(request.context);
        for event in self.answers.lock().unwrap().pop_front().unwrap_or_default() {
            let waits = event == ModelEvent::Round;
            if !emit(event) || (waits && results.recv().is_err()) {
                return;
            }
        }
        emit(ModelEvent::End);
    }
}

#[test]
fn a_piece_takes_over_from_its_draft_becomes_it_and_comes_back_with_redo() {
    let heard: Arc<Mutex<Vec<String>>> = Arc::default();
    let write = json!({ "title": "Launch note", "text": "We launch on Monday." });
    let written = vec![ModelEvent::Writing { verb: "writing.write".into(), json: write.to_string() }, ModelEvent::Call { id: "1".into(), verb: "writing.write".into(), args: write }, ModelEvent::Round];
    let mut rig = Rig::with(Script { answers: Mutex::new([written].into()), heard: heard.clone() });
    rig.say("When is the dentist?");
    let events = rig.say("Write a note to the team about the launch");
    let at = |wanted: fn(&Event) -> bool| events.iter().position(wanted).unwrap();
    assert!(at(|e| matches!(e, Event::Draft { .. })) < at(|e| matches!(e, Event::Patch { .. })) && at(|e| matches!(e, Event::Patch { .. })) < at(|e| matches!(e, Event::Undrafted)));
    assert_eq!(rig.prop("page", "title"), "Launch note");

    rig.say("Move it to Friday");
    assert!(heard.lock().unwrap().last().unwrap().contains("\"It\" most likely means [w-3]"), "the note, not the dentist");

    rig.send(Command::Back);
    assert!(rig.session.stage().is_empty());
    rig.say("What's on my plate today?");
    rig.send(Command::Forward);
    assert_eq!(rig.prop("page", "title"), "Launch note");
}

#[test]
fn half_a_sentence_asks_the_model_twice_at_most() {
    let script = Script::default();
    let heard = script.heard.clone();
    let mut rig = Rig::with(script);
    for more in ["", " to", " to Porto", " to Porto by train", " to Porto by train on Sunday"] {
        rig.half(&format!("How long does it take from Lisbon{more}"));
        std::thread::sleep(Duration::from_millis(360));
    }
    assert_eq!(heard.lock().unwrap().len(), 2);
}

#[test]
fn a_message_to_someone_else_is_the_one_the_next_yes_sends() {
    let to_maya = ModelEvent::Call { id: "1".into(), verb: "mail.send".into(), args: json!({ "to": "Maya", "subject": "Friday", "body": "Is Friday good?" }) };
    let mut rig = Rig::with(Script { answers: Mutex::new([vec![to_maya, ModelEvent::Round]].into()), ..Script::default() });
    rig.send(Command::Touch { verb: "mail.send".into(), args: json!({ "to": "Sam", "subject": "Friday", "body": "Is Friday good?" }) });
    assert_eq!(hold(&rig.say("Send it to Maya instead")).unwrap().0, "Maya Chen <maya@studio.example>");
    let sent = rig.say("Send it");
    assert_eq!(moments(&sent).last().unwrap().0, "Sent to Maya Chen");
    assert_eq!((hold(&sent).unwrap().0.as_str(), rig.sent()), ("Sam", 1), "Sam's was never answered, so it still waits");
}

#[test]
fn a_no_to_lunas_own_question_keeps_the_message() {
    let mut rig = Rig::new();
    rig.up_to_the_hold();
    rig.say("Is the one with Maya still on?"); // answered in words
    let no = rig.say("No");
    assert!(trouble(&no).unwrap().contains("still waiting") && hold(&no).is_some());
    rig.say("No");
    assert_eq!((rig.session.state(), rig.sent()), (State::Done, 0), "now it is about the message");
}

#[test]
fn every_undone_change_keeps_its_own_correction() {
    let mut rig = Rig::alone();
    for (thing, to) in [("dentist", "Brightsmile Dental"), ("dinner", "Sam")] {
        rig.say(&format!("Move the {thing} to Friday"));
        rig.send(Command::Touch { verb: "mail.send".into(), args: json!({ "to": to, "subject": thing, "body": "Could we make it Friday?" }) });
        rig.say("Send it");
    }
    let waiting = |events: &[Event]| events.iter().rev().find_map(|e| if let Event::Hold { hold, more, .. } = e { Some((hold.fields[0].1.clone(), *more)) } else { None });
    assert_eq!(waiting(&rig.send(Command::Back)), Some(("Sam".into(), 0)));
    assert_eq!(waiting(&rig.send(Command::Back)), Some(("Sam".into(), 1)), "the dentist's waits behind it");
    assert_eq!(waiting(&rig.send(Command::Forward)), Some(("Sam".into(), 0)), "the dentist's is true again");
}

#[test]
fn without_the_model_everything_else_still_works() {
    let mut rig = Rig::with(Broken);
    assert!(trouble(&rig.say("Write a poem for Sam")).is_some());
    rig.say("What's on my plate today?");
    rig.say("Move the dentist to Friday");
    assert_eq!(rig.prop("ev-dentist", "state"), "leaving");
    rig.say("undo");
    assert_eq!(rig.prop("ev-dentist", "state"), "set");
}

#[test]
fn asking_early_is_used_when_the_sentence_ends_as_guessed_and_changes_nothing_before() {
    let mut rig = Rig::new();
    rig.say("When is the dentist?"); // now "it" is the dentist
    let half = rig.half("Move it to Friday and tell them");
    assert!(hold(&half).is_none() && moments(&half).is_empty(), "a guess only looks");
    std::thread::sleep(Duration::from_millis(50)); // the early answer arrives while still listening
    while let Ok(input) = rig.rx.try_recv() {
        rig.session.handle(input);
    }
    assert_eq!(rig.session.state(), State::Listening);
    rig.session.handle(Input::Command(Command::Hear { text: "Move it to Friday, and tell them.".into(), done: true, pointing: None }));
    assert_eq!(rig.session.state(), State::Hold, "the answer was already there when the sentence ended");
}

#[test]
fn cutting_in_stops_the_model_and_nothing_arrives_late() {
    let mut rig = Rig::with(ScriptedModel::new(1.0)); // the recorded waits are real here
    rig.session.handle(Input::Command(Command::Hear { text: "Move the dentist to Friday afternoon".into(), done: true, pointing: None }));
    assert_eq!(rig.session.state(), State::Working);
    rig.session.handle(Input::Command(Command::Cancel));
    assert_eq!(rig.session.state(), State::Idle);
    std::thread::sleep(Duration::from_millis(1400)); // long enough for the recording to have moved it
    while let Ok(late) = rig.rx.try_recv() {
        rig.session.handle(late);
    }
    rig.say("What's on my plate today?");
    assert_eq!(rig.prop("ev-dentist", "state"), "set");
}

#[test]
fn a_real_calendar_can_be_laid_over_the_made_up_one() {
    let mut rig = Rig::alone();
    rig.send(Command::Calendar { today: "2027-03-01".into(), events: json!([{ "id": "x", "day": "2027-03-01", "time": "08:15", "minutes": 30, "title": "Haircut", "place": "", "with": null }]) });
    rig.say("What's on my plate today?");
    assert_eq!(rig.prop("day", "title"), "Monday 1 March");
    assert_eq!(rig.prop("x", "title"), "Haircut");
    assert_eq!(rig.rows(), ["x"], "nothing invented is left in a real day");
    let tasks = traces(&rig.send(Command::Touch { verb: "tasks.list".into(), args: json!({}) }));
    assert_eq!(tasks.last().unwrap(), "0 open tasks");
    let bad = rig.send(Command::Calendar { today: "2027-03-01".into(), events: json!([{ "id": "y" }]) });
    assert!(trouble(&bad).is_some());
    assert_eq!(rig.prop("x", "title"), "Haircut", "a calendar that cannot be read changes nothing");
}

#[test]
fn the_made_up_week_begins_today_whatever_day_that_is() {
    for (n, title) in ["Monday 28 December", "Tuesday 29 December", "Wednesday 30 December", "Thursday 31 December", "Friday 1 January", "Saturday 2 January", "Sunday 3 January"].iter().enumerate() {
        let mut rig = Rig::on(&Date::parse("2026-12-28").unwrap().plus(n as i64).iso(), "Robin", ScriptedModel::new(0.0));
        let held = rig.up_to_the_hold();
        assert_eq!(rig.prop("day", "title"), *title);
        assert_eq!(rig.prop("ev-dentist", "state"), "leaving", "{title}");
        assert!(rig.rows().contains(&"t-invoice".to_string()), "{title}");
        let (to, body) = hold(&held).unwrap();
        assert!(to.starts_with("Brightsmile Dental") && body.contains("Friday"), "{title}: {body}");
        assert_eq!((moments(&rig.say("Send it")).len(), rig.sent()), (2, 1), "{title}");
    }
}

#[test]
fn a_message_is_signed_once_and_the_model_is_not_told_the_name() {
    struct Listening(Arc<Mutex<String>>);
    impl Model for Listening {
        fn run(&self, request: Request, emit: &dyn Fn(ModelEvent) -> bool, results: &Receiver<Vec<ToolResult>>) {
            *self.0.lock().unwrap() += &format!("{}{}{}", request.context, request.utterance, request.tools);
            ScriptedModel::new(0.0).run(request, emit, results);
        }
    }
    let told = Arc::new(Mutex::new(String::new()));
    let mut rig = Rig::on("2027-01-12", "Robin", Listening(told.clone()));
    let first = hold(&rig.up_to_the_hold()).unwrap().1;
    let shorter = hold(&rig.say("Make it shorter")).unwrap().1;
    for body in [first, shorter] {
        assert!(body.ends_with("\n\nRobin") && body.matches("Robin").count() == 1, "{body}");
    }
    assert!(!told.lock().unwrap().is_empty() && !told.lock().unwrap().contains("Robin"));
}

#[test]
fn luna_does_not_say_what_it_has_just_shown() {
    /// Writes a note, then says this about it.
    struct Chatty(&'static str);
    impl Model for Chatty {
        fn run(&self, _: Request, emit: &dyn Fn(ModelEvent) -> bool, results: &Receiver<Vec<ToolResult>>) {
            let args = json!({ "title": "Thanks", "text": "Thank you all for the launch. It took real effort." });
            emit(ModelEvent::Call { id: "1".into(), verb: "writing.write".into(), args });
            emit(ModelEvent::Round);
            let note = results.recv().unwrap()[0].content["note"].to_string();
            assert!(note.contains("already see"), "{note}");
            emit(ModelEvent::Text(self.0.into()));
            emit(ModelEvent::End);
        }
    }
    let said = |text| Rig::with(Chatty(text)).say("Write a thank you note").iter().any(|e| matches!(e, Event::Say { .. }));
    for echo in ["Done.", "Thank you all for the launch.", "Thanks: it took real effort, all."] {
        assert!(!said(echo), "{echo}");
    }
    for news in ["I could not reach Maya.", "Thank you for the launch, but not sent.", "Who is it for?"] {
        assert!(said(news), "{news}");
    }
}

#[test]
fn undo_says_where_the_thing_is_now() {
    let mut rig = Rig::alone();
    rig.say("Move the dentist to Friday");
    let undone = glances(&rig.send(Command::Back)).pop().unwrap().0;
    assert_eq!((undone.title.as_str(), undone.from.as_str()), ("Dentist is back on Tuesday 12 January, 14:30", "Undone"));
}

#[test]
fn a_wrong_call_is_refused_in_words_and_leaves_no_moment() {
    let mut rig = Rig::alone();
    rig.say("What's on my plate today?");
    for (verb, args) in [
        ("calendar.fly", json!({})),
        ("calendar.move", json!({ "id": "ev-dentist", "day": "Friday", "time": "10:00" })),
        ("calendar.move", json!({ "id": "ev-dentist", "day": "2027-01-15", "time": "25:00" })),
        ("calendar.move", json!({ "id": "ev-dentist", "day": "2027-01-15", "time": "10:00", "extra": 1 })),
    ] {
        let events = rig.send(Command::Touch { verb: verb.into(), args });
        assert!(trouble(&events).is_some() && patches(&events) == 0 && moments(&events).is_empty(), "{verb}");
    }
}

#[test]
fn luna_counts_how_often_it_needed_the_model() {
    let mut rig = Rig::new();
    rig.up_to_the_hold();
    rig.say("Make it shorter");
    rig.say("Send it");
    let tally = rig.session.tally();
    assert_eq!((tally.needs_model.asked, tally.needs_model.unsure), (3, 2));
    assert_eq!((tally.hold_reply.asked, tally.hold_reply.unsure), (2, 1));
}

#[test]
fn the_wire_format_is_plain_json_lines() {
    let command: Command = serde_json::from_str(r#"{"c":"hear","text":"hello","done":true}"#).unwrap();
    assert_eq!(command, Command::Hear { text: "hello".into(), done: true, pointing: None });
    let command: Command = serde_json::from_str(r#"{"c":"answer","yes":true,"number":3}"#).unwrap();
    assert_eq!(command, Command::Answer { yes: true, number: Some(3) });
    assert_eq!(serde_json::from_str::<Command>(r#"{"c":"answer","yes":true}"#).unwrap(), Command::Answer { yes: true, number: None });
    let patch = Patch::Put { id: "a".into(), kind: "row".into(), props: json!({ "title": "Hi" }).as_object().unwrap().clone(), parent: Some("day".into()), at: Some(0) };
    assert_eq!(serde_json::to_value(Event::Patch { patch }).unwrap(), json!({ "e": "patch", "patch": { "op": "put", "id": "a", "kind": "row", "props": { "title": "Hi" }, "in": "day", "at": 0 } }));
    assert_eq!(serde_json::to_value(Event::Undrafted).unwrap(), json!({ "e": "undrafted" }));
    assert_eq!(serde_json::to_value(Event::State { state: State::Hold }).unwrap(), json!({ "e": "state", "state": "hold" }));
}
