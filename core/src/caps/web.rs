//! Web: answers from the web, with where they came from. Not built yet.

use crate::capability::{Capability, Outcome, Verb};
use serde_json::Value;

pub struct Web;

impl Web {
    pub fn demo() -> Web {
        Web
    }
}

impl Capability for Web {
    fn name(&self) -> &'static str {
        "web"
    }
    fn verbs(&self) -> Vec<Verb> {
        Vec::new()
    }
    fn call(&mut self, verb: &str, _args: &Value) -> Result<Outcome, String> {
        Err(format!("web has no verb called {verb}."))
    }
}
