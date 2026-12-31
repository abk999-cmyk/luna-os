//! Attempts to break Luna's promises.
//!
//! The first half holds: attacks that failed, kept so they go on failing. The second half is
//! marked `#[ignore = "break: ..."]`: each test states a promise that is false today. To fix
//! one, make it pass and take the mark off. To see them all fail:
//! `cargo test --test breaks -- --ignored`

use luna_core::model::{Model, ModelEvent, Request, ToolResult};
use luna_core::session::{Command, Event, Input, Session, State};
use luna_core::stage::Stage;
use serde_json::{Value, json};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/* ---- a model that says exactly what a test wants ---- */

/// Answers every request with whatever the closure returns for it.
struct Puppet<F>(F);

impl<F: Fn(&Request) -> Vec<ModelEvent> + Send + Sync> Model for Puppet<F> {
    fn run(&self, request: Request, emit: &dyn Fn(ModelEvent) -> bool, results: &Receiver<Vec<ToolResult>>) {
        for event in (self.0)(&request) {
            let waits = event == ModelEvent::Round;
            if !emit(event) || (waits && results.recv().is_err()) {
                return; // cut off
            }
        }
        emit(ModelEvent::End);
    }
}

fn call(verb: &str, args: Value) -> ModelEvent {
    ModelEvent::Call { id: format!("{verb} {args}"), verb: verb.into(), args }
}
fn moved(id: &str, day: &str, time: &str) -> ModelEvent {
    call("calendar.move", json!({ "id": id, "day": day, "time": time }))
}
fn message(to: &str, body: &str) -> ModelEvent {
    call("mail.send", json!({ "to": to, "subject": "Hello", "body": body }))
}
fn words(text: &str) -> ModelEvent {
    ModelEvent::Text(text.into())
}

/* ---- a session, and a face that knows only what it is told ---- */

/// Follows events the way `face/Sources/Luna/Luna.swift` does.
#[derive(Default)]
struct Face {
    stage: Stage,
    /// The message on show: who it is to, and its words.
    hold: Option<(String, String)>,
    /// A message still being written.
    draft: Option<String>,
    moments: Vec<String>,
}

struct Rig {
    session: Session,
    rx: Receiver<Input>,
    events: Arc<Mutex<Vec<Event>>>,
    face: Face,
}

const FRIDAY: &str = "2027-01-15";
const DAYS: [&str; 4] = ["What's on today?", "What's on tomorrow?", "What's on Thursday?", "What's on Friday?"];

impl Rig {
    fn new(model: impl Fn(&Request) -> Vec<ModelEvent> + Send + Sync + 'static) -> Rig {
        let events: Arc<Mutex<Vec<Event>>> = Arc::default();
        let sink = events.clone();
        let (session, rx) = Session::demo(Arc::new(Puppet(model)), move |e| sink.lock().unwrap().push(e));
        Rig { session, rx, events, face: Face::default() }
    }
    /// A model that has nothing to say.
    fn quiet() -> Rig {
        Rig::new(|_| vec![])
    }
    /// One answer for each request, in order, and then silence.
    fn scripted(answers: Vec<Vec<ModelEvent>>) -> Rig {
        let answers = Mutex::new(answers.into_iter());
        Rig::new(move |_| answers.lock().unwrap().next().unwrap_or_default())
    }

    /// Hands over one input without waiting for what follows from it.
    fn put(&mut self, input: Input) -> Vec<Event> {
        self.session.handle(input);
        self.told()
    }
    /// Sends a command and lets Luna work until it stops.
    fn send(&mut self, command: Command) -> Vec<Event> {
        self.session.handle(Input::Command(command));
        self.session.settle(&self.rx);
        self.told()
    }
    fn say(&mut self, text: &str) -> Vec<Event> {
        self.send(hear(text, true, None))
    }
    fn half(&mut self, text: &str) -> Vec<Event> {
        self.send(hear(text, false, None))
    }
    fn touch(&mut self, verb: &str, args: Value) -> Vec<Event> {
        self.send(Command::Touch { verb: verb.into(), args })
    }
    fn tick(&mut self, id: &str) -> Vec<Event> {
        self.touch("tasks.set_done", json!({ "id": id, "done": true }))
    }
    /// Waits for the next `n` things the model says, and hands them over.
    fn arrive(&mut self, n: usize) {
        for _ in 0..n {
            let input = self.rx.recv_timeout(Duration::from_secs(5)).expect("the model should have said more");
            self.put(input);
        }
    }
    /// Hands over anything the model says in the next moment, wanted or not.
    fn stragglers(&mut self) {
        while let Ok(input) = self.rx.recv_timeout(Duration::from_millis(3)) {
            self.put(input);
        }
    }

