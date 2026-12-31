//! Reflexes: everyday requests understood on the machine, with no model and no network.
//!
//! Two rules keep this safe. A reflex acts only on words it has accounted for completely: one
//! word it does not know ("move the dentist to the *afternoon*") and the whole thing goes to
//! the model instead. And it changes something only when asked to: a question, a story about
//! what happened, or a request taken back at the end changes nothing. A sentence may continue
//! ("... and tell them"); the part up to the "and" is handled here and the rest is passed on.

use crate::date::Date;
use crate::decide::{Ask, Decisions, Question, words};

#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    /// Show a day.
    Day(Date),
    /// Say when something is.
    When(String),
    /// Move an event. A missing day or time stays as it is.
    Move { id: String, day: Option<Date>, time: Option<String> },
    /// Tick a task.
    Tick(String),
    Undo,
}

/// Something on the calendar or the task list that a sentence could mean.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub id: String,
    pub title: String,
    /// The day and the hour an event is at now. A task has neither.
    pub at: Option<(Date, u32)>,
}

pub struct Setting<'a> {
    pub today: Date,
    pub items: &'a [Item],
    /// What "it" and "this" mean: the thing pointed at, or else the last thing discussed.
    pub focus: Option<&'a str>,
}

/// What a sentence came to: the act, if one was understood, and the words left for the model.
#[derive(Debug, Clone, PartialEq)]
pub struct Heard {
    pub act: Option<Act>,
    pub rest: String,
}

/// Courtesies and hesitations, which change nothing wherever they come.
const SOFT: [&str; 15] = ["um", "uh", "er", "hmm", "oh", "so", "like", "please", "luna", "hey", "ok", "okay", "just", "well", "right"];
/// A change of mind. What comes next replaces what was said; if nothing does, it is taken back.
const TURN: [&str; 5] = ["no", "wait", "actually", "sorry", "mean"];
/// Words around the name of a thing.
const NAMING: [&str; 6] = ["the", "my", "a", "thing", "appointment", "meeting"];
/// The small words of a question.
const SMALL: [&str; 18] = ["to", "on", "at", "of", "for", "is", "are", "i", "im", "me", "you", "can", "could", "instead", "its", "theres", "there", "id"];
/// After an "and", these may undo or limit what came before it.
const DOUBT: [&str; 14] = ["no", "not", "dont", "wait", "actually", "stop", "cancel", "forget", "never", "scratch", "leave", "undo", "if", "unless"];
const PRONOUN: [&str; 3] = ["it", "this", "that"];
const WEEKDAYS: [&str; 7] = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];
const NUMBERS: [&str; 12] = ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];

fn has(set: &[&str], word: &str) -> bool {
    set.contains(&word)
}

fn filler(word: &str) -> bool {
    has(&SOFT, word) || has(&TURN, word) || has(&NAMING, word) || has(&SMALL, word)
}

/// Whether half a sentence already says enough to be worth asking the model about. Nobody
/// ends on "to" or "the", so more is coming.
pub fn worth_asking(heard: &str) -> bool {
    let said = words(heard);
    said.iter().filter(|w| !filler(w)).count() >= 3 && !said.last().is_some_and(|w| has(&["to", "on", "at", "for", "the", "a", "my", "and", "then", "no", "wait"], w))
}

/// A day named by one word. A weekday is the next one to come.
fn day(word: &str, today: Date) -> Option<Date> {
    match word {
        "today" => Some(today),
        "tomorrow" => Some(today.plus(1)),
        _ => WEEKDAYS.iter().position(|d| *d == word).map(|d| {
            let ahead = (d as i64 - today.weekday() as i64).rem_euclid(7);
            today.plus(if ahead == 0 { 7 } else { ahead })
        }),
    }
}

/// "10", "ten", "3:30", "3pm", "3 pm", with how many of the words after it belong to it.
/// Without am or pm, an hour counts only if it can mean one thing: six to eight could be
/// either end of the day, unless the event is already an evening one.
fn time(word: &str, next: Option<&str>, evening: bool) -> Option<(String, usize)> {
    let (number, glued) = ["am", "pm"].iter().find_map(|half| Some((word.strip_suffix(half)?, Some(*half)))).unwrap_or((word, None));
    let next = next.filter(|n| glued.is_none() && has(&["am", "pm", "oclock"], n));
    let (hour, minute) = number.split_once(':').unwrap_or((number, "00"));
    let hour: u32 = NUMBERS.iter().position(|n| *n == hour).map(|n| n as u32 + 1).or_else(|| hour.parse().ok())?;
    let minute: u32 = minute.parse().ok().filter(|m| *m < 60 && minute.len() == 2)?;
    let hour = match (glued.or(next), hour) {
        (Some("am"), 1..=12) => hour % 12,
        (Some("pm"), 1..=12) => hour % 12 + 12,
        (Some("am" | "pm"), _) => return None,
        (_, 1..=5) => hour + 12,
        (_, 6..=10) if evening => hour + 12,
        (_, 9..=11) if !evening => hour,
        (_, 12) => 12,
        (_, 13..=23) if number.contains(':') => hour,
        _ => return None,
    };
    Some((format!("{hour:02}:{minute:02}"), usize::from(next.is_some())))
}

