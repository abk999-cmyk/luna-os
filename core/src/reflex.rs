//! Reflexes: everyday requests understood on the machine, with no model and no network.
//!
//! The rule that keeps this safe: a reflex acts only on words it has accounted for completely.
//! One word it does not know ("move the dentist to the *afternoon*") and the whole thing
//! goes to the model instead. A sentence may continue ("... and tell them"); the part up to
//! the "and" is handled here and the rest is passed on.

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
    pub is_task: bool,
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

const FILLER: [&str; 44] = [
    "the", "my", "to", "on", "at", "a", "of", "for", "is", "are", "i", "im", "me", "you", "um", "uh", "er", "hmm", "oh", "so", "like", "please", "can", "could", "luna", "hey", "ok", "okay", "just", "actually", "wait", "no",
    "sorry", "mean", "instead", "thing", "appointment", "meeting", "right", "well", "its", "theres", "there", "id",
];
const PRONOUN: [&str; 3] = ["it", "this", "that"];
const WEEKDAYS: [&str; 7] = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];
const NUMBERS: [&str; 12] = ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];

/// The words that carry meaning, in order. Two hearings with the same gist ask the same thing.
pub fn gist(heard: &str) -> Vec<String> {
    words(heard).into_iter().filter(|w| !has(&FILLER, w)).collect()
}

fn has(set: &[&str], word: &str) -> bool {
    set.contains(&word)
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

/// "10", "ten", "3:30", "3pm". Small hours without am or pm mean the afternoon.
fn time(word: &str, next: Option<&str>) -> Option<String> {
    let (word, glued) = match word.strip_suffix("am").or_else(|| word.strip_suffix("pm")) {
        Some(number) if !number.is_empty() => (number, Some(&word[number.len()..])),
        _ => (word, None),
    };
    let (hour, minute) = word.split_once(':').unwrap_or((word, "0"));
    let hour: u32 = NUMBERS.iter().position(|n| *n == hour).map(|n| n as u32 + 1).or_else(|| hour.parse().ok())?;
    let minute: u32 = minute.parse().ok()?;
    let hour = match glued.or(next) {
        Some("am") if hour <= 12 => hour % 12,
        Some("pm") if hour <= 12 => hour % 12 + 12,
        _ if (1..8).contains(&hour) => hour + 12,
        _ => hour,
    };
    (hour < 24 && minute < 60).then(|| format!("{hour:02}:{minute:02}"))
}

/// Understands as much of the sentence as it safely can.
pub fn understand(heard: &str, setting: &Setting, decisions: &mut Decisions, count: bool) -> Heard {
    let said = words(heard);
    let whole = act(&said, setting, decisions);
    let (act, rest) = match whole {
        Some(act) => (Some(act), String::new()),
        // otherwise the longest beginning, up to an "and" or a "then", that is understood completely
        None => (1..said.len())
            .rev()
            .filter(|i| has(&["and", "then"], &said[*i]))
            .find_map(|i| act(&said[..i], setting, decisions).map(|act| (Some(act), said[i + 1..].join(" "))))
            .unwrap_or_else(|| (None, said.join(" "))),
    };
    decisions.ask(&Question { ask: Ask::NeedsModel, heard: &rest, options: &["no", "yes"] }, count);
    Heard { act, rest }
}

fn act(said: &[String], setting: &Setting, decisions: &mut Decisions) -> Option<Act> {
    let any = |set: &[&str]| said.iter().any(|w| has(set, w));
    let last_day = said.iter().rev().find_map(|w| day(w, setting.today));
    let is_day = |w: &str| day(w, setting.today).is_some();

    // "undo that", "put it back"
    if (any(&["undo"]) || (any(&["back"]) && any(&["put", "take", "pull"]))) && said.iter().all(|w| has(&["undo", "back", "put", "take", "pull"], w) || has(&PRONOUN, w) || has(&FILLER, w)) {
        return Some(Act::Undo);
    }

    // "what's on my plate today", "how does Thursday look, no, Friday"
    const QUESTION: [&str; 6] = ["what", "whats", "how", "hows", "show", "does"];
    const DAYLIKE: [&str; 5] = ["plate", "day", "calendar", "schedule", "agenda"];
    const LOOSE: [&str; 9] = ["look", "looking", "looks", "have", "got", "do", "ive", "happening", "going"];
    if any(&QUESTION) && (any(&DAYLIKE) || last_day.is_some()) && said.iter().all(|w| has(&QUESTION, w) || has(&DAYLIKE, w) || has(&LOOSE, w) || has(&FILLER, w) || is_day(w)) {
        return Some(Act::Day(last_day.unwrap_or(setting.today)));
    }

    const MOVE: [&str; 5] = ["move", "push", "shift", "reschedule", "put"];
    const TICK: [&str; 12] = ["tick", "done", "finished", "check", "complete", "completed", "mark", "did", "ive", "off", "as", "with"];
    const WHEN: [&str; 4] = ["when", "whens", "what", "time"];
    let moving = any(&MOVE);
    let ticking = any(&["tick", "done", "finished", "check", "complete", "completed", "did"]);
    let asking = any(&["when", "whens"]) || (any(&["what"]) && any(&["time"]));
    if [moving, ticking, asking].iter().filter(|x| **x).count() != 1 {
        return None;
    }

    // Which thing? The words that name it, or a pronoun for what is in focus.
    let pool: Vec<&Item> = setting.items.iter().filter(|i| i.is_task == ticking).collect();
    let titles: Vec<&str> = pool.iter().map(|i| i.title.as_str()).collect();
    let named = said.iter().any(|w| w.len() >= 3 && !has(&FILLER, w) && titles.iter().any(|t| words(t).contains(w)));
    let item = if named {
        let chosen = decisions.ask(&Question { ask: Ask::WhichItem, heard: &said.join(" "), options: &titles }, false)?;
        pool[chosen]
    } else if any(&PRONOUN) {
        pool.iter().find(|i| Some(i.id.as_str()) == setting.focus).copied()?
    } else {
        return None;
    };
    let own = words(&item.title);

    let mut at = None;
    for (i, word) in said.iter().enumerate() {
        let next = said.get(i + 1).map(String::as_str);
        let known = has(&FILLER, word) || has(&PRONOUN, word) || own.contains(word);
        let known = known
            || if moving {
                if let Some(t) = time(word, next) {
                    at = Some(t); // the last one said wins
                    true
                } else {
                    has(&MOVE, word) || is_day(word) || has(&["am", "pm", "oclock"], word)
                }
            } else {
                has(if ticking { &TICK } else { &WHEN }, word)
            };
        if !known {
            return None;
        }
    }
    let id = item.id.clone();
    if moving {
        (last_day.is_some() || at.is_some()).then_some(Act::Move { id, day: last_day, time: at })
    } else if ticking {
        Some(Act::Tick(id))
    } else {
        Some(Act::When(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decide::Rulebook;

    fn hear(text: &str, focus: Option<&str>) -> Heard {
        let item = |id: &str, title: &str, is_task| Item { id: id.into(), title: title.into(), is_task };
        let items = [item("dentist", "Dentist", false), item("review", "Design review with Maya", false), item("walk", "Walkthrough with Maya", false), item("invoice", "Send invoice to Northwind", true)];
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
            "Write to Maya",
            "",
        ] {
            assert_eq!(hear(text, None).act, None, "{text}");
        }
    }
}
