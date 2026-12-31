//! Calendar: made-up events held in memory. Nothing here touches a real account.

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
    #[serde(default = "an_hour")]
    minutes: u32,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Move {
    id: String,
    day: String,
    time: String,
}

fn an_hour() -> u32 {
    60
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

    fn on(&self, day: &str) -> Vec<&Entry> {
        let mut found: Vec<&Entry> = self.entries.iter().filter(|e| e.day == day).collect();
        found.sort_by(|a, b| a.time.cmp(&b.time));
        found
    }
}

impl Capability for Calendar {
    fn name(&self) -> &'static str {
        "calendar"
    }

    fn verbs(&self) -> Vec<Verb> {
        let day = json!({ "type": "string", "description": "A date as YYYY-MM-DD." });
        let object = |props: Value, required: Value| json!({ "type": "object", "properties": props, "required": required, "additionalProperties": false });
        vec![
            Verb { name: "list", does: "List the events on one day, earliest first.", doing: "Reading your calendar", kind: Kind::Read, input: object(json!({ "day": day }), json!(["day"])) },
            Verb { name: "find", does: "Find events whose title contains the words given.", doing: "Looking for it in your calendar", kind: Kind::Read, input: object(json!({ "query": { "type": "string" } }), json!(["query"])) },
            Verb { name: "free", does: "Find the first free slot of the given length on a day, between 09:00 and 17:00.", doing: "Checking for a free slot", kind: Kind::Read, input: object(json!({ "day": day, "minutes": { "type": "integer", "description": "Length of the slot. 60 if left out." } }), json!(["day"])) },
            Verb { name: "move", does: "Move one event to a new day and time. Call find first to get its id.", doing: "Moving it", kind: Kind::Change, input: object(json!({ "id": { "type": "string" }, "day": day, "time": { "type": "string", "description": "24-hour time as HH:MM." } }), json!(["id", "day", "time"])) },
        ]
    }

    fn call(&mut self, verb: &str, args: &Value) -> Result<Outcome, String> {
        match verb {
            "list" => {
                let a: OnDay = input(args)?;
                let found = self.on(&a.day);
                let n = found.len();
                Ok(Outcome { summary: format!("{n} event{} on {}", if n == 1 { "" } else { "s" }, label(&a.day)?), result: json!(found), undo: None })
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
                let busy: Vec<(u32, u32)> = self.on(&a.day).iter().map(|e| clock(&e.time).map(|s| (s, s + e.minutes))).collect::<Result<_, _>>()?;
                let slot = (9 * 60..=17 * 60 - a.minutes).step_by(60).find(|start| busy.iter().all(|(s, e)| start + a.minutes <= *s || *start >= *e));
                Ok(match slot {
                    Some(s) => {
                        let time = format!("{:02}:{:02}", s / 60, s % 60);
                        Outcome { summary: format!("{day} {time} is free"), result: json!({ "day": a.day, "time": time }), undo: None }
                    }
                    None => Outcome { summary: format!("{day} has no free slot"), result: Value::Null, undo: None },
                })
            }
            "move" => {
                let a: Move = input(args)?;
                let day = label(&a.day)?;
                clock(&a.time)?;
                let entry = self.entries.iter_mut().find(|e| e.id == a.id).ok_or_else(|| format!("No event has the id {}.", a.id))?;
                let undo = json!({ "id": a.id, "day": entry.day, "time": entry.time });
                entry.day = a.day;
                entry.time = a.time;
                Ok(Outcome { summary: format!("{} → {day} {}", entry.title, entry.time), result: json!(entry), undo: Some(("calendar.move".into(), undo)) })
            }
            other => Err(format!("calendar has no verb called {other}.")),
        }
    }
}