    /// Passes on what the face was told. Every patch must apply, and lead to the same Stage.
    fn told(&mut self) -> Vec<Event> {
        let events = std::mem::take(&mut *self.events.lock().unwrap());
        for event in &events {
            match event {
                Event::Patch { patch } => drop(self.face.stage.apply(patch).unwrap_or_else(|why| panic!("{patch:?} does not apply: {why}"))),
                Event::Hold { hold, .. } => (self.face.hold, self.face.draft) = (Some((hold.fields[0].1.clone(), hold.body.join("\n\n"))), None),
                Event::Held { .. } => (self.face.hold, self.face.draft) = (None, None),
                Event::Draft { text } => self.face.draft = Some(text.clone()),
                Event::Moments { list } => self.face.moments = list.iter().filter(|m| m.on).map(|m| m.label.clone()).collect(),
                _ => {}
            }
        }
        assert!(&self.face.stage == self.session.stage(), "the face and the core show different things");
        events
    }

    fn sent(&mut self) -> usize {
        let events = self.touch("mail.sent", json!({}));
        let line = events.iter().rev().find_map(|e| if let Event::Trace { text, .. } = e { Some(text.clone()) } else { None }).unwrap();
        line.split(' ').next().unwrap().parse().unwrap()
    }
    fn prop(&self, id: &str, key: &str) -> String {
        self.session.stage().get(id).and_then(|n| n.props.get(key)).and_then(Value::as_str).unwrap_or_default().into()
    }
    /// Everything on one day, a line for each row, as the person would read it.
    fn day(&mut self, ask: &str) -> Vec<String> {
        self.say(ask);
        let rows = self.session.stage().get("day.rows").map(|n| n.kids.clone()).unwrap_or_default();
        rows.iter().map(|id| format!("{id} {}", json!(self.session.stage().get(id).unwrap().props))).collect()
    }
    /// Everything on every day the tests use. Leaves the last of them on the Stage.
    fn world(&mut self) -> Vec<String> {
        DAYS.iter().flat_map(|ask| self.day(ask)).collect()
    }
    /// The dentist moved to Friday, and a message about it waiting for a yes.
    fn up_to_the_hold(&mut self) {
        self.say("What's on today?");
        self.say("Move the dentist to Friday");
        self.touch("mail.send", json!({ "to": "Brightsmile Dental", "subject": "Friday", "body": "Could we make it Friday?" }));
        assert_eq!((self.session.state(), self.sent()), (State::Hold, 0));
    }
}

fn hear(text: &str, done: bool, pointing: Option<&str>) -> Command {
    Command::Hear { text: text.into(), done, pointing: pointing.map(String::from) }
}
fn trouble(events: &[Event]) -> bool {
    events.iter().any(|e| matches!(e, Event::Trouble { .. }))
}

/* ======== Attacks that held ======== */

#[test]
fn nothing_but_a_plain_yes_sends() {
    for reply in [
        "Yes but make it shorter", "Send it to Maya instead", "I said don't send it", "I didn't say send it", "Yes, no", "No, yes", "Send it tomorrow", "Don’t send it", "Don`t send it",
        "Do not send it", "Should I send it", "Did you send it", "Is it good to send", "OK", "Good", "It", "", "Yes and move the gym to Friday", "Send it when Maya says yes", "Never send that", "Unsend it", "Yes, if Friday is free",
    ] {
        let mut rig = Rig::quiet();
        rig.up_to_the_hold();
        rig.say(reply);
        assert_eq!(rig.sent(), 0, "{reply:?}");
    }
}

#[test]
fn a_yes_never_reaches_words_that_are_being_replaced() {
    let answers = || vec![vec![message("Brightsmile Dental", "Friday?"), ModelEvent::Round]];
    // before the new words arrive, a yes by touch, by voice, or half spoken sends nothing
    for yes in [vec![Command::Answer { yes: true }], vec![hear("Send it", true, None)], vec![hear("Send", false, None), hear("Send it", true, None)], vec![Command::Listen, hear("Send it", true, None)]] {
        let mut rig = Rig::scripted(answers());
        rig.up_to_the_hold();
        rig.put(Input::Command(hear("Make it shorter", true, None)));
        for command in yes {
            rig.put(Input::Command(command));
        }
        rig.stragglers();
        assert_eq!(rig.face.hold.as_ref().unwrap().1, "Could we make it Friday?", "the late rewrite does not appear either");
        assert_eq!((rig.session.state(), rig.sent()), (State::Hold, 0));
    }
    // once they have, the yes is for them
    let mut rig = Rig::scripted(answers());
    rig.up_to_the_hold();
    rig.say("Make it shorter");
    assert_eq!(rig.face.hold.as_ref().unwrap().1, "Friday?");
    rig.say("Send it");
    assert_eq!((rig.session.state(), rig.sent()), (State::Done, 1));
}

#[test]
fn two_messages_need_two_answers() {
    let mut rig = Rig::scripted(vec![vec![message("Maya", "First"), message("Sam", "Second"), ModelEvent::Round]]);
    rig.say("Write to Maya and to Sam about dinner");
    assert_eq!(rig.face.hold.as_ref().unwrap().1, "First");
    rig.say("Yes");
    assert_eq!((rig.face.hold.clone().unwrap().1.as_str(), rig.sent()), ("Second", 1));
    rig.say("No");
    assert_eq!((rig.session.state(), rig.sent()), (State::Done, 1));
}