/// Understands as much of the sentence as it safely can.
pub fn understand(heard: &str, setting: &Setting, decisions: &mut Decisions, count: bool) -> Heard {
    let said = words(heard);
    let said: Vec<&str> = said.iter().map(String::as_str).collect();
    let question = heard.contains('?');
    let (act, rest) = match act(&said, question, setting, decisions) {
        Some(act) => (Some(act), String::new()),
        // otherwise the longest beginning, up to an "and" or a "then", that is understood completely
        None => (1..said.len())
            .rev()
            .filter(|i| has(&["and", "then"], said[*i]) && !said[i + 1..].iter().any(|w| has(&DOUBT, w)))
            .find_map(|i| act(&said[..i], question, setting, decisions).filter(|act| *act != Act::Undo).map(|act| (Some(act), said[i + 1..].join(" "))))
            .unwrap_or_else(|| (None, said.join(" "))),
    };
    decisions.ask(&Question { ask: Ask::NeedsModel, heard: &rest, options: &["no", "yes"] }, count);
    Heard { act, rest }
}

fn act(said: &[&str], question: bool, setting: &Setting, decisions: &mut Decisions) -> Option<Act> {
    if let Some(look) = looking(said, setting, decisions) {
        return Some(look);
    }
    let (said, polite) = opening(said);
    if question && !polite {
        return None; // "Move it to Friday?" wonders; "Can you move it to Friday?" asks
    }
    let verb = *said.first()?;
    let undoing = verb == "undo" || (has(&["put", "take", "pull"], verb) && said.contains(&"back"));
    if undoing && said[1..].iter().all(|w| *w == "back" || has(&PRONOUN, w) || has(&SOFT, w)) {
        return Some(Act::Undo);
    }
    if has(&["move", "push", "shift", "reschedule", "put"], verb) { moving(&said[1..], setting, decisions) } else { ticking(said, setting, decisions) }
}

/// Drops the courtesies before a request, and says whether they made it one ("can you ...").
fn opening<'a, 'b>(mut said: &'a [&'b str]) -> (&'a [&'b str], bool) {
    let mut polite = false;
    loop {
        said = match said {
            ["can" | "could", "you", rest @ ..] => {
                polite = true;
                rest
            }
            ["id", "like", "to", rest @ ..] => rest,
            [word, rest @ ..] if has(&SOFT, word) || has(&TURN, word) => rest,
            _ => return (said, polite),
        }
    }
}

/// Questions about a day or an event. They change nothing, so the order of the words is free.
fn looking(said: &[&str], setting: &Setting, decisions: &mut Decisions) -> Option<Act> {
    let any = |set: &[&str]| said.iter().any(|w| has(set, w));

    // "what's on my plate today", "how does Thursday look, no, Friday"
    const QUESTION: [&str; 6] = ["what", "whats", "how", "hows", "show", "does"];
    const DAYLIKE: [&str; 5] = ["plate", "day", "calendar", "schedule", "agenda"];
    const LOOSE: [&str; 9] = ["look", "looking", "looks", "have", "got", "do", "ive", "happening", "going"];
    let last_day = said.iter().rev().find_map(|w| day(w, setting.today));
    let known = |w: &str| has(&QUESTION, w) || has(&DAYLIKE, w) || has(&LOOSE, w) || filler(w) || day(w, setting.today).is_some();
    if any(&QUESTION) && (any(&DAYLIKE) || last_day.is_some()) && said.iter().all(|w| known(w)) {
        return Some(Act::Day(last_day.unwrap_or(setting.today)));
    }

    // "when's the dentist"; but "what time is it" is about the clock
    let when = any(&["when", "whens"]);
    if !when && !(any(&["what"]) && any(&["time"]) && !any(&PRONOUN)) {
        return None;
    }
    let item = which(said, false, setting, decisions)?;
    let own = words(&item.title);
    let known = |w: &str| has(&["when", "whens", "what", "time"], w) || filler(w) || has(&PRONOUN, w) || own.iter().any(|o| o == w);
    said.iter().all(|w| known(w)).then(|| Act::When(item.id.clone()))
}

