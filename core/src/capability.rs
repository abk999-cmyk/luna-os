//! Capabilities: what Luna can do, built for the model to call.
//!
//! A capability is data plus a short list of verbs, each with a strict description of its
//! input. It has no screen of its own. Built-in ones and outside services look the same from here.

use crate::stage::Tree;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::HashMap;

/// What calling a verb does to the world. This decides how careful Luna is with it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// Only looks. Safe to run at any time, even on half a sentence.
    Read,
    /// Changes something, and says how to change it back.
    Change,
    /// Cannot be taken back. Never runs without the person's yes.
    Irreversible,
}

#[derive(Debug, Clone)]
pub struct Verb {
    /// "move" in "calendar.move"
    pub name: &'static str,
    /// For the model: what this verb does and when to use it.
    pub does: &'static str,
    /// For the person: the trace line shown while it runs.
    pub doing: &'static str,
    pub kind: Kind,
    /// JSON Schema of the input. Every property is required and nothing extra is allowed,
    /// so the model's input can be held to it exactly.
    pub input: Value,
    /// Luna's own (the exact inverses that undo uses, and the like). The model is not offered
    /// it and may not call it.
    pub hidden: bool,
    /// The model already has this from Anthropic, so it is not offered a second time.
    pub elsewhere: bool,
    /// The input field whose text is worth showing while it is still being written.
    pub streams: Option<&'static str>,
}

impl Verb {
    pub fn new(name: &'static str, kind: Kind, doing: &'static str, does: &'static str, input: Value) -> Verb {
        Verb { name, does, doing, kind, input, hidden: false, elsewhere: false, streams: None }
    }
    pub fn hidden(mut self) -> Verb {
        self.hidden = true;
        self
    }
    pub fn elsewhere(mut self) -> Verb {
        self.elsewhere = true;
        self
    }
    pub fn streams(mut self, field: &'static str) -> Verb {
        self.streams = Some(field);
        self
    }
}

/// An input schema with no properties.
pub fn nothing() -> Value {
    json!({ "type": "object", "properties": {}, "required": [], "additionalProperties": false })
}

pub struct Outcome {
    /// Handed back to the model.
    pub result: Value,
    /// One plain line for the trace.
    pub summary: String,
    /// The call that takes this back, for a `Change`.
    pub undo: Option<(String, Value)>,
    /// The name of one of this capability's pages, to put on the Stage as the answer.
    pub shows: Option<String>,
}

impl Outcome {
    pub fn new(summary: impl Into<String>, result: Value) -> Outcome {
        Outcome { summary: summary.into(), result, undo: None, shows: None }
    }
    pub fn undo(mut self, verb: &str, args: Value) -> Outcome {
        self.undo = Some((verb.into(), args));
        self
    }
    pub fn shows(mut self, page: impl Into<String>) -> Outcome {
        self.shows = Some(page.into());
        self
    }
}

/// Exactly what will happen, shown to the person before an irreversible verb runs.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Preview {
    pub title: String,
    pub why: String,
    pub fields: Vec<(String, String)>,
    pub body: Vec<String>,
    pub yes: String,
    pub no: String,
    /// True while the capability is a stand-in: saying yes changes nothing outside this Mac.
    pub practice: bool,
}

pub trait Capability: Send {
    fn name(&self) -> &'static str;
    fn verbs(&self) -> Vec<Verb>;
    fn call(&mut self, verb: &str, args: &Value) -> Result<Outcome, String>;
    /// Describes one of this capability's pages, built with the blocks in `view.rs`. It is
    /// asked for again after every change, so it must read the current data and do nothing
    /// else. `None` means the page no longer exists and is taken off the Stage.
    fn page(&self, _name: &str) -> Option<Tree> {
        None
    }
    /// How to show an irreversible call before it runs. The default shows the raw input.
    fn preview(&self, verb: &str, args: &Value) -> Preview {
        Preview {
            title: format!("{}.{verb}", self.name()),
            why: "This cannot be pulled back, so I am holding it.".into(),
            fields: args.as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.to_string())).collect(),
            body: Vec::new(),
            yes: "Go ahead".into(),
            no: "Not now".into(),
            practice: false,
        }
    }
    /// For something already sent that has just been undone here: the call that would put it
    /// right with whoever received it.
    fn correction(&self, _verb: &str, _args: &Value) -> Option<Value> {
        None
    }
}