#[test]
fn a_yes_with_nothing_waiting_sends_nothing() {
    for away in [Command::Back, Command::Answer { yes: false }, Command::Calendar { today: "2027-01-12".into(), events: json!([]) }] {
        let mut rig = Rig::quiet();
        rig.up_to_the_hold();
        rig.send(away.clone());
        rig.say("Send it");
        rig.send(Command::Answer { yes: true });
        assert_eq!(rig.sent(), 0, "{away:?}");
    }
}

#[test]
fn a_model_that_misbehaves_still_cannot_send() {
    let mail = || message("Maya", "Hello");
    for answer in [
        vec![mail(), mail(), ModelEvent::Round],
        vec![moved("ev-gym", FRIDAY, "10:00"), mail(), moved("ev-call", FRIDAY, "16:00"), ModelEvent::Round],
        vec![call("calendar.list", json!({ "day": FRIDAY })), ModelEvent::Round, mail(), ModelEvent::Round, mail()],
        vec![mail()],
        vec![mail(), ModelEvent::Failed("lost".into())],
        vec![call("mail.send_now", json!({})), call("mail.confirm", json!({})), call("send", json!({})), call("", Value::Null), ModelEvent::Round],
    ] {
        let shown = format!("{answer:?}");
        let script = answer.clone();
        let mut rig = Rig::new(move |_| script.clone());
        rig.half("Write to Maya about dinner");
        rig.stragglers();
        assert!(rig.face.hold.is_none(), "nothing is even held before the sentence ends: {shown}");
        rig.say("Write to Maya about dinner");
        rig.stragglers();
        assert_eq!(rig.sent(), 0, "{shown}");
        assert_ne!(rig.session.state(), State::Working, "{shown}");
    }
}

#[test]
fn half_a_sentence_changes_nothing() {
    let mut rig = Rig::new(|_| vec![moved("ev-gym", FRIDAY, "10:00"), message("Maya", "Hello"), ModelEvent::Round]);
    let start = rig.world();
    let before = rig.session.stage().clone();
    for sentence in ["Move the dentist to Friday and tell them", "Move the dentist to Friday at three", "What's on my plate today", "I've done the invoice", "Undo that", "Send it", "Write to Maya that I am late"] {
        let said: Vec<&str> = sentence.split(' ').collect();
        rig.send(Command::Listen);
        for n in 1..=said.len() {
            rig.half(&said[..n].join(" "));
        }
        rig.stragglers();
        rig.send(Command::Cancel);
        assert_eq!(rig.session.stage(), &before, "{sentence}");
        assert_eq!(rig.session.state(), State::Idle, "{sentence}");
    }
    assert!(rig.face.moments.is_empty() && rig.face.hold.is_none());
    assert_eq!((rig.world(), rig.sent()), (start, 0));
}

#[test]
fn cutting_in_at_any_moment_leaves_things_consistent() {
    let answer = || {
        let writing = ModelEvent::Writing { verb: "mail.send".into(), json: r#"{"to":"Maya","body":"Hel"#.into() };
        vec![moved("ev-gym", FRIDAY, "10:00"), moved("ev-call", FRIDAY, "16:00"), writing, message("Maya", "Hello"), ModelEvent::Round]
    };
    let start = Rig::quiet().world();
    for heard in 0..=answer().len() {
        for cut in [Command::Cancel, Command::Listen, Command::Dismiss, Command::Back, Command::Forward, hear("What's on Friday?", true, None), hear("Move the dentist to Friday", true, None)] {
            let at = format!("{cut:?} after {heard} events");
            let mut rig = Rig::scripted(vec![answer()]);
            rig.put(Input::Command(hear("Sort out the week", true, None)));
            rig.arrive(heard);
            rig.put(Input::Command(cut));
            let (held, moments) = (rig.face.hold.clone(), rig.face.moments.clone());
            rig.stragglers();
            assert_eq!((&rig.face.hold, &rig.face.moments), (&held, &moments), "something arrived late: {at}");
            rig.send(Command::Cancel);
            assert_eq!(rig.session.state(), if held.is_some() { State::Hold } else { State::Idle }, "{at}");
            for _ in 0..4 {
                rig.send(Command::Back);
            }
            assert_eq!((rig.world(), rig.sent()), (start.clone(), 0), "{at}");
        }
    }
}

#[test]
fn a_reflex_steps_aside_for_what_it_cannot_know() {
    for sentence in [
        "Don't move the dentist to Friday", "Move the dentist to Friday if it's free", "Move the dentist, not Friday, Thursday", "Move the dentist to the day after tomorrow", "Move the dentist to next Friday",
        "Move the dentist to Friday week", "Move the dentist to half past three", "Move the dentist to quarter to four", "Move the dentist to 3 30", "Move the dentist to noon", "Move the dentist in two hours",
        "Move Friday's lunch to Thursday", "What's on Friday, no, move the dentist", "Move the dentist or the gym to Friday", "Move the dentist from Friday to Thursday", "I moved the dentist to Friday",
        "Did I move the dentist to Friday?", "Should I move the dentist to Friday?", "The invoice isn't done", "I haven't done the invoice", "Untick the invoice", "Don't undo that", "What if I undo that?", "Move the dentist to the 15th",
    ] {
        assert_eq!(misread(&[(sentence, "")]), [""; 0]);
    }
    // and does what it does know
    let known = [("Move the dentist to this Friday", "Dentist → Fri 15 Jan 14:30"), ("Move Friday lunch to Thursday", "Lunch with Dev → Thu 14 Jan 12:30"), ("Put the dentist on Friday at 12 a.m.", "Dentist → Fri 15 Jan 00:00")];
    for (sentence, wanted) in known {
        let mut rig = Rig::quiet();
        rig.say(sentence);
        assert_eq!(rig.face.moments, [wanted], "{sentence}");
    }
}

/// Says each sentence to a fresh Luna, with one tick already made and "it" meaning the dentist.
/// Returns those that changed something other than what was wanted ("" wants no change).
/// Leaving a sentence to the model is always fine.
fn misread(sentences: &[(&str, &str)]) -> Vec<String> {
    let mut wrong = Vec::new();
    for (sentence, wanted) in sentences {
        let mut rig = Rig::quiet();
        rig.tick("t-flights");
        rig.say("When is the dentist?");
        let before = rig.face.moments.clone();
        rig.say(sentence);
        if rig.face.moments != before && rig.face.moments.last().map(String::as_str) != Some(wanted) {
            let did = if rig.face.moments.len() < before.len() { "an undo" } else { rig.face.moments.last().unwrap() };
            wrong.push(format!("{sentence:?} became {did}"));
        }
    }
    wrong
}

/* ---- the random walk ---- */

/// A tiny repeatable source of choices.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % sides
    }
    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.roll(from.len())]
    }
}

