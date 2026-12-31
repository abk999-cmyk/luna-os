//! Calendar: Luna's own copy of the week, held in memory. It starts as a made-up week. A
//! read-only copy of a real one can be loaded over it; changes are made to this copy only
//! and nothing is ever written back.
//!
//! A move that needs someone else to agree is not shown as settled: the old slot stays
//! visible until they do, and the event says whether they have even been asked.

use crate::capability::{Capability, Kind, Outcome, Verb, input};
use crate::date::{Date, mentioned};
use crate::decide::{same_name, words};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    day: String,
    time: String,
    minutes: u32,
    title: String,
    place: String,
    /// Who else is involved and would have to agree to a change.
    with: Option<String>,
    /// Set while a move is waiting on them.
    #[serde(default)]
    asking: Option<Asking>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Asking {
    who: String,
    asked: bool,
    was_day: String,
    was_time: String,
}

pub struct Calendar {
    entries: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OnDay {
    day: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Free {
    day: String,
    minutes: u32,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    id: String,
    day: Option<String>,
    time: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Move {
    id: String,
    day: String,
    time: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Restore {
    id: String,
    day: String,
    time: String,
    asking: Option<Asking>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Asks {
    to: String,
    said: String,
    today: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Asked {
    id: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Load {
    events: Vec<Entry>,
}

/// "14:30" (or "9:30") as minutes into the day.
fn clock(time: &str) -> Result<u32, String> {
    let bad = || format!("{time} is not a time like 14:30.");
    let (h, m) = time.split_once(':').ok_or_else(bad)?;
    if h.is_empty() || h.len() > 2 || m.len() != 2 || !time.chars().all(|c| c.is_ascii_digit() || c == ':') {
        return Err(bad());
    }
    let (h, m) = (h.parse::<u32>().map_err(|_| bad())?, m.parse::<u32>().map_err(|_| bad())?);
    if h < 24 && m < 60 { Ok(h * 60 + m) } else { Err(bad()) }
}

/// The one way a time is kept, so that times sort and compare as text.
fn written(minutes: u32) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

fn label(day: &str) -> Result<String, String> {
    Date::parse(day).map(Date::short).ok_or_else(|| format!("{day} is not a date like 2027-01-15."))
}

impl Entry {
    /// Whether these words name the slot this event is at now: its day, its date or its time.
    fn is_named_in(&self, said: &str, today: Date) -> bool {
        let Some(day) = Date::parse(&self.day) else { return false };
        let (heard, long) = (words(said), words(&day.long())); // friday, 15, january
        let number = heard.iter().any(|w| w.trim_end_matches(char::is_alphabetic) == long[1]);
        let month = heard.iter().any(|w| w.len() >= 3 && long[2].starts_with(w.as_str()));
        heard.contains(&long[0]) || (number && month) || mentioned(said, today).contains(&day) || said.contains(&self.time)
    }
}

impl Calendar {
    /// The made-up week, beginning today.
    pub fn demo(today: Date) -> Calendar {
        let e = |id: &str, day: i64, time: &str, minutes: u32, title: &str, place: &str, with: Option<&str>| Entry {
            id: id.into(),
            day: today.plus(day).iso(),
            time: time.into(),
            minutes,
            title: title.into(),
            place: place.into(),
            with: with.map(String::from),
            asking: None,
        };
        Calendar {
            entries: vec![
                e("ev-standup", 0, "09:30", 15, "Standup", "15 minutes", None),
                e("ev-review", 0, "11:00", 60, "Design review with Maya", "Studio B", Some("Maya Chen")),
                e("ev-dentist", 0, "14:30", 45, "Dentist", "Dr. Okafor, Brightsmile", Some("Brightsmile Dental")),
                e("ev-dinner", 0, "18:30", 120, "Dinner with Sam", "Lupa", Some("Sam Reyes")),
                e("ev-gym", 1, "07:00", 60, "Gym", "Eastside", None),
                e("ev-walk", 2, "10:00", 60, "Walkthrough with Maya", "Studio B", Some("Maya Chen")),
                e("ev-call", 2, "15:00", 30, "Call with Northwind", "Phone", Some("Northwind")),
                e("ev-sync", 3, "09:00", 60, "Weekly sync", "Studio A", None),
                e("ev-lunch", 3, "12:30", 60, "Lunch with Dev", "Marrow", Some("Dev Anand")),
            ],
        }
    }

    fn entry(&mut self, id: &str) -> Result<&mut Entry, String> {
        self.entries.iter_mut().find(|e| e.id == id).ok_or_else(|| format!("No event has the id {id}."))
    }

    /// A day as it should be shown. Each item is "set", "asking" (would like to land here) or
    /// "leaving" (still here until someone agrees).
    fn on(&self, day: &str) -> Vec<Value> {
        let mut found: Vec<(String, Value)> = Vec::new();
        for e in &self.entries {
            let mut item = json!(e);
            if let Some(asking) = e.asking.as_ref().filter(|a| a.was_day == day) {
                item["state"] = json!("leaving");
                item["to_day"] = json!(e.day);
                item["to_time"] = json!(e.time);
                item["time"] = json!(asking.was_time);
                found.push((asking.was_time.clone(), item));
            } else if e.day == day {
                item["state"] = json!(if e.asking.is_some() { "asking" } else { "set" });
                found.push((e.time.clone(), item));
            }
        }
        found.sort_by(|a, b| a.0.cmp(&b.0));
        found.into_iter().map(|(_, item)| item).collect()
    }

    /// What else is happening in that slot.
    fn clash(&self, id: &str, day: &str, start: u32, minutes: u32) -> Option<&Entry> {
        self.entries.iter().filter(|e| e.id != id && e.day == day).find(|e| clock(&e.time).is_ok_and(|s| start < s + e.minutes && s < start + minutes))
    }

    /// The free slot nearest to `near`, on the half hour between 09:00 and 17:00.
    fn free(&self, id: &str, day: &str, minutes: u32, near: u32) -> Option<String> {
        let slots = (9 * 60..=(17 * 60u32).saturating_sub(minutes)).step_by(30).filter(|start| self.clash(id, day, *start, minutes).is_none());
        slots.min_by_key(|start| start.abs_diff(near)).map(written)
    }
}

impl Capability for Calendar {
    fn name(&self) -> &'static str {
        "calendar"
    }

    fn verbs(&self) -> Vec<Verb> {
        let day = json!({ "type": "string", "description": "A date as YYYY-MM-DD." });
        let text = json!({ "type": "string" });
        let object = |props: Value| {
            let required: Vec<String> = props.as_object().map(|p| p.keys().cloned().collect()).unwrap_or_default();
            json!({ "type": "object", "properties": props, "required": required, "additionalProperties": false })
        };
        vec![
            Verb::new("list", Kind::Read, "Reading your calendar", "List what is on one day, earliest first.", object(json!({ "day": day }))),
            Verb::new("free", Kind::Read, "Checking for a free slot", "Find the person's first free slot of the given length on a day, between 09:00 and 17:00.", object(json!({ "day": day, "minutes": { "type": "integer" } }))),
            Verb::new(
                "move",
                Kind::Change,
                "Moving it",
                "Move one event to a new day and time. If other people are involved it is shown as waiting on them, not as settled.",
                object(json!({ "id": text, "day": day, "time": { "type": "string", "description": "24-hour time as HH:MM." } })),
            ),
            // the rest are Luna's own: planning a move, exact undo, noting who was asked, loading a copy
            Verb::new("all", Kind::Read, "Reading your calendar", "", object(json!({}))).hidden(),
            Verb::new("plan", Kind::Read, "Checking for a free slot", "", object(json!({ "id": text, "day": text, "time": text }))).hidden(),
            Verb::new("restore", Kind::Change, "Putting it back", "", object(json!({}))).hidden(),
            Verb::new("asks", Kind::Read, "Reading your calendar", "", object(json!({ "to": text, "said": text, "today": text }))).hidden(),
            Verb::new("asked", Kind::Change, "Noting who was asked", "", object(json!({ "id": text }))).hidden(),
            Verb::new("load", Kind::Change, "Reading your calendar", "", object(json!({}))).hidden(),
        ]
    }

    fn call(&mut self, verb: &str, args: &Value) -> Result<Outcome, String> {
        match verb {
            "list" => {
                let a: OnDay = input(args)?;
                let day = label(&a.day)?;
                let found = self.on(&a.day);
                let n = found.len();
                Ok(Outcome::new(format!("{n} event{} on {day}", if n == 1 { "" } else { "s" }), json!(found)))
            }
            "all" => Ok(Outcome::new("", json!(self.entries))),
            "free" => {
                let a: Free = input(args)?;
                let day = label(&a.day)?;
                Ok(match self.free("", &a.day, a.minutes, 9 * 60) {
                    Some(time) => Outcome::new(format!("You are free {day} at {time}"), json!({ "day": a.day, "time": time })),
                    None => Outcome::new(format!("{day} has no free slot"), Value::Null),
                })
            }
            // Where a move would land. An event keeps its own time if that is free there;
            // a time the person asked for is always respected, with the clash named.
            "plan" => {
                let a: Plan = input(args)?;
                let e = self.entries.iter().find(|e| e.id == a.id).ok_or_else(|| format!("No event has the id {}.", a.id))?;
                let day = a.day.unwrap_or_else(|| e.day.clone());
                label(&day)?;
                let wanted = clock(a.time.as_deref().unwrap_or(&e.time))?;
                let clash = self.clash(&e.id, &day, wanted, e.minutes);
                let time = match (&a.time, clash) {
                    (None, Some(_)) => self.free(&e.id, &day, e.minutes, wanted).ok_or_else(|| "That day has no free slot.".to_string())?,
                    _ => written(wanted),
                };
                let clash = a.time.and(clash).map(|c| c.title.clone());
                Ok(Outcome::new("", json!({ "id": e.id, "title": e.title, "with": e.with, "from_day": e.day, "from_time": e.time, "day": day, "time": time, "clash": clash })))
            }
            "move" => {
                let a: Move = input(args)?;
                let day = label(&a.day)?;
                let time = written(clock(&a.time)?);
                let entry = self.entry(&a.id)?;
                let undo = json!({ "id": a.id, "day": entry.day, "time": entry.time, "asking": entry.asking });
                // an event already waiting on someone keeps its original slot as the one it would return to
                let (was_day, was_time) = entry.asking.take().map_or_else(|| (entry.day.clone(), entry.time.clone()), |old| (old.was_day, old.was_time));
                (entry.day, entry.time) = (a.day, time);
                // back in that slot, there is nothing to ask
                let moved = (&was_day, &was_time) != (&entry.day, &entry.time);
                entry.asking = entry.with.clone().filter(|_| moved).map(|who| Asking { who, asked: false, was_day, was_time });
                Ok(Outcome::new(format!("{} → {day} {}", entry.title, entry.time), json!(entry)).undo("calendar.restore", undo))
            }
            "restore" => {
                let a: Restore = input(args)?;
                let entry = self.entry(&a.id)?;
                (entry.day, entry.time, entry.asking) = (a.day, a.time, a.asking);
                let day = Date::parse(&entry.day).ok_or("That is not a date.")?;
                Ok(Outcome::new(format!("{} is back on {}, {}", entry.title, day.long(), entry.time), json!(entry)))
            }
            // Which moves a message asks about: those waiting on whoever it went to, if it names
            // where they would land. A message to them about something else asks nothing.
            "asks" => {
                let a: Asks = input(args)?;
                let today = Date::parse(&a.today).ok_or("That is not a date.")?;
                let about = self.entries.iter().filter(|e| e.asking.as_ref().is_some_and(|x| same_name(&a.to, &x.who)) && e.is_named_in(&a.said, today));
                Ok(Outcome::new("", about.map(|e| json!(e.id)).collect()))
            }
            "asked" => {
                let a: Asked = input(args)?;
                if let Some(asking) = &mut self.entry(&a.id)?.asking {
                    asking.asked = true;
                }
                Ok(Outcome::new("", Value::Null))
            }
            "load" => {
                let mut a: Load = input(args)?;
                for e in &mut a.events {
                    label(&e.day)?;
                    e.time = written(clock(&e.time)?);
                }
                self.entries = a.events;
                Ok(Outcome::new(format!("{} events copied", self.entries.len()), Value::Null))
            }
            other => Err(format!("calendar has no verb called {other}.")),
        }
    }
}