/// Reads a verb's input into its typed form. A wrong shape is an error the model can read and fix.
pub fn input<T: DeserializeOwned>(args: &Value) -> Result<T, String> {
    serde_json::from_value(args.clone()).map_err(|e| format!("That input does not fit: {e}"))
}

/// The switchboard: every verb Luna has, by its full name ("calendar.move").
#[derive(Default)]
pub struct Registry {
    caps: Vec<Box<dyn Capability>>,
    verbs: HashMap<String, (usize, Verb)>,
}

impl Registry {
    pub fn with(mut self, cap: impl Capability + 'static) -> Registry {
        for verb in cap.verbs() {
            self.verbs.insert(format!("{}.{}", cap.name(), verb.name), (self.caps.len(), verb));
        }
        self.caps.push(Box::new(cap));
        self
    }

    pub fn verb(&self, full: &str) -> Option<&Verb> {
        self.verbs.get(full).map(|(_, v)| v)
    }

    pub fn call(&mut self, full: &str, args: &Value) -> Result<Outcome, String> {
        let (cap, verb) = self.verbs.get(full).ok_or_else(|| format!("There is no verb called {full}."))?;
        self.caps[*cap].call(verb.name, args)
    }

    pub fn page(&self, cap: &str, name: &str) -> Option<Tree> {
        self.caps.iter().find(|c| c.name() == cap)?.page(name)
    }

    pub fn preview(&self, full: &str, args: &Value) -> Option<Preview> {
        let (cap, verb) = self.verbs.get(full)?;
        Some(self.caps[*cap].preview(verb.name, args))
    }

    pub fn correction(&self, full: &str, args: &Value) -> Option<Value> {
        let (cap, verb) = self.verbs.get(full)?;
        self.caps[*cap].correction(verb.name, args)
    }

    /// Every verb as a tool definition for the model. Tool names cannot hold a dot, so
    /// "calendar.move" is offered as "calendar_move".
    pub fn tools(&self) -> Value {
        let mut names: Vec<&String> = self.verbs.iter().filter(|(_, (_, verb))| !verb.hidden && !verb.elsewhere).map(|(name, _)| name).collect();
        names.sort();
        names
            .into_iter()
            .map(|full| {
                let verb = &self.verbs[full].1;
                json!({ "name": full.replace('.', "_"), "description": verb.does, "input_schema": verb.input, "strict": true })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::caps::{calendar::Calendar, mail::Mail, tasks::Tasks};

    #[test]
    fn every_verb_offered_to_the_model_has_a_strict_input() {
        let caps = {
            let today = crate::date::Date::parse("2027-01-12").unwrap();
            Registry::default().with(Calendar::demo(today)).with(Tasks::demo(today)).with(Mail::demo(None))
        };
        let tools = caps.tools();
        let tools = tools.as_array().unwrap();
        assert!(tools.len() >= 7);
        for tool in tools {
            let schema = &tool["input_schema"];
            let props: Vec<&String> = schema["properties"].as_object().unwrap().keys().collect();
            let required: Vec<&str> = schema["required"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
            assert_eq!(schema["additionalProperties"], false, "{}", tool["name"]);
            assert!(props.iter().all(|p| required.contains(&p.as_str())), "{} has an optional input", tool["name"]);
            assert!(!tool["name"].as_str().unwrap().contains('.'), "tool names cannot hold a dot");
        }
        assert!(tools.iter().all(|t| t["name"] != "calendar_restore"), "undo's own verbs are not offered to the model");
    }
}