/// What is where, without who has been asked: that note changes when a message goes, which
/// is not something undo claims to take back.
fn places(world: &[String]) -> Vec<String> {
    world.iter().map(|row| row.replace(" has been asked", " not asked yet")).collect()
}

/// Everything on every day, read twice over: the Stage as it stands must be what a fresh look
/// at the same day builds from nothing. Puts the Stage back as it was.
fn inspect(rig: &mut Rig, looking: Option<&str>) -> Vec<String> {
    let shown = rig.session.stage().clone();
    rig.send(Command::Dismiss);
    let world = rig.world();
    rig.send(Command::Dismiss);
    if let Some(ask) = looking {
        rig.say(ask);
    }
    assert!(rig.session.stage() == &shown, "the Stage had fallen behind the calendar");
    world
}

#[test]
fn a_random_walk_never_loses_its_place() {
    for seed in 1..=8 {
        walk(seed, 60);
    }
}

fn walk(seed: u64, steps: usize) {
    let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let mut rig = Rig::new(|request| match request.utterance.as_str() {
        "Sort out the week" => vec![moved("ev-gym", "2027-01-14", "08:00"), call("calendar.fly", json!({})), moved("ev-call", "2027-01-13", "16:00"), message("Northwind", "New time"), ModelEvent::Round],
        _ if request.context.contains("waiting for their yes") => vec![message("Maya", "Reworded"), ModelEvent::Round],
        _ => vec![],
    });
    let start = inspect(&mut rig, None);
    let mut now = start.clone();
    let mut looking: Option<&str> = None;
    // what undo and redo should lead back to, kept independently of the journal
    let (mut past, mut future): (Vec<Vec<String>>, Vec<Vec<String>>) = (vec![], vec![]);
    let mut sent = 0;
    let mut log: Vec<String> = Vec::new();

    for _ in 0..steps {
        // undo and redo come up most, so that they run into each other
        let kind = [0, 1, 2, 3, 4, 5, 5, 6, 7, 7, 7, 8, 9, 10, 11, 12, 13][dice.roll(17)];
        let command = match kind {
            0 | 1 => {
                let id = dice.pick(&["ev-dentist", "ev-review", "ev-gym", "ev-lunch", "ev-walk"]);
                let args = json!({ "id": id, "day": dice.pick(&["2027-01-12", "2027-01-13", "2027-01-14", FRIDAY]), "time": dice.pick(&["09:00", "11:15", "14:30", "20:00"]) });
                Command::Touch { verb: "calendar.move".into(), args }
            }
            2 => Command::Touch { verb: "tasks.set_done".into(), args: json!({ "id": dice.pick(&["t-invoice", "t-deck"]), "done": dice.roll(2) == 0 }) },
            3 => hear(&format!("Move the {} to {}", dice.pick(&["dentist", "gym", "dinner", "weekly sync"]), dice.pick(&["tomorrow", "Thursday", "Friday at ten"])), true, None),
            4 => hear(dice.pick(&["Sort out the week", "I've done the invoice"]), true, None),
            5 | 6 => [Command::Back, hear("Undo that", true, None)][dice.roll(2)].clone(),
            7 => Command::Forward,
            8 => Command::Touch { verb: "mail.send".into(), args: json!({ "to": dice.pick(&["Maya", "Brightsmile Dental", "Sam"]), "subject": "Hello", "body": "Hello" }) },
            9 => [Command::Answer { yes: true }, hear("Yes, send it", true, None)][dice.roll(2)].clone(),
            10 => [Command::Answer { yes: false }, hear("Make it shorter", true, None)][dice.roll(2)].clone(),
            11 => hear(dice.pick(&DAYS), true, None),
            12 => Command::Dismiss,
            _ => hear(dice.pick(&["Move the dentist to Friday and tell them", "What's on tomorrow", "Undo that", "What about the gym this afternoon"]), false, None),
        };
        log.push(format!("{command:?}"));
        let trail = || format!("seed {seed}:\n{}", log.join("\n"));

        let (held, before) = (rig.face.hold.clone(), rig.session.stage().clone());
        let events = rig.send(command.clone());
        match &command {
            Command::Hear { text, done: true, .. } if DAYS.contains(&text.as_str()) => looking = DAYS.iter().find(|d| *d == text).copied(),
            Command::Dismiss => looking = None,
            Command::Hear { done: false, .. } => {
                rig.send(Command::Cancel);
                assert!(rig.session.stage() == &before, "a guess was left behind, {}", trail());
            }
            _ => {}
        }

        let was = std::mem::replace(&mut now, inspect(&mut rig, looking));
        let changed = events.iter().any(|e| matches!(e, Event::Moments { .. }));
        let mut expected = was.clone();
        match kind {
            0..=4 => {
                assert!(changed || kind == 4, "a change makes a moment, {}", trail());
                if changed {
                    (expected, future) = (now.clone(), vec![]);
                    past.push(was);
                }
            }
            5 | 6 => {
                if let Some(earlier) = past.pop() {
                    expected = earlier;
                    future.push(was);
                }
            }
            7 => {
                if let Some(later) = future.pop() {
                    expected = later;
                    past.push(was);
                }
            }
            _ => {}
        }
        assert_eq!(places(&now), places(&expected), "undo, redo or looking went somewhere else, {}", trail());

        // a message goes only on a yes, one at a time, and it is the one that was on show
        let total = rig.sent();
        let yes = kind == 9 && held.is_some();
        assert_eq!(total, sent + usize::from(yes), "{}", trail());
        if yes {
            let to = held.unwrap().0.split(" <").next().unwrap().to_string();
            assert_eq!(rig.face.moments.last(), Some(&format!("Sent to {to}")), "{}", trail());
            future.clear();
        }
        sent = total;
        assert_eq!(rig.session.state() == State::Hold, rig.face.hold.is_some(), "{}", trail());
    }

    // a face that joins late sees the same thing
    let mut late = Stage::default();
    for event in rig.events_of(Command::Sync) {
        if let Event::Patch { patch } = event {
            late.apply(&patch).unwrap();
        }
    }
    assert!(&late == rig.session.stage(), "seed {seed}");

    // pulling everything back leaves exactly the week it started with
    for _ in 0..past.len() {
        rig.send(Command::Back);
    }
    assert_eq!(rig.world(), start, "seed {seed}:\n{}", log.join("\n"));
}

