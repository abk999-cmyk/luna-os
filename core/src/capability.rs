//! Capabilities: what Luna can do, built for the model to call.
//!
//! A capability is data plus a short list of verbs, each with a strict description of its
//! input. It has no screen of its own. Built-in ones and outside services look the same from here.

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
    /// JSON Schema of the input.
    pub input: Value,
}

pub struct Outcome {
    /// Handed back to the model.
    pub result: Value,
    /// One plain line for the trace.
    pub summary: String,
    /// The call that takes this back, for a `Change`.
    pub undo: Option<(String, Value)>,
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
}

pub trait Capability: Send {
    fn name(&self) -> &'static str;
    fn verbs(&self) -> Vec<Verb>;
    fn call(&mut self, verb: &str, args: &Value) -> Result<Outcome, String>;
    /// How to show an irreversible call before it runs. The default shows the raw input.
    fn preview(&self, verb: &str, args: &Value) -> Preview {
        Preview {
            title: format!("{}.{verb}", self.name()),
            why: "This cannot be pulled back, so I am holding it.".into(),
            fields: args.as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.to_string())).collect(),
            body: Vec::new(),
            yes: "Go ahead".into(),
            no: "Not now".into(),
        }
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

    pub fn preview(&self, full: &str, args: &Value) -> Option<Preview> {
        let (cap, verb) = self.verbs.get(full)?;
        Some(self.caps[*cap].preview(verb.name, args))
    }

    /// Every verb as a tool definition for the model. Tool names cannot hold a dot, so
    /// "calendar.move" is offered as "calendar_move".
    pub fn tools(&self) -> Value {
        let mut names: Vec<&String> = self.verbs.keys().collect();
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
