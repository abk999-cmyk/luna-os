//! Mail: made-up messages held in memory. "Sending" only adds to an in-memory outbox;
//! nothing leaves this machine. It is still treated as irreversible, because the real one will be.

use crate::capability::{Capability, Kind, Outcome, Preview, Verb, input};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Serialize)]
struct Message {
    id: String,
    from: String,
    subject: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Send {
    to: String,
    subject: String,
    body: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}

pub struct Mail {
    waiting: Vec<Message>,
    outbox: Vec<Send>,
}

impl Mail {
    pub fn demo() -> Mail {
        let m = |id: &str, from: &str, subject: &str| Message { id: id.into(), from: from.into(), subject: subject.into() };
        Mail { waiting: vec![m("m-maya", "Maya Chen", "Thursday or Friday for the walkthrough?"), m("m-hollis", "Hollis Lettings", "Boiler inspection window")], outbox: Vec::new() }
    }
}

impl Capability for Mail {
    fn name(&self) -> &'static str {
        "mail"
    }

    fn verbs(&self) -> Vec<Verb> {
        let text = json!({ "type": "string" });
        vec![
            Verb { name: "needs_reply", does: "List the messages that are waiting for a reply.", doing: "Looking for mail that needs a reply", kind: Kind::Read, input: json!({ "type": "object", "properties": {}, "additionalProperties": false }) },
            Verb {
                name: "send",
                does: "Send an email. The person is shown the exact message and must say yes before it goes.",
                doing: "Sending it",
                kind: Kind::Irreversible,
                input: json!({ "type": "object", "properties": { "to": text, "subject": text, "body": text }, "required": ["to", "subject", "body"], "additionalProperties": false }),
            },
            Verb { name: "sent", does: "List the emails sent so far.", doing: "Checking what was sent", kind: Kind::Read, input: json!({ "type": "object", "properties": {}, "additionalProperties": false }) },
        ]
    }

    fn call(&mut self, verb: &str, args: &Value) -> Result<Outcome, String> {
        match verb {
            "needs_reply" => {
                let _: Nothing = input(args)?;
                let n = self.waiting.len();
                Ok(Outcome { summary: format!("{n} message{} waiting on you", if n == 1 { "" } else { "s" }), result: json!(self.waiting), undo: None })
            }
            "send" => {
                let a: Send = input(args)?;
                let summary = format!("Sent to {}", a.to.split('<').next().unwrap_or(&a.to).trim());
                self.outbox.push(a);
                Ok(Outcome { summary, result: json!({ "sent": true }), undo: None })
            }
            "sent" => {
                let _: Nothing = input(args)?;
                Ok(Outcome { summary: format!("{} sent", self.outbox.len()), result: json!(self.outbox), undo: None })
            }
            other => Err(format!("mail has no verb called {other}.")),
        }
    }

    fn preview(&self, _verb: &str, args: &Value) -> Preview {
        let field = |key: &str| args.get(key).and_then(Value::as_str).unwrap_or("").to_string();
        Preview {
            title: "This email has not been sent.".into(),
            why: "An email cannot be pulled back, so I am holding it for your yes.".into(),
            fields: vec![("To".into(), field("to")), ("Subject".into(), field("subject"))],
            body: field("body").split("\n\n").map(String::from).collect(),
            yes: "Send".into(),
            no: "Not now".into(),
        }
    }
}