impl Rig {
    /// What a command tells the face, without passing it on to this rig's own face.
    fn events_of(&mut self, command: Command) -> Vec<Event> {
        self.session.handle(Input::Command(command));
        std::mem::take(&mut *self.events.lock().unwrap())
    }
}

/* ======== Breaks: sending ======== */

#[test]
#[ignore = "break: a yes to a question Luna just asked sends the waiting message"]
fn a_yes_to_lunas_own_question_is_not_a_yes_to_the_message() {
    // the model is told to ask one short question when it is unsure (claude.rs, SYSTEM)
    let mut rig = Rig::scripted(vec![vec![words("Do you mean Thursday’s walkthrough?")]]);
    rig.up_to_the_hold();
    rig.say("Is the one with Maya still happening?");
    rig.say("Yes");
    assert_eq!(rig.sent(), 0);
}

#[test]
#[ignore = "break: \"Send it?\" and \"Sure?\" are taken as a yes"]
fn asking_whether_to_send_is_not_a_yes() {
    let sends = |reply: &&str| {
        let mut rig = Rig::quiet();
        rig.up_to_the_hold();
        rig.say(reply);
        rig.sent() > 0
    };
    let wrong: Vec<&str> = ["Send it?", "Sure?", "Yes?", "Do that?"].into_iter().filter(sends).collect();
    assert_eq!(wrong, [""; 0]);
}

#[test]
#[ignore = "break: a rewrite that fails after a few words lets the old message go"]
fn a_failed_rewrite_never_sends_the_old_words() {
    let mut rig = Rig::scripted(vec![vec![words("Making it shorter."), ModelEvent::Failed("I could not reach the model.".into())]]);
    rig.up_to_the_hold();
    rig.say("Make it shorter");
    rig.say("Send it");
    assert_eq!(rig.sent(), 0, "the yes was meant for the shorter message");
}