/// The event or task these words name, or what "it" means if they name none.
fn which<'a>(said: &[&str], task: bool, setting: &Setting<'a>, decisions: &mut Decisions) -> Option<&'a Item> {
    let pool: Vec<&Item> = setting.items.iter().filter(|i| i.at.is_none() == task).collect();
    let titles: Vec<&str> = pool.iter().map(|i| i.title.as_str()).collect();
    if said.iter().any(|w| w.len() >= 3 && !filler(w) && titles.iter().any(|t| words(t).iter().any(|own| own == w))) {
        return decisions.ask(&Question { ask: Ask::WhichItem, heard: &said.join(" "), options: &titles }, false).map(|chosen| pool[chosen]);
    }
    // the "this" of "this Friday" points at no thing
    let points = said.iter().enumerate().any(|(i, w)| has(&PRONOUN, w) && !said.get(i + 1).is_some_and(|next| day(next, setting.today).is_some()));
    pool.into_iter().find(|i| points && Some(i.id.as_str()) == setting.focus)
}

/// "[move] the Friday lunch to Thursday at two": first the thing, then where it goes. A day
/// before the "to" only describes the thing, and has to fit it.
fn moving(said: &[&str], setting: &Setting, decisions: &mut Decisions) -> Option<Act> {
    (1..said.len()).filter(|i| has(&["to", "on", "at", "for"], said[*i])).find_map(|i| {
        let (thing, to) = said.split_at(i);
        let item = which(thing, false, setting, decisions)?;
        let (now, hour) = item.at?;
        let own = words(&item.title);
        let describes = |w: &str| own.iter().any(|o| o == w) || has(&NAMING, w) || has(&PRONOUN, w) || has(&SOFT, w) || day(w, setting.today) == Some(now) || WEEKDAYS[now.weekday()] == w;
        if !thing.iter().all(|w| describes(w)) {
            return None;
        }
        let (day, time) = destination(to, setting.today, hour >= 17)?;
        Some(Act::Move { id: item.id.clone(), day, time })
    })
}

/// "to Thursday at ten, no, Friday". A second day or time needs a change of mind before it:
/// "ten to three" and "three ten" are not two times but one that is not understood here.
fn destination(mut said: &[&str], today: Date, evening: bool) -> Option<(Option<Date>, Option<String>)> {
    let (mut on, mut at) = (None, None);
    let mut turned = false; // a change of mind with nothing in its place yet
    let mut led = false; // a bare number is a time only after "to" or "at"
    while let [word, rest @ ..] = said {
        said = rest;
        let next = rest.first().copied();
        match *word {
            "to" if (on.is_some() || at.is_some()) && !turned => return None, // "at three to Friday": which is where it goes?
            "to" | "at" if next.is_some() => led = true,
            "on" if next.is_some() => led = false,
            // "for Friday", but not "for two"
            "for" | "this" if next.is_some_and(|n| day(n, today).is_some()) => {}
            "i" if next == Some("mean") => {}
            "instead" => {}
            w if has(&SOFT, w) => {}
            w if has(&TURN, w) => turned = true,
            w => {
                if let Some(day) = day(w, today) {
                    if on.replace(day).is_some() && !turned {
                        return None;
                    }
                } else {
                    let (time, more) = time(w, next, evening)?;
                    let bare = more == 0 && (w.chars().all(char::is_numeric) || has(&NUMBERS, w));
                    if (bare && !led && !turned) || (at.replace(time).is_some() && !turned) {
                        return None;
                    }
                    said = &rest[more..];
                }
                (turned, led) = (false, false);
            }
        }
    }
    (!turned && (on.is_some() || at.is_some())).then_some((on, at))
}

