//! Writing: short pieces Luna writes and changes with you. Not built yet.

use crate::capability::{Capability, Outcome, Verb};
use serde_json::Value;

pub struct Writing;

impl Writing {
    pub fn demo() -> Writing {
        Writing
    }
}

impl Capability for Writing {
    fn name(&self) -> &'static str {
        "writing"
    }
    fn verbs(&self) -> Vec<Verb> {
        Vec::new()
    }
    fn call(&mut self, verb: &str, _args: &Value) -> Result<Outcome, String> {
        Err(format!("writing has no verb called {verb}."))
    }
}