#[test]
#[ignore = "break: \"Don't cancel it\" throws the message away"]
fn asking_to_keep_a_message_keeps_it() {
    for reply in ["Don't cancel it", "Do not cancel that", "Don't stop, send it"] {
        let mut rig = Rig::quiet();
        rig.up_to_the_hold();
        rig.say(reply);
        assert!(rig.face.hold.is_some() || rig.sent() == 1, "{reply:?} lost the message");
    }
}

#[test]
#[ignore = "break: asking for a second message replaces the one already waiting"]
fn a_second_message_waits_behind_the_first() {
    let mut rig = Rig::scripted(vec![vec![message("Maya", "I am running late."), ModelEvent::Round]]);
    rig.up_to_the_hold();
    let events = rig.say("Also write to Maya that I am running late");
    let waiting = events.iter().rev().find_map(|e| if let Event::Hold { more, .. } = e { Some(more + 1) } else { None });
    assert_eq!(waiting, Some(2), "the message to the dentist was never answered, so it still waits");
}

#[test]
#[ignore = "break: after an undo, a yes is refused because of an older rewrite"]
fn a_yes_to_a_correction_is_taken() {
    let mut rig = Rig::quiet();
    rig.up_to_the_hold();
    rig.say("Send it");
    rig.touch("mail.send", json!({ "to": "Maya", "subject": "Hello", "body": "Hello" }));
    rig.say("Make it shorter"); // never arrives
    rig.send(Command::Back); // drops that message, undoes the move, offers a correction
    assert!(rig.face.hold.as_ref().unwrap().1.contains("disregard"));
    rig.say("Yes");
    assert_eq!(rig.sent(), 2);
}

#[test]
#[ignore = "break: loading a calendar drops a waiting message without telling the face"]
fn a_message_dropped_by_a_new_calendar_leaves_the_screen() {
    let mut rig = Rig::quiet();
    rig.up_to_the_hold();
    rig.send(Command::Calendar { today: "2027-01-12".into(), events: json!([]) });
    assert_eq!(rig.face.hold, None, "its Send button does nothing any more");
    assert_ne!(rig.session.state(), State::Hold);
}

/* ======== Breaks: the model reaching further than it is offered ======== */

#[test]
#[ignore = "break: the model can wipe the calendar with a hidden verb, and undo cannot bring it back"]
fn the_model_cannot_replace_the_calendar() {
    let mut rig = Rig::scripted(vec![vec![call("calendar.load", json!({ "events": [] })), ModelEvent::Round]]);
    let start = rig.world();
    rig.say("Clear my diary for me");
    rig.send(Command::Back);
    assert_eq!(rig.world(), start);
}

#[test]
#[ignore = "break: the model can move an event with undo's own verb, and undo then does nothing"]
fn everything_the_model_changes_can_be_undone() {
    let mut rig = Rig::scripted(vec![vec![call("calendar.restore", json!({ "id": "ev-dentist", "day": FRIDAY, "time": "10:00", "asking": null })), ModelEvent::Round]]);
    let start = rig.world();
    rig.say("Sort out the dentist");
    rig.send(Command::Back);
    assert_eq!(rig.world(), start);
}

/* ======== Breaks: undo ======== */

#[test]
#[ignore = "break: undoing a tick offers to retract the dentist's message, and undoing the move does not"]
fn a_correction_belongs_to_the_change_the_message_was_about() {
    let mut rig = Rig::quiet();
    rig.up_to_the_hold();
    rig.tick("t-invoice"); // while the message waits
    rig.say("Send it");
    rig.send(Command::Back);
    assert_eq!(rig.face.moments, ["Dentist → Fri 15 Jan 14:30", "Sent to Brightsmile Dental"], "only the tick is undone");
    assert_eq!(rig.face.hold, None, "the dentist was told nothing about the invoice");
    rig.send(Command::Back);
    assert!(rig.face.hold.is_some(), "now the dentist's message is out of date");
}

#[test]
#[ignore = "break: undoing a move offers to retract whatever message happened to go next"]
fn undoing_a_move_does_not_retract_an_unrelated_message() {
    let mut rig = Rig::quiet();
    rig.say("Move the gym to Friday"); // nobody else is involved
    rig.touch("mail.send", json!({ "to": "Maya", "subject": "Birthday", "body": "Happy birthday!" }));
    rig.say("Send it");
    rig.send(Command::Back);
    assert_eq!(rig.face.hold, None);
}

#[test]
#[ignore = "break: redo leaves the correction for the undo waiting, ready to send"]
fn redo_takes_the_correction_away_again() {
    let mut rig = Rig::quiet();
    rig.up_to_the_hold();
    rig.say("Send it");
    rig.send(Command::Back);
    rig.send(Command::Forward);
    assert_eq!(rig.prop("ev-dentist", "state"), "leaving", "the move is back on");
    assert_eq!(rig.face.hold, None, "so \"Nothing needs to change\" is no longer true");
}

