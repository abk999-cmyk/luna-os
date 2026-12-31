//! Views: faces generated from data.
//!
//! A view reads through the same verbs the model uses and describes what should be on the
//! Stage. Whenever data changes, open views are described again and only the difference
//! is sent to the face. That is why a tap, an undo and a model call all update the screen
//! the same way, and why none of them needs the model to redraw anything.

use crate::capability::Registry;
use crate::date::Date;
use crate::stage::Tree;
use serde_json::{Value, json};

pub trait View: Send {
    /// Also the id of the view's object on the Stage.
    fn name(&self) -> &'static str;
    fn project(&self, caps: &mut Registry) -> Tree;
}

/// Everything a view reads is a list; a failed read shows as an empty one.
fn read(caps: &mut Registry, verb: &str, args: Value) -> Vec<Value> {
    caps.call(verb, &args).ok().and_then(|o| o.result.as_array().cloned()).unwrap_or_default()
}

fn text<'a>(item: &'a Value, key: &str) -> &'a str {
    item.get(key).and_then(Value::as_str).unwrap_or("")
}

fn count(n: usize, one: &str, many: &str) -> String {
    const WORDS: [&str; 11] = ["no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"];
    let number = WORDS.get(n).map_or_else(|| n.to_string(), |w| w.to_string());
    format!("{number} {}", if n == 1 { one } else { many })
}

fn capital(s: &str) -> String {
    let mut chars = s.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// The day at a glance: the week, today's events, open tasks, mail waiting on you.
pub struct Today {
    pub day: Date,
}

impl View for Today {
    fn name(&self) -> &'static str {
        "today"
    }

    fn project(&self, caps: &mut Registry) -> Tree {
        let today = self.day.iso();
        let events = read(caps, "calendar.list", json!({ "day": today }));
        let tasks = read(caps, "tasks.list", json!({}));
        let mail = read(caps, "mail.needs_reply", json!({}));

        let week: Vec<Value> = (0..5)
            .map(|i| {
                let day = self.day.monday().plus(i);
                let marks: Vec<Value> = read(caps, "calendar.list", json!({ "day": day.iso() })).iter().map(|e| json!({ "id": e["id"], "state": e["state"] })).collect();
                json!({ "d": day.day_short(), "n": day.day_of_month(), "today": day == self.day, "marks": marks })
            })
            .collect();

        let open: Vec<&Value> = tasks.iter().filter(|t| t["done"] != true).collect();
        let due: Vec<&str> = open.iter().filter(|t| t["due"] == today.as_str()).map(|t| text(t, "title")).collect();
        let settled = events.iter().filter(|e| e["state"] != "leaving").count();
        let lead = match settled {
            0 => "A clear day.",
            1..=4 => "A light day.",
            _ => "A full day.",
        };
        let deadline = match due.as_slice() {
            [] => "no deadlines".to_string(),
            [one] => format!("one deadline: {one}"),
            many => count(many.len(), "deadline", "deadlines"),
        };
        let rest = format!("{} on the calendar, {} owed, and {deadline}.", capital(&count(settled, "thing", "things")), count(mail.len(), "reply", "replies"));

        Tree::new("today", "object")
            .prop("kicker", self.day.long())
            .kid(Tree::new("today.lede", "lede").prop("lead", lead).prop("rest", rest))
            .kid(Tree::new("today.week", "week").prop("days", week))
            .kid(Tree::new("today.calendar", "section").prop("label", "Calendar").kids(events.iter().map(|e| {
                let row = Tree::new(text(e, "id"), "event").prop("time", text(e, "time")).prop("title", text(e, "title")).prop("state", text(e, "state"));
                match (text(e, "state"), Date::parse(text(e, "to_day"))) {
                    // still here, but asking to move: say so instead of pretending it is settled
                    ("leaving", Some(to)) => row.prop("meta", format!("Asking {} for {} {}", text(&e["asking"], "who"), to.short(), text(e, "to_time"))),
                    _ => row.prop("meta", text(e, "place")),
                }
            })))
            .kid(Tree::new("today.tasks", "section").prop("label", "To do").kids(tasks.iter().map(|t| {
                let row = Tree::new(text(t, "id"), "task").prop("title", text(t, "title")).prop("done", t["done"] == true);
                if t["due"] == today.as_str() { row.prop("meta", "due today") } else { row }
            })))
            .kid(Tree::new("today.mail", "section").prop("label", "Waiting on you").kids(mail.iter().map(|m| Tree::new(text(m, "id"), "mail").prop("from", text(m, "from")).prop("title", text(m, "subject")))))
    }
}

/// Requests Luna can answer without the model, straight from what it hears, even before
/// the sentence ends. Returns the view to open.
pub fn reflex(heard: &str) -> Option<&'static str> {
    let h = heard.to_lowercase();
    let asks_about_the_day = h.contains("on my plate") || h.contains("my day") || (h.contains("what") && h.contains("today"));
    asks_about_the_day.then_some("today")
}