/// "tick the invoice", "check it off", "I've done the invoice", "the invoice is done".
fn ticking(said: &[&str], setting: &Setting, decisions: &mut Decisions) -> Option<Act> {
    const DONE: [&str; 4] = ["done", "finished", "completed", "complete"];
    let any = |set: &[&str]| said.iter().any(|w| has(set, w));
    let ticks = match *said.first()? {
        "tick" | "done" | "finished" | "completed" => true,
        "check" => any(&["off"]), // "check the invoice" asks for a look at it
        "mark" => any(&DONE) || any(&["off"]),
        "i" | "ive" | "im" => any(&["done", "finished", "completed", "did"]),
        "is" | "did" => false,
        _ => has(&DONE, said[said.len() - 1]) && said.iter().position(|w| *w == "is").is_none_or(|i| i + 2 == said.len()),
    };
    let item = which(said, true, setting, decisions).filter(|_| ticks)?;
    let own = words(&item.title);
    let known = |w: &str| {
        has(&["tick", "check", "mark", "off", "as", "with", "is", "i", "ive", "im", "did"], w) || has(&DONE, w) || has(&NAMING, w) || has(&PRONOUN, w) || has(&SOFT, w) || own.iter().any(|o| o == w)
    };
    said.iter().all(|w| known(w)).then(|| Act::Tick(item.id.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decide::Rulebook;

    fn hear(text: &str, focus: Option<&str>) -> Heard {
        let item = |id: &str, title: &str, at: Option<(&str, u32)>| Item { id: id.into(), title: title.into(), at: at.map(|(day, hour)| (on(day), hour)) };
        let items = [
            item("dentist", "Dentist", Some(("2027-01-12", 14))),
            item("review", "Design review with Maya", Some(("2027-01-12", 11))),
            item("walk", "Walkthrough with Maya", Some(("2027-01-14", 10))),
            item("dinner", "Dinner with Sam", Some(("2027-01-15", 18))),
            item("invoice", "Send invoice to Northwind", None),
        ];
        let setting = Setting { today: Date::parse("2027-01-12").unwrap(), items: &items, focus };
        understand(text, &setting, &mut Decisions::new(Rulebook), true)
    }
    fn on(iso: &str) -> Date {
        Date::parse(iso).unwrap()
    }
    fn moved(id: &str, day: Option<&str>, time: Option<&str>) -> Option<Act> {
        Some(Act::Move { id: id.into(), day: day.map(on), time: time.map(String::from) })
    }

    #[test]
    fn everyday_requests_need_no_model() {
        for (text, focus, act) in [
            ("What's on my plate today?", None, Some(Act::Day(on("2027-01-12")))),
            ("um, what does Thursday, no wait, Friday look like", None, Some(Act::Day(on("2027-01-15")))),
            ("Move the dentist to Thursday… no, Friday.", None, moved("dentist", Some("2027-01-15"), None)),
            ("Move the dentist to Friday at 3 p.m.", None, moved("dentist", Some("2027-01-15"), Some("15:00"))),
            ("move it to ten", Some("dentist"), moved("dentist", None, Some("10:00"))),
            ("push the design review to tomorrow at 9:30", None, moved("review", Some("2027-01-13"), Some("09:30"))),
            ("I've done the invoice", None, Some(Act::Tick("invoice".into()))),
            ("When's the dentist?", None, Some(Act::When("dentist".into()))),
            ("put it back", None, Some(Act::Undo)),
            ("Can you move the dentist to Friday?", None, moved("dentist", Some("2027-01-15"), None)),
            ("Could you please reschedule my dentist appointment for tomorrow at four o'clock?", None, moved("dentist", Some("2027-01-13"), Some("16:00"))),
            ("No, wait, move it to Friday at three, no, four", Some("dentist"), moved("dentist", Some("2027-01-15"), Some("16:00"))),
            ("Move the Friday dinner to eight", None, moved("dinner", None, Some("20:00"))),
            ("Move the design review to 3pm tomorrow instead", None, moved("review", Some("2027-01-13"), Some("15:00"))),
            ("The invoice is done", None, Some(Act::Tick("invoice".into()))),
            ("Can you mark the invoice as done?", None, Some(Act::Tick("invoice".into()))),
            ("check it off", Some("invoice"), Some(Act::Tick("invoice".into()))),
        ] {
            assert_eq!(hear(text, focus), Heard { act, rest: String::new() }, "{text}");
        }
    }

    #[test]
    fn the_part_after_and_goes_to_the_model() {
        assert_eq!(hear("Move it to Friday and tell them", Some("dentist")), Heard { act: moved("dentist", Some("2027-01-15"), None), rest: "tell them".into() });
    }

    #[test]
    fn one_unknown_word_and_the_reflex_steps_aside() {
        for text in [
            "Move the dentist to the afternoon",
            "Don't move the dentist to Friday",
            "Move the dentist to Friday next week",
            "Move the one with Maya to Friday",
            "Move it to Friday",
            "Move everything to Friday",
            "Should I move the dentist to Friday",
            "What should I do about today",
            "Undo the last three things",
            "Move the dentist to Friday?",
            "Undo that?",
            "Check the invoice",
            "The invoice, is it done",
            "Move the Thursday dentist to Friday",
            "Move the dentist to seven",
            "Move the dentist at three to Friday",
            "Move the dentist to Friday at",
            "Move the dentist to Friday and tell them, no, don't",
            "Undo that and tell them",
            "What time is it?",
            "Write to Maya",
            "",
        ] {
            assert_eq!(hear(text, None).act, None, "{text}");
        }
    }
}