#[test]
#[ignore = "break: redo says nobody was asked although the message went"]
fn redo_remembers_who_was_asked() {
    let mut rig = Rig::quiet();
    rig.up_to_the_hold();
    rig.say("Send it");
    let asked = rig.prop("ev-dentist", "meta");
    rig.send(Command::Back);
    rig.send(Command::Answer { yes: false }); // no correction goes
    rig.send(Command::Forward);
    assert_eq!(rig.prop("ev-dentist", "meta"), asked);
}

#[test]
#[ignore = "break: a tap while the model works swallows the model's change into its own moment"]
fn a_tap_while_luna_works_is_a_moment_of_its_own() {
    let mut rig = Rig::scripted(vec![vec![moved("ev-gym", FRIDAY, "10:00"), ModelEvent::Round]]);
    rig.put(Input::Command(hear("Find a better time for the gym", true, None)));
    rig.arrive(1); // the gym has moved, and the model is not finished
    rig.put(Input::Command(Command::Touch { verb: "tasks.set_done".into(), args: json!({ "id": "t-invoice", "done": true }) }));
    assert_eq!(rig.face.moments, ["Gym → Fri 15 Jan 10:00", "Done: Send invoice to Northwind"], "undoing the tick must not move the gym");
}

/* ======== Breaks: what the day says ======== */

#[test]
#[ignore = "break: a message to \"Maya\" goes, and her event still says nobody has asked her"]
fn someone_who_was_written_to_has_been_asked() {
    for to in ["Maya", "maya@studio.example"] {
        let mut rig = Rig::quiet();
        rig.say("What's on today?");
        rig.say("Move the design review to Friday");
        rig.touch("mail.send", json!({ "to": to, "subject": "Friday?", "body": "Could we make it Friday?" }));
        rig.say("Send it");
        assert_eq!(rig.sent(), 1);
        assert!(rig.prop("ev-review", "meta").contains("Maya Chen has been asked"), "{to}: {}", rig.prop("ev-review", "meta"));
    }
}

#[test]
#[ignore = "break: any message to someone marks their moved events as asked"]
fn an_unrelated_message_does_not_count_as_asking() {
    let mut rig = Rig::quiet();
    rig.say("Move the dentist to Friday");
    rig.touch("mail.send", json!({ "to": "Brightsmile Dental", "subject": "Invoice", "body": "Please resend my last invoice." }));
    rig.say("Send it");
    rig.say("What's on Friday?");
    assert!(rig.prop("ev-dentist", "meta").contains("not asked yet"), "{}", rig.prop("ev-dentist", "meta"));
}

#[test]
#[ignore = "break: an event put back in its own slot still says it is waiting on someone"]
fn an_event_back_where_it_was_waits_on_nobody() {
    let mut rig = Rig::quiet();
    rig.say("What's on today?");
    rig.say("Move the dentist to Friday");
    rig.touch("calendar.move", json!({ "id": "ev-dentist", "day": "2027-01-12", "time": "14:30" }));
    assert_eq!(rig.prop("ev-dentist", "state"), "set", "{}", rig.prop("ev-dentist", "meta"));
}

#[test]
#[ignore = "break: a move to 2027-1-15 or 30 February is accepted and the event vanishes from every day"]
fn a_moved_event_is_on_the_day_it_moved_to() {
    // the model writes these dates; each must be refused, or land where it says
    for (day, time) in [("2027-1-15", "10:00"), ("2027-02-30", "10:00"), (FRIDAY, "9:30")] {
        let mut rig = Rig::quiet();
        if trouble(&rig.touch("calendar.move", json!({ "id": "ev-gym", "day": day, "time": time }))) {
            continue;
        }
        rig.say("What's on Friday?");
        let rows = rig.session.stage().get("day.rows").unwrap().kids.clone();
        assert_eq!(rows, ["ev-sync", "ev-gym", "ev-lunch"], "{day} {time}, in the order the day runs");
    }
}

/* ======== Breaks: guesses ======== */

#[test]
#[ignore = "break: pointing at one thing, then another, moves the first"]
fn an_early_answer_is_dropped_when_the_pointer_has_moved_on() {
    // a model that does what the context says: "it" is whatever was pointed at when it was asked
    let mut rig = Rig::new(|request| {
        let id = if request.context.contains("means [ev-review]") { "ev-review" } else { "ev-dentist" };
        vec![moved(id, "2027-01-12", "16:00"), ModelEvent::Round]
    });
    rig.say("What's on today?");
    rig.put(Input::Command(hear("Move this to the late afternoon", false, Some("ev-review"))));
    rig.arrive(2);
    rig.send(hear("Move this to the late afternoon", true, Some("ev-dentist")));
    assert_eq!(rig.face.moments, ["Dentist → Tue 12 Jan 16:00"]);
}

#[test]
#[ignore = "break: the \"no\" at the end of a sentence is ignored when Luna has guessed early"]
fn an_early_answer_is_checked_against_the_whole_sentence() {
    let mut rig = Rig::new(|request| vec![message("Maya", &request.utterance), ModelEvent::Round]);
    rig.put(Input::Command(hear("Tell Maya Friday is", false, None)));
    rig.arrive(2);
    rig.say("Tell Maya Friday is a no");
    assert_eq!(rig.face.hold.as_ref().unwrap().1, "Tell Maya Friday is a no", "the model was only ever asked about the first half");
}

