//! Tasks: made-up to-dos held in memory.

use crate::capability::{Capability, Kind, Outcome, Verb, input, nothing};
use crate::date::Date;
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
    /// Made-up tasks, one of them due today.
    pub fn demo(today: Date) -> Tasks {
        let t = |id: &str, title: &str, due: Option<&str>| Task { id: id.into(), title: title.into(), due: due.map(String::from), done: false };
        Tasks { tasks: vec![t("t-invoice", "Send invoice to Northwind", Some(&today.iso())), t("t-deck", "Review Priya’s deck", None), t("t-flights", "Book flights to Lisbon", None)] }
    }
}

impl Capability for Tasks {
    fn name(&self) -> &'static str {
        "tasks"
    }

    fn verbs(&self) -> Vec<Verb> {
        vec![
            Verb::new("list", Kind::Read, "Checking your tasks", "List every task, with whether it is done and when it is due.", nothing()),
            Verb::new("set_done", Kind::Change, "Ticking it", "Tick a task as done, or untick it.", json!({ "type": "object", "properties": { "id": { "type": "string" }, "done": { "type": "boolean" } }, "required": ["id", "done"], "additionalProperties": false })),
            Verb::new("clear", Kind::Change, "Putting the made-up tasks away", "", nothing()).hidden(),
        ]
    }

    fn call(&mut self, verb: &str, args: &Value) -> Result<Outcome, String> {
        match verb {
            "clear" => {
                let _: Nothing = input(args)?;
                self.tasks.clear();
                Ok(Outcome::new("", Value::Null))
            }
            "list" => {
                let _: Nothing = input(args)?;
                let open = self.tasks.iter().filter(|t| !t.done).count();
                Ok(Outcome::new(format!("{open} open task{}", if open == 1 { "" } else { "s" }), json!(self.tasks)))
            }
            "set_done" => {
                let a: SetDone = input(args)?;
                let task = self.tasks.iter_mut().find(|t| t.id == a.id).ok_or_else(|| format!("No task has the id {}.", a.id))?;
                let undo = json!({ "id": a.id, "done": task.done });
                task.done = a.done;
                Ok(Outcome::new(format!("{}: {}", if a.done { "Done" } else { "Not done" }, task.title), json!(task)).undo("tasks.set_done", undo))
            }
            other => Err(format!("tasks has no verb called {other}.")),
        }
    }
}
