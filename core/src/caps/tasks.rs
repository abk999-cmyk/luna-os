//! Tasks: made-up to-dos held in memory.

use crate::capability::{Capability, Kind, Outcome, Verb, input};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Serialize)]
struct Task {
    id: String,
    title: String,
    due: Option<String>,
    done: bool,
}

pub struct Tasks {
    tasks: Vec<Task>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetDone {
    id: String,
    done: bool,
}

impl Tasks {
    pub fn demo() -> Tasks {
        let t = |id: &str, title: &str, due: Option<&str>| Task { id: id.into(), title: title.into(), due: due.map(String::from), done: false };
        Tasks { tasks: vec![t("t-invoice", "Send invoice to Northwind", Some("2027-01-12")), t("t-deck", "Review Priya’s deck", None), t("t-flights", "Book flights to Lisbon", None)] }
    }
}

impl Capability for Tasks {
    fn name(&self) -> &'static str {
        "tasks"
    }

    fn verbs(&self) -> Vec<Verb> {
        vec![
            Verb { name: "list", does: "List every task, with whether it is done and when it is due.", doing: "Checking your tasks", kind: Kind::Read, input: json!({ "type": "object", "properties": {}, "additionalProperties": false }) },
            Verb {
                name: "set_done",
                does: "Tick a task as done, or untick it.",
                doing: "Ticking it",
                kind: Kind::Change,
                input: json!({ "type": "object", "properties": { "id": { "type": "string" }, "done": { "type": "boolean" } }, "required": ["id", "done"], "additionalProperties": false }),
            },
        ]
    }

    fn call(&mut self, verb: &str, args: &Value) -> Result<Outcome, String> {
        match verb {
            "list" => {
                let _: Nothing = input(args)?;
                let open = self.tasks.iter().filter(|t| !t.done).count();
                Ok(Outcome { summary: format!("{open} open task{}", if open == 1 { "" } else { "s" }), result: json!(self.tasks), undo: None })
            }
            "set_done" => {
                let a: SetDone = input(args)?;
                let task = self.tasks.iter_mut().find(|t| t.id == a.id).ok_or_else(|| format!("No task has the id {}.", a.id))?;
                let undo = json!({ "id": a.id, "done": task.done });
                task.done = a.done;
                Ok(Outcome { summary: format!("{}: {}", if a.done { "Done" } else { "Not done" }, task.title), result: json!(task), undo: Some(("tasks.set_done".into(), undo)) })
            }
            other => Err(format!("tasks has no verb called {other}.")),
        }
    }
}