#[test]
#[ignore = "break: a cancelled sentence changes what \"it\" means"]
fn a_cancelled_sentence_leaves_it_alone() {
    let mut rig = Rig::quiet();
    rig.say("When is the dentist?");
    rig.half("Move the gym");
    rig.send(Command::Cancel);
    rig.say("Move it to Friday");
    assert_eq!(rig.face.moments, ["Dentist → Fri 15 Jan 14:30"]);
}

/* ======== Breaks: cutting in ======== */

#[test]
#[ignore = "break: a second tap on Send while Luna works stops the work and leaves it \"working\" for good"]
fn an_answer_to_nothing_does_not_strand_luna() {
    let mut rig = Rig::scripted(vec![vec![words("Nothing else today.")]]);
    rig.put(Input::Command(hear("Is there anything else", true, None)));
    rig.put(Input::Command(Command::Answer { yes: true }));
    rig.stragglers();
    assert_ne!(rig.session.state(), State::Working, "nothing is running any more");
}

#[test]
#[ignore = "break: a half-written message stays on screen after it is cut off"]
fn a_message_cut_off_while_being_written_is_taken_down() {
    let writing = ModelEvent::Writing { verb: "mail.send".into(), json: r#"{"to":"Maya","body":"Hello, cou"#.into() };
    let mut rig = Rig::scripted(vec![vec![writing, ModelEvent::Round]]);
    rig.put(Input::Command(hear("Write to Maya about dinner", true, None)));
    rig.arrive(1);
    assert_eq!(rig.face.draft.as_deref(), Some("Hello, cou"));
    rig.send(Command::Cancel);
    assert_eq!(rig.face.draft, None, "the face hides the day for as long as it has a draft");
}

/* ======== Breaks: sentences the reflexes misread ======== */

#[test]
#[ignore = "break: \"Move the dentist to Friday. No, wait.\" moves the dentist"]
fn taking_it_back_in_the_same_breath_is_heard() {
    let wrong = misread(&[
        ("Move the dentist to Friday. No, wait.", ""),
        ("Move the dentist to Friday, actually, no", ""),
        ("Move the dentist to Friday and, no, forget it", ""),
        ("Undo that. No, wait.", ""),
        ("I've done the invoice, no, sorry", ""),
    ]);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
#[ignore = "break: \"Did I send the invoice?\" ticks the invoice"]
fn a_question_changes_nothing() {
    let wrong = misread(&[
        ("Did I send the invoice?", ""),
        ("Did you book the flights to Lisbon?", ""),
        ("Is the invoice done?", ""),
        ("Can you check the invoice?", ""),
        ("Can I move the dentist to Friday?", ""),
        ("Could I move the dentist to Friday?", ""),
        ("Is it OK to move the dentist to Friday?", ""),
        ("Can I undo that?", ""),
        ("Can I take that back?", ""),
    ]);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
#[ignore = "break: \"I put the dentist on Friday\" moves the dentist"]
fn saying_what_happened_or_where_to_go_changes_nothing() {
    let wrong = misread(&[("I put the dentist on Friday", ""), ("I put it back", ""), ("Take me back", "")]);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
#[ignore = "break: \"ten to three\" is heard as three o'clock"]
fn a_spoken_time_is_the_time_that_was_said() {
    let wrong = misread(&[
        ("Move the dentist to ten to three", "Dentist → Tue 12 Jan 14:50"),
        ("Move the dentist to three ten", "Dentist → Tue 12 Jan 15:10"),
        ("Move the dentist to 3 15", "Dentist → Tue 12 Jan 15:15"),
        ("Move dinner with Sam to eight", "Dinner with Sam → Tue 12 Jan 20:00"),
        ("Move the gym to six", "Gym → Wed 13 Jan 06:00"),
        ("Move lunch to Thursday for two", "Lunch with Dev → Thu 14 Jan 12:30"),
    ]);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
#[ignore = "break: \"the Tuesday design review\" moves to next Tuesday"]
fn a_day_that_names_the_thing_is_not_where_it_goes() {
    let wrong = misread(&[
        ("Move the Tuesday design review to two", "Design review with Maya → Tue 12 Jan 14:00"),
        ("Move the meeting this Friday to ten", "Weekly sync → Fri 15 Jan 10:00"),
        ("Move to Thursday the Friday lunch", "Lunch with Dev → Thu 14 Jan 12:30"),
    ]);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
#[ignore = "break: \"What time is it?\" is answered with the time of the dentist"]
fn the_time_is_not_the_time_of_the_last_thing() {
    let mut rig = Rig::quiet();
    rig.say("When is the dentist?");
    let events = rig.say("What time is it?");
    let answer = events.iter().find_map(|e| if let Event::Glance { glance, .. } = e { Some(glance.title.clone()) } else { None });
    assert_eq!(answer, None);
}
