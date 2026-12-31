//! Views: faces generated from data.
//!
//! A view reads through the same verbs the model uses and describes what should be on the
//! Stage. Whenever data changes, the open view is described again and only the difference
//! is sent to the face. That is why a tap, an undo and a model call all update the screen
//! the same way, and why none of them needs the model to redraw anything.

use crate::capability::Registry;
use crate::date::Date;
use crate::stage::Tree;
use serde_json::{Value, json};

/// The id of the day on the Stage.
pub const DAY: &str = "day";

/// The id of a capability's page on the Stage. Only one thing is on the Stage at a time.
pub const PAGE: &str = "page";

/* The blocks a capability builds its pages from. The face draws exactly these and nothing
   else, so a new capability needs no new face. Ids must be stable: a block that keeps its id
   is changed in place, and one that loses it leaves. */

/// A page: a title in the headline face and one quiet line about it. An empty `meta` is fine.
pub fn page(title: &str, meta: &str) -> Tree {
    Tree::new(PAGE, "page").prop("title", title).prop("meta", meta)
}

/// Running text, set to be read. Paragraphs are separated by a blank line. With `copy`, the
/// face offers to copy it.
pub fn prose(id: &str, text: &str, copy: bool) -> Tree {
    Tree::new(id, "prose").prop("text", text).prop("copy", copy)
}

/// One line in a list: a short word on the left ("PDF", "2"), what it is, and a quiet detail.
pub fn item(id: &str, lead: &str, title: &str, meta: &str) -> Tree {
    Tree::new(id, "item").prop("lead", lead).prop("title", title).prop("meta", meta)
}

/// A quiet closing line, such as where an answer came from.
pub fn note(id: &str, text: &str) -> Tree {
    Tree::new(id, "note").prop("text", text)
}

/// Makes a block run a verb when it is touched, without the model.
pub fn tap(block: Tree, verb: &str, args: Value) -> Tree {
    block.prop("tap", json!({ "verb": verb, "args": args }).to_string())
}

/// Everything a view reads is a list; a failed read shows as an empty one.
pub fn read(caps: &mut Registry, verb: &str, args: Value) -> Vec<Value> {
    caps.call(verb, &args).ok().and_then(|o| o.result.as_array().cloned()).unwrap_or_default()
}

pub fn text<'a>(item: &'a Value, key: &str) -> &'a str {
    item.get(key).and_then(Value::as_str).unwrap_or("")
}

/// "Brightsmile Dental has not been asked", or "has been asked".
pub fn agreement(asking: &Value) -> String {
    format!("{} {}", text(asking, "who"), if asking["asked"] == true { "has been asked" } else { "not asked yet" })
}

/// One day as Luna sees it: a sentence with an opinion, then one column in the order the day
/// runs. What cannot wait comes first; replies owed sit in the first real gap.
pub fn day(day: Date, today: Date, caps: &mut Registry) -> Tree {
    let events = read(caps, "calendar.list", json!({ "day": day.iso() }));
    let due: Vec<Value> = read(caps, "tasks.list", json!({})).into_iter().filter(|t| t["due"] == day.iso().as_str()).collect();
    let replies = if day == today { read(caps, "mail.needs_reply", json!({})) } else { Vec::new() };

    let mut rows: Vec<Tree> = due.iter().map(|t| Tree::new(text(t, "id"), "task").prop("title", text(t, "title")).prop("meta", "Due today").prop("done", t["done"] == true)).collect();
    let mut replies: Vec<Tree> = replies.iter().map(|m| Tree::new(text(m, "id"), "mail").prop("title", text(m, "subject")).prop("meta", format!("{} is waiting for a reply", text(m, "from")))).collect();
    for (i, e) in events.iter().enumerate() {
        let meta = match (text(e, "state"), Date::parse(text(e, "to_day"))) {
            ("leaving", Some(to)) => format!("To {} {} · {}", to.short(), text(e, "to_time"), agreement(&e["asking"])),
            ("asking", _) => agreement(&e["asking"]),
            _ => text(e, "place").to_string(),
        };
        rows.push(Tree::new(text(e, "id"), "event").prop("time", text(e, "time")).prop("title", text(e, "title")).prop("meta", meta).prop("state", text(e, "state")));
        let gap = events.get(i + 1).is_none_or(|next| minutes(next) >= minutes(e) + e["minutes"].as_u64().unwrap_or(0) + 60);
        if gap {
            rows.append(&mut replies);
        }
    }
    rows.append(&mut replies);

    let lead = match events.iter().filter(|e| e["state"] == "set").count() {
        0 => "A clear day.",
        1..=4 => "A light day.",
        _ => "A full day.",
    };
    let urgent: Vec<&str> = due.iter().filter(|t| t["done"] != true).map(|t| text(t, "title")).collect();
    let rest = match urgent.as_slice() {
        [] => "Nothing is pressing.".to_string(),
        [one] => format!("Only one thing can’t wait: {}.", lower_first(one)),
        many => format!("{} things can’t wait.", many.len()),
    };
    Tree::new(DAY, "day").prop("title", day.long()).kid(Tree::new("day.lede", "lede").prop("lead", lead).prop("rest", rest)).kid(Tree::new("day.rows", "rows").kids(rows))
}

fn minutes(event: &Value) -> u64 {
    let (h, m) = text(event, "time").split_once(':').unwrap_or(("0", "0"));
    h.parse::<u64>().unwrap_or(0) * 60 + m.parse::<u64>().unwrap_or(0)
}

fn lower_first(s: &str) -> String {
    let mut chars = s.chars();
    chars.next().map_or_else(String::new, |c| c.to_lowercase().chain(chars).collect())
}
