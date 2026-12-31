//! Files: finding things by what they are about. Not built yet.

use crate::capability::{Capability, Outcome, Verb};
use serde_json::Value;

pub struct Files;

impl Files {
    pub fn demo() -> Files {
        Files
    }
}

impl Capability for Files {
    fn name(&self) -> &'static str {
        "files"
    }
    fn verbs(&self) -> Vec<Verb> {
        Vec::new()
    }
    fn call(&mut self, verb: &str, _args: &Value) -> Result<Outcome, String> {
        Err(format!("files has no verb called {verb}."))
    }
}
