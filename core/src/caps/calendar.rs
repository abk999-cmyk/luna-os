//! Calendar: made-up events held in memory. Nothing here touches a real account.
//!
//! A move that needs someone else to agree is not shown as settled: the event is marked
//! as asking, and its old slot stays visible until the answer comes.

use crate::capability::{Capability, Kind, Outcome, Verb, input};
use crate::date::Date;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Serialize)]
struct Entry {
    id: String,
    day: String,
    time: String,
    minutes: u32,
    title: String,
    place: String,
    /// Set while a move is waiting on someone else.
    asking: Option<Asking>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Asking {
    who: String,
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
struct Find {
    query: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Free {
    day: String,
    minutes: u32,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Move {
    id: String,
    day: String,
    time: String,
    awaiting: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Restore {
    id: String,
    day: String,
    time: String,
    asking: Option<Asking>,
}

/// "14:30" as minutes into the day.
fn clock(time: &str) -> Result<u32, String> {
    let bad = || format!("{time} is not a time like 14:30.");
    let (h, m) = time.split_once(':').ok_or_else(bad)?;
    let (h, m) = (h.parse::<u32>().map_err(|_| bad())?, m.parse::<u32>().map_err(|_| bad())?);
    if h < 24 && m < 60 { Ok(h * 60 + m) } else { Err(bad()) }
}

fn label(day: &str) -> Result<String, String> {
    Date::parse(day).map(Date::short).ok_or_else(|| format!("{day} is not a date like 2027-01-15."))
}

impl Calendar {
    /// The made-up week every prototype and test uses.
    pub fn demo() -> Calendar {
        let e = |id: &str, day: &str, time: &str, minutes: u32, title: &str, place: &str| Entry {
            id: id.into(),
            day: format!("2027-01-{day}"),
            time: time.into(),
            minutes,
            title: title.into(),
            place: place.into(),
            asking: None,
        };
        Calendar {
            entries: vec![
                e("ev-standup", "12", "09:30", 15, "Standup", "15 min"),
                e("ev-review", "12", "11:00", 60, "Design review with Maya", "Studio B"),
                e("ev-dentist", "12", "14:30", 45, "Dentist", "Dr. Okafor · Brightsmile"),
                e("ev-dinner", "12", "18:30", 120, "Dinner with Sam", "Lupa"),
                e("ev-gym", "13", "07:00", 60, "Gym", "Eastside"),
                e("ev-walk", "14", "10:00", 60, "Walkthrough with Maya", "Studio B"),
                e("ev-call", "14", "15:00", 30, "Call with Northwind", "Phone"),
                e("ev-sync", "15", "09:00", 60, "Weekly sync", "Studio A"),
                e("ev-lunch", "15", "12:30", 60, "Lunch with Dev", "Marrow"),
            ],
        }
    }

    /// A day as it should be shown: what is on it, plus anything that is asking to leave it.
    /// Each item says which: "set", "asking" (hoping to land here) or "leaving" (still here until agreed).
    fn on(&self, day: &str) -> Vec<Value> {
        let mut found: Vec<(String, Value)> = Vec::new();
        for e in &self.entries {
            let mut item = json!(e);
            if e.day == day {
                item["state"] = json!(if e.asking.is_some() { "asking" } else { "set" });
                found.push((e.time.clone(), item));
            } else if let Some(asking) = e.asking.as_ref().filter(|a| a.was_day == day) {
                item["state"] = json!("leaving");
                item["to_day"] = json!(e.day);
                item["to_time"] = json!(e.time);
                item["time"] = json!(asking.was_time);
                found.push((asking.was_time.clone(), item));
            }
        }
        found.sort_by(|a, b| a.0.cmp(&b.0));
        found.into_iter().map(|(_, item)| item).collect()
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
            Verb::new("list", Kind::Read, "Reading your calendar", "List what is on one day, earliest first. Each item has a state: set, asking (a move waiting on someone) or leaving.", object(json!({ "day": day }))),
            Verb::new("find", Kind::Read, "Looking for it in your calendar", "Find events whose title contains the words given.", object(json!({ "query": text }))),
            Verb::new("free", Kind::Read, "Checking for a free slot", "Find the first free slot of the given length on a day, between 09:00 and 17:00. Free means the person is free; it says nothing about anyone else.", object(json!({ "day": day, "minutes": { "type": "integer", "description": "Length of the slot in minutes. Use 60 if unsure." } }))),
            Verb::new(
                "move",
                Kind::Change,
                "Moving it",
                "Move one event to a new day and time. Call find first to get its id. If the move needs someone else to agree (a clinic, a colleague), name them in awaiting: the event is then shown as asking, not as settled. Otherwise pass null.",
                object(json!({ "id": text, "day": day, "time": { "type": "string", "description": "24-hour time as HH:MM." }, "awaiting": { "type": ["string", "null"], "description": "Who has to agree, or null." } })),
            ),
            Verb::new("restore", Kind::Change, "Putting it back", "Puts an event back exactly as it was. Used by undo.", object(json!({ "id": text, "day": day, "time": text, "asking": { "type": ["object", "null"] } }))).hidden(),
        ]
    }

    fn call(&mut self, verb: &str, args: &Value) -> Result<Outcome, String> {
        match verb {
            "list" => {
                let a: OnDay = input(args)?;
                let day = label(&a.day)?;
                let found = self.on(&a.day);
                let n = found.iter().filter(|e| e["state"] != "leaving").count();
                Ok(Outcome { summary: format!("{n} event{} on {day}", if n == 1 { "" } else { "s" }), result: json!(found), undo: None })
            }
            "find" => {
                let a: Find = input(args)?;
                let q = a.query.to_lowercase();
                let found: Vec<&Entry> = self.entries.iter().filter(|e| e.title.to_lowercase().contains(&q)).collect();
                let summary = match found.as_slice() {
                    [] => format!("Nothing called {} in your calendar", a.query),
                    [one] => format!("Found it: {}, {} {}", one.title, label(&one.day)?, one.time),
                    many => format!("{} events match {}", many.len(), a.query),
                };
                Ok(Outcome { summary, result: json!(found), undo: None })
            }
            "free" => {
                let a: Free = input(args)?;
                let day = label(&a.day)?;
                let busy: Vec<(u32, u32)> = self.entries.iter().filter(|e| e.day == a.day).map(|e| clock(&e.time).map(|s| (s, s + e.minutes))).collect::<Result<_, _>>()?;
                let slot = (9 * 60..=(17 * 60u32).saturating_sub(a.minutes)).step_by(60).find(|start| busy.iter().all(|(s, e)| start + a.minutes <= *s || *start >= *e));
                Ok(match slot {
                    Some(s) => {
                        let time = format!("{:02}:{:02}", s / 60, s % 60);
                        Outcome { summary: format!("You are free {day} at {time}"), result: json!({ "day": a.day, "time": time }), undo: None }
                    }
                    None => Outcome { summary: format!("{day} has no free slot"), result: Value::Null, undo: None },
                })
            }
            "move" => {
                let a: Move = input(args)?;
                let day = label(&a.day)?;
                clock(&a.time)?;
                let entry = self.entries.iter_mut().find(|e| e.id == a.id).ok_or_else(|| format!("No event has the id {}.", a.id))?;
                let undo = json!({ "id": a.id, "day": entry.day, "time": entry.time, "asking": entry.asking });
                // an event already asking keeps its original slot as the one it would return to
                let (was_day, was_time) = entry.asking.take().map_or_else(|| (entry.day.clone(), entry.time.clone()), |old| (old.was_day, old.was_time));
                entry.asking = a.awaiting.filter(|who| !who.trim().is_empty()).map(|who| Asking { who, was_day, was_time });
                entry.day = a.day;
                entry.time = a.time;
                let summary = match &entry.asking {
                    Some(asking) => format!("{}: asking {} for {day} {}", entry.title, asking.who, entry.time),
                    None => format!("{} → {day} {}", entry.title, entry.time),
                };
                Ok(Outcome { summary, result: json!(entry), undo: Some(("calendar.restore".into(), undo)) })
            }
            "restore" => {
                let a: Restore = input(args)?;
                let entry = self.entries.iter_mut().find(|e| e.id == a.id).ok_or_else(|| format!("No event has the id {}.", a.id))?;
                let undo = json!({ "id": a.id, "day": entry.day, "time": entry.time, "asking": entry.asking });
                (entry.day, entry.time, entry.asking) = (a.day, a.time, a.asking);
                Ok(Outcome { summary: format!("{} is back on {} {}", entry.title, label(&entry.day)?, entry.time), result: json!(entry), undo: Some(("calendar.restore".into(), undo)) })
            }
            other => Err(format!("calendar has no verb called {other}.")),
        }
    }
}
